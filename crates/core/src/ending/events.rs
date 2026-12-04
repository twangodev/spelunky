use std::collections::{BTreeMap, HashMap};

use crate::{
    dispatcher::advance_alarm,
    model::{Game, InputFrame},
};

use super::{
    EndingKind, EndingStage, EndingState,
    actors::{actor_alarm, actor_step, animate},
    controller::{controller_alarm, controller_step},
};

/// Advance the cinematic with action-edge inference for direct callers.
pub fn tick(game: &mut Game, input: &InputFrame) {
    let input = game.normalize_action_edges(input);
    tick_with_normalized_input(game, &input);
}

pub(crate) fn tick_with_normalized_input(game: &mut Game, input: &InputFrame) {
    let Some(mut s) = game.ending.take() else {
        return;
    };
    if s.stage == EndingStage::Complete {
        game.ending = Some(s);
        return;
    }
    s.previous_fade_level = s.fade_level;
    game.events.clear();
    game.tick = game.tick.wrapping_add(1);
    game.level_tick = game.level_tick.wrapping_add(1);
    game.previous_camera = game.camera;
    game.player.previous_pos = game.player.pos;
    for e in &mut game.world.entities {
        e.previous_pos = e.pos;
    }
    s.stage_tick += 1;
    if s.is_live_exit() {
        s.read_exit_times(&game.data);
        game.ending = Some(s);
        return;
    }
    let room = game.world.name.clone();
    if run_alarms(game, &mut s, &room) {
        if input.music_pressed {
            crate::music::key_pressed(game);
        }
        if run_steps(game, &mut s, input, &room) {
            capture_and_animate(game, &mut s);
            s.previous_up = input.up;
            s.previous_down = input.down;
            game.world.entities.retain(|e| e.alive);
        }
    }
    game.ending = Some(s);
}

fn room_still_running(game: &Game, state: &EndingState, room: &str) -> bool {
    game.world.name == room && state.stage != EndingStage::Complete
}

fn run_alarms(game: &mut Game, state: &mut EndingState, room: &str) -> bool {
    // GM8 dispatches one alarm number across object resources before moving
    // to the next alarm number. Fire immediately: a callback can set a later
    // alarm which is then decremented during this same source frame.
    for index in 0..state.alarms.len() {
        // Zero still needs a pass to retire to -1.
        if state.alarms[index] < 0 && state.actor_alarms.values().all(|alarms| alarms[index] < 0) {
            continue;
        }
        let mut queue = DispatchQueue::new(game, state);
        while let Some((key, target)) = queue.pending.pop_first() {
            let due = match target {
                DispatchTarget::Controller => advance_alarm(&mut state.alarms[index]),
                DispatchTarget::Actor(id) => {
                    game.world.entity(id).is_some()
                        && state
                            .actor_alarms
                            .get_mut(&id)
                            .is_some_and(|alarms| advance_alarm(&mut alarms[index]))
                }
            };
            if due {
                match target {
                    DispatchTarget::Controller => controller_alarm(game, state, index),
                    DispatchTarget::Actor(id) => actor_alarm(game, state, id, index),
                }
                if !room_still_running(game, state, room) {
                    return false;
                }
                queue.register_later_births(game, key);
            }
        }
    }
    true
}

fn run_steps(game: &mut Game, state: &mut EndingState, input: &InputFrame, room: &str) -> bool {
    // Step follows the same resource/creation ordering. The controller is an
    // instance at its own resource position, not a before/after-actor hook.
    let mut queue = DispatchQueue::new(game, state);
    while let Some((key, target)) = queue.pending.pop_first() {
        match target {
            DispatchTarget::Controller => controller_step(game, state, input),
            DispatchTarget::Actor(id) => {
                if let Some(index) = game
                    .world
                    .entities
                    .iter()
                    .position(|e| e.id == id && e.alive)
                {
                    let mut entity = game.world.entities.remove(index);
                    actor_step(game, state, &mut entity, input);
                    if room_still_running(game, state, room) && entity.alive {
                        game.world
                            .entities
                            .insert(index.min(game.world.entities.len()), entity);
                    }
                }
            }
        }
        if !room_still_running(game, state, room) {
            return false;
        }
        queue.register_later_births(game, key);
    }
    true
}

fn capture_and_animate(game: &mut Game, state: &mut EndingState) {
    prepare_draw_order(game, state);
    game.capture_draw_view();
    if let Some(draw) = game.draw_view.as_mut() {
        draw.ending = Some(state.clone());
    }
    // Animation traverses the same stable descending-depth global array as
    // Draw. Its resource Step arrays remain separate, and equal-depth actors
    // retain their preceding frame's global ordering.
    for &id in &state.animation_order {
        if let Some(entity) = game.world.entity_mut(id) {
            animate(entity);
        }
    }
}

fn prepare_draw_order(game: &Game, state: &mut EndingState) {
    struct DrawOrderEntry {
        depth: f64,
        in_previous_order: bool,
    }

    let mut live_actors = HashMap::with_capacity(game.world.entities.len());
    for entity in game.world.entities.iter().filter(|entity| entity.alive) {
        // Like World::entity, use the first live actor for duplicate IDs.
        live_actors
            .entry(entity.id)
            .or_insert_with(|| DrawOrderEntry {
                depth: entity.data.get("depth").copied().unwrap_or_else(|| {
                    crate::catalog::object(&entity.object).map_or(0., |object| object.depth as f64)
                }),
                in_previous_order: false,
            });
    }
    state.animation_order.retain(|id| {
        let Some(actor) = live_actors.get_mut(id) else {
            return false;
        };
        actor.in_previous_order = true;
        true
    });
    let mut births: Vec<_> = game
        .world
        .entities
        .iter()
        .filter(|entity| entity.alive && !live_actors[&entity.id].in_previous_order)
        .map(|entity| (entity.creation_serial, entity.id))
        .collect();
    births.sort_unstable();
    state
        .animation_order
        .extend(births.into_iter().map(|(_, id)| id));
    state
        .animation_order
        .sort_by(|a, b| live_actors[b].depth.total_cmp(&live_actors[a].depth));
}

#[derive(Clone, Copy)]
enum DispatchTarget {
    Controller,
    Actor(u64),
}
type DispatchOrder = (i32, u64);

struct DispatchQueue {
    pending: BTreeMap<DispatchOrder, DispatchTarget>,
    next_birth_id: u64,
}

fn resource_index(object: &str) -> i32 {
    crate::catalog::object(object).map_or(i32::MAX, |definition| definition.id)
}
fn controller_object(state: &EndingState) -> &'static str {
    match state.stage {
        EndingStage::Exit => "oTitle",
        EndingStage::Chamber => "oEnd",
        EndingStage::Volcano => "oEnd2",
        EndingStage::Landing => "oEnd3",
        EndingStage::Summary if state.kind == EndingKind::Custom => "oEndCustom",
        EndingStage::Summary => "oEnd3",
        EndingStage::Transition => "oTransition",
        EndingStage::Credits if state.kind == EndingKind::TitleCredits => "oCredits1",
        EndingStage::Credits => "oCredits2",
        EndingStage::Complete => "oEnd3",
    }
}
impl DispatchQueue {
    fn new(game: &Game, state: &EndingState) -> Self {
        let controller = controller_object(state);
        let mut pending = BTreeMap::new();
        let mut controller_id = 0;
        for entity in game.world.entities.iter().filter(|entity| entity.alive) {
            if entity.object == controller {
                controller_id = entity.id;
            } else {
                pending.insert(
                    (resource_index(&entity.object), entity.id),
                    DispatchTarget::Actor(entity.id),
                );
            }
        }
        pending.insert(
            (resource_index(controller), controller_id),
            DispatchTarget::Controller,
        );
        Self {
            pending,
            next_birth_id: game.world.next_id,
        }
    }
    // The current event has already passed this resource's position. Only
    // newborns in later resource families can join the same event pass.
    fn register_later_births(&mut self, game: &Game, cursor: DispatchOrder) {
        if game.world.next_id == self.next_birth_id {
            return;
        }
        for entity in game
            .world
            .entities
            .iter()
            .filter(|entity| entity.alive && entity.id >= self.next_birth_id)
        {
            let key = (resource_index(&entity.object), entity.id);
            if key.0 > cursor.0 {
                self.pending.insert(key, DispatchTarget::Actor(entity.id));
            }
        }
        self.next_birth_id = game.world.next_id;
    }
}
