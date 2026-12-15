//! Source world objects and visual effects that have no item/enemy/trap owner.
//! All animation rates below are frames per original 30 Hz simulation tick.
use crate::{Entity, Game, InputFrame, Rect, Vec2, catalog};
#[cfg(test)]
use crate::{GameEvent, VIEW_HEIGHT, VIEW_WIDTH};

/// GameMaker's distance_to_object measures between inclusive bounding boxes.
pub(crate) fn mask_distance(a: Rect, b: Rect) -> f64 {
    if !a.is_valid() || !b.is_valid() {
        return f64::INFINITY;
    }
    let dx = (a.x - (b.x + b.w - 1.0))
        .max(b.x - (a.x + a.w - 1.0))
        .max(0.0);
    let dy = (a.y - (b.y + b.h - 1.0))
        .max(b.y - (a.y + a.h - 1.0))
        .max(0.0);
    dx.hypot(dy)
}

mod direct_terrain_create;
mod fluid;
mod light;
mod messages;
mod particles;
mod psychic;
mod source_create;
mod temple;
mod vegetation;

pub(crate) use fluid::{fluid_tick, initialize_source_lava_create};
pub use light::screen_red_lamp_distances;
pub(crate) use light::{lighting_tick, sample_light_distances};
pub(crate) use messages::{begin_step, message_draw};
pub(crate) use particles::{
    detritus, detritus_burst, explosion_flames, initialize_detritus, outside_room, spawn_detritus,
    spawn_effect,
};
pub(crate) use psychic::{
    psychic_direction, qualified_olmec_target, spawn_psychic_create_2,
    spawn_psychic_create_2_without_owner, spawn_psychic_create_p,
};
pub(crate) use source_create::{
    create_instance, create_local, init_entity, initialize_solid, initialize_source_ball_create,
    initialize_source_big_treasure_create, initialize_source_drawn_sprite_create,
    initialize_source_ending_silhouette_create, initialize_source_generated_create,
    spawn_runtime_object,
};
pub(crate) use vegetation::{initialize_leaves, initialize_tree};

#[cfg(test)]
use particles::displacement;
#[cfg(test)]
use source_create::source_uses_make_active;

fn in_cemetery(game: &Game) -> bool {
    game.flags.contains("cemetery") || game.flags.contains("cemetary")
}

pub(crate) fn prepare_tick(game: &mut Game) {
    vegetation::register_raw_trees(game);
    for index in 0..game.world.entities.len() {
        let e = &mut game.world.entities[index];
        if e.object == "oIceBottom"
            && e.value("drip_alarm_adapted") == 0.0
            && let Some(value) = e.data.get("drip_alarm")
        {
            e.alarms[0] = *value as i32;
            e.set_value("drip_alarm_adapted", 1.0);
        }
        if e.object != "oTerrainMetadata" {
            continue;
        }
        let x = (e.pos.x / 16.0).floor() as i32;
        let y = (e.pos.y / 16.0).floor() as i32;
        if game
            .world
            .tile(x, y)
            .is_some_and(|tile| tile.object == "oLava")
        {
            let metadata = &mut game.world.entities[index];
            metadata.set_default("animation_speed", 0.4);
            if let Some(object) = catalog::object("oLava") {
                metadata
                    .text
                    .entry("terrain_sprite".into())
                    .or_insert_with(|| object.sprite.clone());
            }
        }
    }
}

fn terrain_origin(actor: &Entity) -> Vec2 {
    if actor.object == "oTerrainMetadata" {
        actor.pos.offset(-8.0, -8.0)
    } else {
        actor.pos
    }
}

pub(crate) fn follow_dummy_cape(cape: &mut Entity, dummy: &Entity) {
    let (sprite, dx, dy, depth) = match dummy.sprite.as_str() {
        "sPExit" | "sDamselExit" | "sTunnelExit" => ("sCapeBack", 0.0, 4.0, 0.0),
        "sRunLeft" | "sDamselRunL" | "sTunnelRunL" => ("sCapeRight", -4.0, -2.0, 100.0),
        _ => ("sCapeDR", -4.0, -2.0, 100.0),
    };
    cape.pos = dummy.pos.offset(dx, dy);
    cape.set_sprite(sprite);
    cape.set_value("depth", depth);
}

fn step_cape(game: &Game, cape: &mut Entity) {
    if let Some(dummy) = game.world.first_live("oPDummy") {
        return follow_dummy_cape(cape, dummy);
    }
    if game.world.has_live("oTransition") {
        cape.alive = false;
        return;
    }

    let player = &game.player;
    let open = player.value("cape_open") > 0.0;
    cape.set_value("open", f64::from(open));
    if (crate::player::source_climbing(game) || player.is_exiting()) && player.attack_timer == 0 {
        cape.pos = Vec2::new(player.pos.x, player.pos.y + 4.0);
        cape.set_sprite("sCapeBack");
        cape.set_value("depth", 0.0);
    } else {
        let (left, right) = if open {
            ("sCapeUL", "sCapeUR")
        } else if player.vel.x.abs() > 0.0 {
            ("sCapeLeft", "sCapeRight")
        } else {
            ("sCapeDL", "sCapeDR")
        };
        let (sprite, dx) = if player.facing > 0 {
            (right, -4.0)
        } else {
            (left, 4.0)
        };
        cape.pos = player.pos.offset(dx, -2.0);
        cape.set_sprite(sprite);
        cape.set_value("depth", 100.0);
    }
    if player.data.get("visible") == Some(&0.0) {
        cape.alive = false;
    }
}

enum Behavior {
    NoStep,
    TimedPopup,
    OneShotAnimation,
    InPlace(fn(&mut Game, usize)),
    Snapshot(fn(&mut Game, &mut Entity)),
}

pub(crate) fn handles(object: &str) -> bool {
    behavior(object).is_some()
}

pub(crate) fn step_instance(game: &mut Game, id: u64) {
    use Behavior::*;
    let Some((index, object)) = crate::dispatcher::live_entity_source(game, id) else {
        return;
    };
    match behavior(object) {
        Some(TimedPopup) => particles::popup(&mut game.world.entities[index]),
        Some(OneShotAnimation) => step_snapshot(game, index, particles::effect),
        Some(InPlace(step)) => step(game, index),
        Some(Snapshot(step)) => step_snapshot(game, index, step),
        Some(NoStep) | None => {}
    }
}

fn behavior(object: &str) -> Option<Behavior> {
    use Behavior::*;
    Some(match object {
        "oPoof" | "oSmokePuff" | "oBloodSpark" | "oBloodTrail" | "oBubble" | "oSplash"
        | "oBurn" | "oFlareSpark" | "oLaserExplode" | "oFlameTrail" | "oYellowTrail"
        | "oLaserTrail" => OneShotAnimation,
        "oSmallCollect" | "oBigCollect" | "oHeart" | "oItemsGet" | "oYellHelp" => TimedPopup,
        "oMsgSign" | "oTemple" | "oLamp" | "oLampRed" | "oTikiTorch" | "oHintHand" => NoStep,
        "oEntranceCheck" => InPlace(|game, index| {
            let e = &mut game.world.entities[index];
            let Some(dir) = e.data.get("dir") else {
                return game.source_runtime_error(
                    "oEntranceCheck Step reads undefined dir; code block aborted.",
                );
            };
            e.pos.x += if *dir == 0.0 { -16.0 } else { 16.0 };
        }),
        "oGrave" => InPlace(|game, index| {
            let grave = &game.world.entities[index];
            let pos = grave.pos;
            // Grave uses its origin and bypasses the inherited clean-death gate.
            if in_view(game, pos, 20.0, 4.0)
                && !point_family(game, Vec2::new(pos.x, pos.y + 16.0), "oSolid")
            {
                crate::items::explosives::destroy_solid_self(game, grave.id);
            }
        }),
        "oTree" | "oLeaves" | "oTreeBranch" => InPlace(vegetation::step),
        "oIceBottom" => InPlace(|game, index| {
            let point = game.world.entities[index].pos.offset(8.0, -1.0);
            game.world.entities[index].alive = point_family(game, point, "oSolid");
        }),
        "oFrozenCaveman" => InPlace(|game, index| {
            let e = &game.world.entities[index];
            if !point_family(game, e.pos, "oIce") {
                destroy_frozen_caveman(game, e.id);
            }
        }),
        "oWeb" => InPlace(|game, index| {
            let web = &mut game.world.entities[index];
            let life = web.value("life");
            web.set_value("image_alpha", life / 12.0);
            if web.value("dying") != 0.0 {
                web.set_value("life", life - 0.02);
            }
            if web.value("life") <= 1.0 {
                web.alive = false;
            }
        }),
        "oParachute" => InPlace(|game, index| {
            game.world.entities[index].pos = game.player.pos.offset(-8.0, -16.0)
        }),
        "oRubbleDark" => Snapshot(|game, e| {
            e.pos.y += e.vel.y;
            e.vel.y += 0.6;
            if point_family(game, e.pos, "oBrick") || point_family(game, e.pos, "oBlock") {
                e.alive = false;
            }
        }),
        "oCape" => Snapshot(|game, e| step_cape(game, e)),
        "oTempleFake" => Snapshot(temple::fake_step),
        "oPsychicCreateP" | "oPsychicCreate2" => Snapshot(psychic::psychic_create),
        "oDetritus" | "oBlood" | "oBone" => Snapshot(detritus),
        "oFlame" => Snapshot(particles::flame),
        "oLava" => Snapshot(fluid::lava),
        "oBones" | "oFakeBones" | "oParaUsed" => Snapshot(particles::fallen_decoration),
        _ if catalog::is_a(object, "oRubblePiece") => {
            Snapshot(|game, e| particles::rubble(game, e))
        }
        _ => return None,
    })
}

fn in_view(game: &Game, pos: Vec2, before: f64, after: f64) -> bool {
    let view = game.simulation_view_rect();
    pos.x > view.x - before
        && pos.x < view.x + view.w + after
        && pos.y > view.y - before
        && pos.y < view.y + view.h + after
}

/// Nested callbacks and world queries still observe the original receiver until Step completes.
fn step_snapshot(game: &mut Game, index: usize, step: impl FnOnce(&mut Game, &mut Entity)) {
    let mut receiver = game.world.entities[index].clone();
    step(game, &mut receiver);
    game.world.entities[index] = receiver;
}

pub(crate) fn alarm(game: &mut Game, id: u64, index: u8) {
    let Some(mut e) = game.world.entity(id).cloned() else {
        return;
    };
    match (e.object.as_str(), index) {
        (object, 0) if matches!(behavior(object), Some(Behavior::TimedPopup)) => e.alive = false,
        ("oBlood", 1) => {
            e.set_value("invincible", 0.0);
            e.set_value("bounce", 1.0);
        }
        ("oBlood", 2) => {
            e.set_value("collectible", 1.0);
        }
        ("oBlood" | "oFlame", 0) => {
            let blood = e.object == "oBlood";
            if !blood || !game.flags.contains("low_graphics") {
                let trail = if blood { "oBloodTrail" } else { "oFlameTrail" };
                if game.world.active_named(trail).take(12).count() < 12 {
                    spawn_effect(game, trail, e.pos);
                }
                e.alarms[0] = if blood { 4 } else { 2 };
            }
        }
        ("oIceBottom", 0) => {
            spawn_runtime_object(game, "oDrip", e.pos.offset(8.0, 4.0));
            e.alarms[0] = (20 + game.rng.range(381)) as i32;
        }
        _ => {}
    }
    game.world.replace_stored_entity(id, e);
}

pub(crate) fn animation_end(game: &mut Game, id: u64) {
    if let Some(bones) = game.world.entity(id)
        && bones.object == "oFakeBones"
        && bones.sprite == "sSkeletonCreateL"
    {
        // Skeleton Create must see the original slots until the callback completes.
        let mut retired = bones.clone();
        game.spawn("oSkeleton", retired.pos);
        retired.alive = false;
        return game.world.replace_stored_entity(id, retired);
    }
    let Some(slot) = game.world.live_receiver_slot(id) else {
        return;
    };
    let e = &mut game.world.entities[slot];
    match e.object.as_str() {
        "oLavaDrip" | "oPsychicCreateP" | "oPsychicCreate2" => e.alive = false,
        object if matches!(behavior(object), Some(Behavior::OneShotAnimation)) => e.alive = false,
        "oBone" if e.value("dying") != 0.0 => e.alive = false,
        "oParachute" if e.sprite == "sParaOpen" => e.set_sprite("sParachute"),
        _ => {}
    }
}

fn entrance_check_arrow_type(game: &Game, other: crate::dispatcher::Instance) -> bool {
    let receiver = match other {
        crate::dispatcher::Instance::Entity(id) => game.world.entity(id),
        crate::dispatcher::Instance::Terrain(index) => {
            let origin = game.world.tile_origin(index);
            let center = origin.offset(8.0, 8.0);
            let serial = game.world.tiles[index].creation_serial.to_string();
            let descriptors = || {
                game.world
                    .live_named("oTerrainMetadata")
                    .filter(move |entity| entity.pos == center)
            };
            // Prefer a bound descriptor to a legacy coordinate match. A stale
            // binding must never become a legacy fallback.
            descriptors()
                .find(|entity| entity.text.get("source_terrain_serial") == Some(&serial))
                .or_else(|| {
                    descriptors().find(|entity| !entity.text.contains_key("source_terrain_serial"))
                })
        }
        crate::dispatcher::Instance::Player => None,
    };
    if let Some(kind) = receiver.and_then(|entity| entity.text.get("type")) {
        return kind == "Arrow Trap";
    }
    catalog::is_any_a(
        other.object(game),
        &[
            "oArrowTrapLeft",
            "oArrowTrapRight",
            "oArrowRepeaterL",
            "oArrowRepeaterR",
            "oTemp",
        ],
    )
}

pub(crate) fn collision(game: &mut Game, id: u64, other: crate::dispatcher::Instance) {
    let Some(mut e) = game.world.entity(id).cloned() else {
        return;
    };
    let families = catalog::object_ancestors(other.object(game)).unwrap_or_default();
    match e.object.as_str() {
        "oWeb" => {
            let destroyed = ["oWater", "oLaser", "oSlash"]
                .iter()
                .any(|family| families.contains(family));
            if destroyed
                || crate::traps::entangle_in_web(game, other, families, |target| {
                    target.text.get("type").map_or("", String::as_str)
                })
            {
                e.alive = false;
            }
        }
        "oEntranceCheck" if families.contains(&"oSolid") => {
            if entrance_check_arrow_type(game, other) {
                other.destroy_solid_self(game);
            }
            e.alive = false;
        }
        "oPsychicCreateP" if families.contains(&"oSolid") => e.alive = false,
        "oFlame" if families.contains(&"oWater") => {
            spawn_effect(game, "oSmokePuff", e.pos);
            particles::destroy_detritus(game, &mut e);
        }
        "oMsgSign" if families.contains(&"oCharacter") => messages::sign(game, &e),
        "oParachute"
            if families.contains(&"oItem")
                && other
                    .live_entity(&game.world)
                    .is_some_and(|item| item.vel.x > 0.0 || item.vel.y > 0.0) =>
        {
            spawn_runtime_object(game, "oParaUsed", e.pos);
            e.alive = false;
            game.player.set_value("parachute_open", 0.0);
        }
        _ => {}
    }
    game.world.replace_stored_entity(id, e);
}

/// Legacy focused harness; production uses the source phase dispatcher.
pub fn tick(game: &mut Game, _input: &InputFrame) {
    prepare_tick(game);
    sync_parachute(game);
    let count = game.world.entities.len();
    vegetation::canopy_tick(game, count);
    let ids: Vec<_> = game
        .world
        .entities
        .iter()
        .take(count)
        .filter(|e| {
            !matches!(
                crate::dispatcher::live_entity_source(game, e.id),
                Some((_, "oTree" | "oLeaves" | "oTreeBranch"))
            )
        })
        .map(|e| e.id)
        .collect();
    for id in ids {
        step_instance(game, id);
    }
}

fn point_family(game: &Game, point: Vec2, family: &str) -> bool {
    game.world.point_family_active(point, family)
}

/// oFrozenCaveman own Destroy is synchronous and runs only once. Its local
/// cleanDeath is irrelevant: the source guards only global.cleanSolids.
pub(crate) fn destroy_frozen_caveman(game: &mut Game, id: u64) {
    let Some(stored) = game.world.entity_mut(id) else {
        return;
    };
    if stored.value("destroy_done") != 0.0 {
        return;
    }
    stored.alive = false;
    stored.set_value("destroy_done", 1.0);
    let pos = stored.pos;
    // Generated ice stores the frozen occupant on terrain metadata, whose
    // destruction adapter already owns its release. Explicit instances (e.g.
    // imported rooms) need the source Destroy event here instead.
    let adapted = game.world.stored_named("oTerrainMetadata").any(|other| {
        other.value("frozen_caveman") != 0.0
            && (other.value("frozen_caveman_released") != 0.0
                || other.value("frozen_caveman_release_pending") != 0.0)
            && (other.pos.x / 16.0).floor() == (pos.x / 16.0).floor()
            && (other.pos.y / 16.0).floor() == (pos.y / 16.0).floor()
    });
    if adapted || game.flags.contains("cleanSolids") || game.value("cleanSolids") != 0.0 {
        return;
    }
    let caveman = game.spawn_mut("oCaveman", pos);
    caveman.state = 98;
    caveman.timer = caveman.value("stun_time") as u32;
    caveman.set_value("invincible", 20.0);
}

pub(crate) fn sync_parachute(game: &mut Game) {
    let open = game.player.value("parachute_open") != 0.0
        && game.player.health > 0.0
        && game.player.state != crate::PlayerState::Dead
        && !game.player.is_stunned();
    let existing = game
        .world
        .snapshot_entity_ids(|e| e.alive && e.object == "oParachute");
    if open && existing.is_empty() {
        game.world
            .spawn("oParachute", game.player.pos.offset(-8.0, -16.0));
    }
    if !open {
        game.player.set_value("parachute_open", 0.0);
        for id in existing {
            if let Some(e) = game.world.entity_mut(id) {
                e.alive = false;
            }
            spawn_runtime_object(game, "oParaUsed", game.player.pos.offset(-8.0, -24.0));
        }
    }
}

#[cfg(test)]
mod bubble_raw_point_tests;
#[cfg(test)]
mod detritus_source_contract_tests;
#[cfg(test)]
mod grave_step_tests;
#[cfg(test)]
mod message_callback_gate_tests;
#[cfg(test)]
mod particle_cap_membership_source_tests;
#[cfg(test)]
mod source_create_variable_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod web_source_contract_tests;
#[cfg(test)]
mod world_point_source_tests;
