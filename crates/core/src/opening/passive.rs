use crate::{Entity, Game, items, world_events};

use super::take_due_alarm;

enum Receiver {
    Item,
    WorldEvent,
}

fn receiver(actor: &Entity) -> Option<Receiver> {
    if items::handles(&actor.object) {
        Some(Receiver::Item)
    } else if world_events::handles(&actor.object) {
        Some(Receiver::WorldEvent)
    } else {
        None
    }
}

pub(super) fn initialize(game: &mut Game) {
    let ids = game
        .world
        .snapshot_entity_ids(|e| e.alive && e.value("opening_created") == 0.);
    for id in ids {
        let actor = game.world.entity_mut(id).unwrap();
        match receiver(actor) {
            Some(Receiver::Item) => items::create_instance(game, id),
            Some(Receiver::WorldEvent) => world_events::init_entity(actor),
            None => {}
        }
        if let Some(e) = game.world.entity_mut(id) {
            e.set_value("opening_created", 1.);
        }
    }
}

pub(super) fn alarms(game: &mut Game) {
    for index in 0..12 {
        if game.world.entities.iter().all(|e| e.alarms[index] <= 0) {
            continue;
        }
        for id in game.world.snapshot_entity_ids(|e| e.alive) {
            if let Some(e) = game.world.entity_mut(id)
                && take_due_alarm(&mut e.alarms[index])
            {
                match receiver(e) {
                    Some(Receiver::Item) => items::alarm(game, id, index as u8),
                    Some(Receiver::WorldEvent) => world_events::alarm(game, id, index as u8),
                    None => {}
                }
            }
        }
    }
}

pub(super) fn step(game: &mut Game) {
    initialize(game);
    world_events::begin_step(game);
    let mut ids: Vec<_> = game
        .world
        .entities
        .iter()
        .filter(|e| e.alive)
        .map(|e| {
            let resource = crate::catalog::object(&e.object).map_or(i32::MAX, |o| o.id);
            (resource, e.id)
        })
        .collect();
    ids.sort_unstable();
    for &(_, id) in &ids {
        match game.world.entity(id).and_then(receiver) {
            Some(Receiver::Item) => items::step_instance(game, id),
            Some(Receiver::WorldEvent) => world_events::step_instance(game, id),
            None => {}
        }
    }
    for (_, id) in ids {
        if game
            .world
            .entity(id)
            .is_some_and(|e| items::handles(&e.object))
        {
            items::end_instance(game, id);
        }
    }
}
