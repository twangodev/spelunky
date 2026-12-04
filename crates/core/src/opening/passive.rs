use crate::{Game, items, world_events};

use super::take_due_alarm;

enum Receiver {
    Item,
    WorldEvent,
}

impl Receiver {
    fn for_object(object: &str) -> Option<Self> {
        if items::handles(object) {
            Some(Self::Item)
        } else if world_events::handles(object) {
            Some(Self::WorldEvent)
        } else {
            None
        }
    }
}

pub(super) fn initialize(game: &mut Game) {
    let ids: Vec<_> = game
        .world
        .entities
        .iter()
        .filter(|e| e.alive && e.value("opening_created") == 0.)
        .map(|e| e.id)
        .collect();
    for id in ids {
        let receiver = Receiver::for_object(&game.world.entity(id).unwrap().object);
        match receiver {
            Some(Receiver::Item) => items::create_instance(game, id),
            Some(Receiver::WorldEvent) => {
                world_events::init_entity(game.world.entity_mut(id).unwrap());
            }
            None => {}
        }
        if let Some(e) = game.world.entity_mut(id) {
            e.data.insert("opening_created".into(), 1.);
        }
    }
}
pub(super) fn alarms(game: &mut Game) {
    for index in 0..12 {
        let ids: Vec<_> = game
            .world
            .entities
            .iter()
            .filter(|e| e.alive)
            .map(|e| e.id)
            .collect();
        for id in ids {
            let Some(e) = game.world.entity_mut(id) else {
                continue;
            };
            if !take_due_alarm(&mut e.alarms[index]) {
                continue;
            }
            match Receiver::for_object(&e.object) {
                Some(Receiver::Item) => items::alarm(game, id, index as u8),
                Some(Receiver::WorldEvent) => world_events::alarm(game, id, index as u8),
                None => {}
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
            (
                crate::catalog::object(&e.object).map_or(i32::MAX, |o| o.id),
                e.id,
            )
        })
        .collect();
    ids.sort_unstable();
    for (_, id) in &ids {
        let receiver = game
            .world
            .entity(*id)
            .and_then(|e| Receiver::for_object(&e.object));
        match receiver {
            Some(Receiver::Item) => items::step_instance(game, *id),
            Some(Receiver::WorldEvent) => world_events::step_instance(game, *id),
            None => {}
        }
    }
    for (_, id) in ids {
        if game
            .world
            .entity(id)
            .is_some_and(|e| items::handles(&e.object))
        {
            items::builtin_motion(game, id);
            items::end_instance(game, id);
        }
    }
}
