//! Ankh revival, Moai room entry, and restoration of the player's active state.

use crate::model::{Area, Game, RunState, VIEW_HEIGHT, VIEW_WIDTH, Vec2};

/// Player Step1933: revival is after ordered hurt and before the dead latch.
pub(crate) fn player_revival(game: &mut Game) {
    if game.is_level()
        || ["hub_sun", "hub_moon", "hub_stars"]
            .iter()
            .any(|flag| game.flags.contains(*flag))
    {
        revive(game);
    }
}

pub(super) fn moai_revival_anchor(game: &Game) -> Option<Vec2> {
    // Implicit oMoai.x/y selects the first current active family member.
    // Raw World births remain visible to direct public adapters, appended
    // after registered entries by creation serial. No query runs Create or
    // mutates family registration; storage only breaks synthetic serial ties.
    let family = crate::dispatcher::descendant_instances(game, "oMoai");
    game.world
        .entities
        .iter()
        .enumerate()
        .filter(|(_, entity)| {
            entity.alive && entity.engine_active && crate::catalog::is_a(&entity.object, "oMoai")
        })
        .min_by_key(|(storage, entity)| {
            family
                .iter()
                .position(|instance| *instance == crate::dispatcher::Instance::Entity(entity.id))
                .map_or((1_u8, entity.creation_serial, *storage), |rank| {
                    (0, rank as u64, *storage)
                })
        })
        .map(|(_, entity)| Vec2::new(entity.pos.x + 24., entity.pos.y + 24.))
}

pub(super) fn revive(game: &mut Game) {
    if game.state == RunState::Dead
        || game.player.health >= 1.0
        || !game.player.equipment.remove("Ankh")
    {
        return;
    }
    let destination = if let Some(moai) = moai_revival_anchor(game) {
        open_moai(game);
        moai
    } else {
        entrance_revival_position(game)
    };
    game.player.pos = destination;
    game.player.previous_pos = destination;
    game.player.vel = Vec2::default();
    game.player.health = 4.0;
    game.player.invincible = 60;
    game.player.data.insert("blink".into(), 60.);
    game.player.data.insert("active".into(), 1.);
    game.player.data.insert("visible".into(), 1.);
    game.player.data.remove("hidden");
    // Revival resets death, not the separate stun flag or its countdown.
    // A fatal explosion therefore retains its source 100-tick stun.
    crate::player::revive(game);
    // oPlayer1's Ankh branch resets the accumulated fall before resuming.
    game.player.data.insert("fall_timer".into(), 0.);
    game.player.data.insert("fall_ticks".into(), 0.);
    for entity in &mut game.world.entities {
        if entity.alive && matches!(entity.object.as_str(), "oBall" | "oChain") {
            entity.pos = destination;
            entity.previous_pos = destination;
        }
    }
    game.camera = Vec2::new(
        (destination.x - VIEW_WIDTH / 2.).max(0.),
        (destination.y - VIEW_HEIGHT / 2.).max(0.),
    );
    game.previous_camera = game.camera;
    game.flags.insert("render_discontinuity".into());
    game.sound("sndTeleport", destination);
    crate::enemies::shop_dialogue::say(game, "THE ANKH SHATTERS!", "YOU HAVE BEEN REVIVED!", 150);
}

fn entrance_revival_position(game: &mut Game) -> Vec2 {
    if game.world.area == Area::Boss {
        return Vec2::new(24., 552.);
    }
    // Activation can rebuild source descendant arrays after depth
    // ordering changes. Query the current array, not a room-Create
    // snapshot or the custom level's selected return entrance.
    crate::dispatcher::activate_object(game, "oEntrance");
    crate::dispatcher::descendant_instances(game, "oEntrance")
        .into_iter()
        .find(|instance| match instance {
            crate::dispatcher::Instance::Entity(id) => game.world.entity(*id).is_some(),
            crate::dispatcher::Instance::Terrain(index) => game
                .world
                .tiles
                .get(*index)
                .is_some_and(|tile| !tile.object.is_empty()),
            crate::dispatcher::Instance::Player => false,
        })
        .map(|instance| {
            let pos = instance.position(game);
            Vec2::new(pos.x + 8., pos.y + 8.)
        })
        .unwrap_or(game.world.entrance)
}

fn open_moai(game: &mut Game) {
    if game.generation_revision == crate::GenerationRevision::SourceClassicV2 {
        // Ankh's `with oMoaiInside { instance_destroy(); }` dispatches
        // the inherited oSolid Destroy event synchronously. Preserve the
        // legacy adapter's direct retirement so HistoricalV1 snapshots
        // keep their established state projection.
        crate::dispatcher::register_instances(game);
        let inside: Vec<_> = crate::dispatcher::descendant_instances(game, "oMoaiInside")
            .into_iter()
            .filter(|instance| crate::dispatcher::is_active(game, *instance))
            .filter_map(|instance| match instance {
                crate::dispatcher::Instance::Entity(id) => Some(id),
                crate::dispatcher::Instance::Terrain(_) | crate::dispatcher::Instance::Player => {
                    None
                }
            })
            .collect();
        for id in inside {
            crate::items::explosives::destroy_solid_self(game, id);
        }
    } else {
        for e in &mut game.world.entities {
            if e.object == "oMoaiInside" {
                e.alive = false;
                e.solid = false;
            }
        }
    }
    game.flags.insert("moai_open".into());
}
