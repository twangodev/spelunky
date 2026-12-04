//! Gold Door collision and the end-room exit created after Olmec's death.

use crate::dispatcher::{self, Instance};
use crate::model::{Area, Game, Vec2};

/// oFinalBoss Step opens the authored right-hand door after lava kills Olmec.
pub(crate) fn final_boss_step(game: &mut Game, id: Option<u64>) {
    if game.generation_revision == crate::GenerationRevision::HistoricalV1 {
        if game.world.area != Area::Boss
            || !game.flags.contains("olmec_dead")
            || game.flags.contains("boss_door_open")
        {
            return;
        }
    } else {
        let Some(controller) = id.and_then(|id| game.world.entity_mut(id)) else {
            return;
        };
        if controller.value("olmecDead") == 0.0 || controller.value("doorOpen") != 0.0 {
            return;
        }
        // Classic closes this controller’s one-shot guard before creating the exit.
        controller.data.insert("doorOpen".into(), 1.0);
    }
    game.flags.insert("boss_door_open".into());
    // Classic continues after this source query even when it has no receiver.
    // oFinalBoss has no sprite or mask, so do not approximate the query using
    // an entrance mask; preserve the later authored creations.
    let position = Vec2::new(640.0, 544.0);
    let exit = game.spawn("oXEnd", position);
    if let Some(exit) = game.world.entity_mut(exit) {
        // oXEnd has no own Create; it inherits these oDrawnSprite assignments.
        exit.text.insert("type".into(), String::new());
        exit.data.insert("blinkToggle".into(), 0.0);
    }
    let (x, y) = (40, 35);
    let point = Vec2::new(640.0, 560.0);
    let solid = crate::dispatcher::descendant_instances(game, "oSolid")
        .into_iter()
        .filter(|instance| crate::dispatcher::is_active(game, *instance))
        .find(|instance| match *instance {
            crate::dispatcher::Instance::Entity(id) => {
                game.world.entity(id).is_some_and(|entity| {
                    entity.mask_contains(point, crate::CollisionPrecision::BoundingBox)
                })
            }
            crate::dispatcher::Instance::Terrain(index) => game
                .world
                .tile_collision_mask(
                    (index % game.world.width) as i32,
                    (index / game.world.width) as i32,
                )
                .contains(point, crate::CollisionPrecision::BoundingBox),
            crate::dispatcher::Instance::Player => false,
        });
    if let Some(instance) = solid {
        match instance {
            crate::dispatcher::Instance::Entity(id) => {
                if let Some(entity) = game.world.entity_mut(id) {
                    entity.data.insert("invincible".into(), 1.0);
                }
            }
            crate::dispatcher::Instance::Terrain(index) => {
                set_terrain_instance_invincible(game, index);
            }
            crate::dispatcher::Instance::Player => unreachable!(),
        }
    } else {
        crate::generation::create_runtime_boss_temple(game, x, y);
        set_terrain_instance_invincible(game, y * game.world.width + x);
    }
    game.sound("sndThump", position);
}

fn set_terrain_instance_invincible(game: &mut Game, index: usize) {
    if game.world.width == 0 || index >= game.world.tiles.len() {
        return;
    }
    let center = Vec2::new(
        (index % game.world.width) as f64 * 16.0 + 8.0,
        (index / game.world.width) as f64 * 16.0 + 8.0,
    );
    let metadata = game
        .world
        .entities
        .iter()
        .find(|entity| entity.alive && entity.object == "oTerrainMetadata" && entity.pos == center)
        .map(|entity| entity.id)
        .unwrap_or_else(|| {
            let id = game.world.spawn("oTerrainMetadata", center);
            game.world.entity_mut(id).unwrap().sprite.clear();
            id
        });
    game.world
        .entity_mut(metadata)
        .unwrap()
        .data
        .insert("invincible".into(), 1.0);
}

pub(crate) fn gold_door_collision(game: &mut Game, door_id: u64, other: Instance) {
    let Instance::Entity(sceptre_id) = other else {
        return;
    };
    let Some(door) = game
        .world
        .entity(door_id)
        .filter(|entity| entity.alive && entity.object == "oGoldDoor")
    else {
        return;
    };
    let Some(sceptre) = game
        .world
        .entity(sceptre_id)
        .filter(|entity| entity.alive && crate::catalog::is_a(&entity.object, "oSceptre"))
    else {
        return;
    };
    // The source handler tests other.held on the actual Collision pair. The
    // dispatcher normally guarantees overlap; keep that guard for adapter calls.
    if !sceptre.held || !door.event_intersects(sceptre) {
        return;
    }
    let position = door.pos;
    if game.player.has("Crown") {
        if let Some(item) = game.world.entity_mut(sceptre_id) {
            item.alive = false;
            item.held = false;
        }
        game.player.held = None;
        game.player.pickup_item_type.clear();
        // Classic clears and destroys the held Sceptre, plays the sound,
        // creates oXGold, then destroys the Gold Door. Keep these synchronous
        // effects in the source event order.
        game.sound("sndChestOpen", position);
        crate::world_events::spawn_runtime_object(game, "oXGold", position);
        if let Some(door) = game.world.entity_mut(door_id) {
            door.alive = false;
        }
    } else {
        crate::enemies::shop_dialogue::say(
            game,
            "THE SCEPTRE FITS...",
            "BUT NOTHING IS HAPPENING!",
            100,
        );
    }
}

/// Compatibility path for callers outside Game's authoritative event slices.
/// Derive GoldDoor callbacks from the same active, overlapping instance pairs.
pub(super) fn gold_door_collisions(game: &mut Game) {
    dispatcher::register_instances(game);
    let doors = active_family_entities(game, "oGoldDoor");
    let sceptres = active_family_entities(game, "oSceptre");
    let mut pairs = Vec::new();
    for &sceptre_id in &sceptres {
        for &door_id in &doors {
            let Some(door) = game.world.entity(door_id) else {
                continue;
            };
            let Some(sceptre) = game.world.entity(sceptre_id) else {
                continue;
            };
            if door.event_intersects(sceptre) {
                pairs.push((door_id, sceptre_id));
            }
        }
    }
    for (door_id, sceptre_id) in pairs {
        gold_door_collision(game, door_id, Instance::Entity(sceptre_id));
    }
}

fn active_family_entities(game: &Game, family: &str) -> Vec<u64> {
    dispatcher::descendant_instances(game, family)
        .into_iter()
        .filter(|instance| dispatcher::is_active(game, *instance))
        .filter_map(|instance| match instance {
            Instance::Entity(id) => Some(id),
            _ => None,
        })
        .collect()
}
