use self::DispatchTarget::{Actor, Controller};
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::BTreeMap;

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
    let Some(mut s) = game
        .ending
        .take_if(|state| state.stage != EndingStage::Complete)
    else {
        return;
    };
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
    if run_events(game, &mut s, input) {
        capture_and_animate(game, &mut s);
        s.previous_up = input.up;
        s.previous_down = input.down;
        game.world.entities.retain(|e| e.alive);
    }
    game.ending = Some(s);
}

fn run_events(game: &mut Game, state: &mut EndingState, input: &InputFrame) -> bool {
    let room = game.world.name.clone();
    // An alarm can start a higher-numbered slot in this same frame. Zero retires to -1.
    for index in 0..state.alarms.len() {
        if state.alarms[index] < 0 && state.actor_alarms.values().all(|a| a[index] < 0) {
            continue;
        }
        if !dispatch(game, state, &room, Event::Alarm(index)) {
            return false;
        }
    }
    if input.music_pressed {
        crate::music::key_pressed(game);
    }
    dispatch(game, state, &room, Event::Step(input))
}

#[derive(Clone, Copy)]
enum Event<'a> {
    Alarm(usize),
    Step(&'a InputFrame),
}

fn dispatch(game: &mut Game, state: &mut EndingState, room: &str, event: Event<'_>) -> bool {
    use Event::{Alarm, Step};

    let running = |game: &Game, state: &EndingState| {
        game.world.name == room && state.stage != EndingStage::Complete
    };
    let mut pending = event_order(game, state);
    while let Some(((resource, id), target)) = pending.pop_first() {
        let first_birth = game.world.next_id;
        match (event, target) {
            (Alarm(index), Controller) if advance_alarm(&mut state.alarms[index]) => {
                controller_alarm(game, state, index);
            }
            (Alarm(index), Actor) => {
                let Some(slots) = state.actor_alarms.get_mut(&id) else {
                    continue;
                };
                if game.world.entity(id).is_none() || !advance_alarm(&mut slots[index]) {
                    continue;
                }
                actor_alarm(game, state, id, index);
            }
            (Alarm(_), Controller) => continue,
            (Step(input), Controller) => controller_step(game, state, input),
            (Step(input), Actor) => {
                let Some(index) = game
                    .world
                    .entities
                    .iter()
                    .position(|e| e.id == id && e.alive)
                else {
                    continue;
                };
                let mut entity = game.world.entities.remove(index);
                actor_step(game, state, &mut entity, input);
                if running(game, state) && entity.alive {
                    let actors = &mut game.world.entities;
                    actors.insert(index.min(actors.len()), entity);
                }
            }
        }
        if !running(game, state) {
            return false;
        }
        // A birth can still receive this event if its resource turn hasn't passed.
        if first_birth != game.world.next_id {
            for e in game
                .world
                .entities
                .iter()
                .filter(|e| e.alive && e.id >= first_birth)
            {
                let next = resource_index(&e.object);
                if next > resource {
                    pending.insert((next, e.id), Actor);
                }
            }
        }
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
    let previous: FxHashSet<_> = state.animation_order.iter().copied().collect();
    let mut depths =
        FxHashMap::with_capacity_and_hasher(game.world.entities.len(), Default::default());
    let mut births = Vec::new();
    for actor in game.world.entities.iter().filter(|actor| actor.alive) {
        depths.entry(actor.id).or_insert_with(|| {
            actor.data.get("depth").copied().unwrap_or_else(|| {
                crate::catalog::object(&actor.object).map_or(0.0, |object| f64::from(object.depth))
            })
        });
        if !previous.contains(&actor.id) {
            births.push((actor.creation_serial, actor.id));
        }
    }
    state.animation_order.retain(|id| depths.contains_key(id));
    births.sort_unstable();
    state
        .animation_order
        .extend(births.into_iter().map(|(_, id)| id));
    state
        .animation_order
        .sort_by(|a, b| depths[b].total_cmp(&depths[a]));
}

enum DispatchTarget {
    Controller,
    Actor,
}

type EventOrder = BTreeMap<(i32, u64), DispatchTarget>;

fn resource_index(object: &str) -> i32 {
    crate::catalog::object(object).map_or(i32::MAX, |definition| definition.id)
}

fn controller_object(state: &EndingState) -> &'static str {
    match state.stage {
        EndingStage::Exit => "oTitle",
        EndingStage::Chamber => "oEnd",
        EndingStage::Volcano => "oEnd2",
        EndingStage::Summary if state.kind == EndingKind::Custom => "oEndCustom",
        EndingStage::Transition => "oTransition",
        EndingStage::Credits if state.kind == EndingKind::TitleCredits => "oCredits1",
        EndingStage::Credits => "oCredits2",
        EndingStage::Landing | EndingStage::Summary | EndingStage::Complete => "oEnd3",
    }
}

fn event_order(game: &Game, state: &EndingState) -> EventOrder {
    let controller = controller_object(state);
    let mut pending = EventOrder::new();
    let mut controller_id = 0;
    for entity in game.world.entities.iter().filter(|entity| entity.alive) {
        if entity.object == controller {
            controller_id = entity.id;
        } else {
            pending.insert((resource_index(&entity.object), entity.id), Actor);
        }
    }
    pending.insert((resource_index(controller), controller_id), Controller);
    pending
}
