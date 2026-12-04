//! Resource-ordered phase runners. Births are reconciled between resource lists.
use super::{
    Instance, Phase, alive, is_active, level_step, normal_instance, source_object, sync_newborns,
};
use crate::{Game, InputFrame, PlayerState, RunState, catalog};
use std::{
    collections::HashMap,
    ops::{
        Bound::{Excluded, Unbounded},
        ControlFlow,
    },
};

const GAME_CONTROLLER: i32 = 318;
const LEVEL_CONTROLLER: i32 = 553;

fn next_resource(
    game: &mut Game,
    after: i32,
    pending: impl IntoIterator<Item = i32>,
) -> Option<i32> {
    sync_newborns(game);
    let next = game
        .dispatcher
        .resource_order
        .range((Excluded(after), Unbounded))
        .next()
        .map(|(&resource, _)| resource);
    next.into_iter().chain(pending).min()
}

fn receivers(game: &Game, resource: i32) -> Vec<Instance> {
    game.dispatcher
        .resource_order
        .get(&resource)
        .cloned()
        .unwrap_or_default()
}

pub(super) fn visit_resources(game: &mut Game, mut callback: impl FnMut(&mut Game, Instance)) {
    let mut last = i32::MIN;
    while let Some(resource) = next_resource(game, last, []) {
        for instance in receivers(game, resource) {
            if alive(game, instance) && is_active(game, instance) {
                callback(game, instance);
            }
        }
        last = resource;
    }
}

struct AlarmReceiver {
    first_index: usize,
    any_alive: bool,
    any_active: bool,
}

fn alarm_receivers(game: &Game) -> HashMap<u64, AlarmReceiver> {
    let mut receivers = HashMap::with_capacity(game.world.entities.len());
    for (position, entity) in game.world.entities.iter().enumerate() {
        let entry = receivers.entry(entity.id).or_insert(AlarmReceiver {
            first_index: position,
            any_alive: false,
            any_active: false,
        });
        // Membership and liveness are separate queries, even for duplicate IDs.
        entry.any_alive |= entity.alive;
        entry.any_active |= entity.engine_active;
    }
    receivers
}

fn alarm_slots<'a>(
    game: &'a mut Game,
    instance: Instance,
    singleton: bool,
    indices: &mut Option<HashMap<u64, AlarmReceiver>>,
) -> Option<&'a mut [i32; 12]> {
    if !singleton && let Instance::Entity(id) = instance {
        let entry = indices
            .get_or_insert_with(|| alarm_receivers(game))
            .get(&id)
            .filter(|entry| entry.any_alive && entry.any_active)?;
        return game
            .world
            .entities
            .get_mut(entry.first_index)
            .map(|entity| &mut entity.alarms);
    }
    if alive(game, instance) && is_active(game, instance) {
        return instance.alarms_mut(game);
    }
    None
}

fn alarm_due(timer: &mut i32) -> bool {
    if *timer < 0 {
        return false;
    }
    *timer -= 1;
    *timer == 0
}

pub(super) fn alarms(game: &mut Game) {
    for index in 0..12u8 {
        game.dispatcher.phase = Phase::Alarm(index);
        let mut last = i32::MIN;
        let mut controller_pending = true;
        let mut challenge_pending = crate::hub::challenge_alarm_resource(game);
        while let Some(resource) = next_resource(
            game,
            last,
            controller_pending
                .then_some(GAME_CONTROLLER)
                .into_iter()
                .chain(challenge_pending),
        ) {
            if resource == GAME_CONTROLLER && controller_pending {
                controller_pending = false;
                if alarm_due(&mut game.alarms[index as usize]) {
                    crate::progression::game_alarm(game, index as usize);
                }
            }
            if challenge_pending == Some(resource) {
                challenge_pending = None;
                crate::hub::challenge_alarm(game, index);
            }

            let instances = receivers(game, resource);
            // A singleton keeps the linear path. Only timer writes can occur
            // between callbacks, so larger batches can index the visible vector.
            let singleton = instances.len() == 1;
            let mut indices = None;
            for instance in instances {
                let due = alarm_slots(game, instance, singleton, &mut indices)
                    .is_some_and(|slots| alarm_due(&mut slots[index as usize]));
                if due {
                    // Callbacks can repartition storage or invalidate this index.
                    indices = None;
                    dispatch_alarm(game, instance, index);
                }
            }
            last = resource;
        }
    }
}

fn dispatch_alarm(game: &mut Game, i: Instance, index: u8) {
    match i {
        Instance::Player => crate::player::alarm(game, index),
        Instance::Terrain(_) => crate::traps::alarm(game, i, index),
        Instance::Entity(id) => {
            let object = source_object(game, i);
            if crate::enemies::handles(&object) {
                crate::enemies::alarm(game, id, index);
                // oDamsel is dispatched through the NPC adapter, but its
                // source parent is oItem and it inherits oItem Alarm 2.
                if catalog::is_a(&object, "oItem") {
                    crate::items::alarm(game, id, index);
                }
            } else if crate::items::handles(&object) {
                crate::items::alarm(game, id, index);
            } else if crate::traps::handles(&object) {
                crate::traps::alarm(game, i, index);
                // oBall/oBall2 use the curse adapter but retain their oItem
                // Alarm events through their source parent relationship.
                if catalog::is_a(&object, "oItem") {
                    crate::items::alarm(game, id, index);
                }
            } else {
                crate::world_events::alarm(game, id, index);
            }
        }
    }
}

fn game_controller_step(game: &mut Game, input: &InputFrame) {
    if game.is_level() && game.state != RunState::Dead && game.player.state != PlayerState::Dead {
        *game.data.entry("time".into()).or_default() += 30.0;
        *game.data.entry("xtime".into()).or_default() += 30.0;
    }
    if game.state == RunState::Dead {
        *game.data.entry("death_ticks".into()).or_default() += 1.0;
    }
    crate::traps::pre_tick(game);
    crate::progression::game_step(game, input);
    crate::world_events::fluid_tick(game);
}

pub(super) fn normal_step(game: &mut Game, input: &InputFrame) -> ControlFlow<()> {
    game.dispatcher.phase = Phase::NormalStep;
    // Controllers participate in resource order alongside actual instances.
    let mut last = i32::MIN;
    let mut game_pending = true;
    let mut level_pending = game.is_level();
    while let Some(resource) = next_resource(
        game,
        last,
        game_pending
            .then_some(GAME_CONTROLLER)
            .into_iter()
            .chain(level_pending.then_some(LEVEL_CONTROLLER)),
    ) {
        if resource == GAME_CONTROLLER && game_pending {
            game_pending = false;
            game_controller_step(game, input);
        }
        if resource == LEVEL_CONTROLLER && level_pending {
            level_pending = false;
            level_step(game);
        }
        for instance in receivers(game, resource) {
            if alive(game, instance) && is_active(game, instance) {
                normal_instance(game, instance, input);
                if matches!(game.state, RunState::Transition | RunState::Won) {
                    return ControlFlow::Break(());
                }
            }
        }
        last = resource;
    }
    ControlFlow::Continue(())
}
