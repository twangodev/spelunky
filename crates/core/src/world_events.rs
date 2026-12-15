//! Source world objects and visual effects that have no item/enemy/trap owner.
//! All animation rates below are frames per original 30 Hz simulation tick.
use crate::{Entity, Game, GameEvent, InputFrame, Rect, Vec2, catalog};
#[cfg(test)]
use crate::{VIEW_HEIGHT, VIEW_WIDTH};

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
    create_flames, detritus, detritus_instance_count, initialize_detritus, outside_room,
    spawn_detritus, spawn_effect,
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
            e.data.insert("drip_alarm_adapted".into(), 1.0);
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
            metadata.data.entry("animation_speed".into()).or_insert(0.4);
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
        Vec2::new(actor.pos.x - 8.0, actor.pos.y - 8.0)
    } else {
        actor.pos
    }
}

pub(crate) fn handles(object: &str) -> bool {
    matches!(
        object,
        "oMsgSign"
            | "oEntranceCheck"
            | "oGrave"
            | "oTempleFake"
            | "oTemple"
            | "oCape"
            | "oLamp"
            | "oLampRed"
            | "oTikiTorch"
            | "oHintHand"
            | "oYellHelp"
            | "oLeaves"
            | "oTreeBranch"
            | "oTree"
            | "oPsychicCreateP"
            | "oPsychicCreate2"
            | "oIceBottom"
            | "oFrozenCaveman"
            | "oBlood"
            | "oBone"
            | "oDetritus"
            | "oFlame"
            | "oLava"
            | "oPoof"
            | "oSmokePuff"
            | "oBloodSpark"
            | "oBloodTrail"
            | "oBubble"
            | "oSplash"
            | "oBurn"
            | "oFlareSpark"
            | "oLaserExplode"
            | "oFlameTrail"
            | "oYellowTrail"
            | "oLaserTrail"
            | "oWeb"
            | "oBones"
            | "oFakeBones"
            | "oParaUsed"
            | "oParachute"
            | "oSmallCollect"
            | "oBigCollect"
            | "oHeart"
            | "oItemsGet"
            | "oRubbleDark"
    ) || catalog::is_a(object, "oRubblePiece")
}

pub(crate) fn follow_dummy_cape(cape: &mut Entity, dummy: &Entity) {
    let (sprite, dx, dy, depth) = match dummy.sprite.as_str() {
        "sPExit" | "sDamselExit" | "sTunnelExit" => ("sCapeBack", 0.0, 4.0, 0.0),
        "sRunLeft" | "sDamselRunL" | "sTunnelRunL" => ("sCapeRight", -4.0, -2.0, 100.0),
        _ => ("sCapeDR", -4.0, -2.0, 100.0),
    };
    cape.pos = Vec2::new(dummy.pos.x + dx, dummy.pos.y + dy);
    cape.set_sprite(sprite);
    cape.data.insert("depth".into(), depth);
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
    let open = player
        .data
        .get("cape_open")
        .is_some_and(|&value| value > 0.0);
    cape.data.insert("open".into(), f64::from(open));
    if (crate::player::source_climbing(game) || player.is_exiting()) && player.attack_timer == 0 {
        cape.pos = Vec2::new(player.pos.x, player.pos.y + 4.0);
        cape.set_sprite("sCapeBack");
        cape.data.insert("depth".into(), 0.0);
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
        cape.pos = Vec2::new(player.pos.x + dx, player.pos.y - 2.0);
        cape.set_sprite(sprite);
        cape.data.insert("depth".into(), 100.0);
    }
    if player.data.get("visible") == Some(&0.0) {
        cape.alive = false;
    }
}

pub(crate) fn step_instance(game: &mut Game, id: u64) {
    let Some(index) = game
        .world
        .entities
        .iter()
        .position(|e| e.id == id && e.alive)
    else {
        return;
    };
    let mut e = game.world.entities[index].clone();
    let Some(object) = crate::dispatcher::live_entity_source_name(game, id) else {
        return;
    };
    match object {
        "oCape" => step_cape(game, &mut e),
        "oEntranceCheck" => {
            // This parentless object has no Create default for dir.
            let Some(dir) = e.data.get("dir") else {
                *game.data.entry("source_runtime_errors".into()).or_default() += 1.0;
                game.events.push(GameEvent::Message(
                    "SOURCE RUNTIME ERROR: oEntranceCheck Step reads undefined dir; code block aborted."
                        .into(),
                ));
                return;
            };
            e.pos.x += if *dir == 0.0 { -16.0 } else { 16.0 };
        }
        "oTempleFake" => temple::fake_step(game, &mut e),
        "oGrave" => {
            let view = game.simulation_view_rect();
            // oGrave owns Step: no inherited Solid Step or clean-death gate.
            // Its source query uses the origin, not the sprite center.
            if e.pos.x > view.x - 20.0
                && e.pos.x < view.x + view.w + 4.0
                && e.pos.y > view.y - 20.0
                && e.pos.y < view.y + view.h + 4.0
                && !point_family(game, Vec2::new(e.pos.x, e.pos.y + 16.0), "oSolid")
            {
                crate::items::explosives::destroy_solid_self(game, id);
            }
            // Destroy can append rubble and retire this receiver. Do not write
            // the pre-callback clone back over the marked/dead instance.
            return;
        }
        "oTree" => vegetation::tree(game, &mut e),
        "oLeaves" | "oTreeBranch" => {
            if object == "oLeaves" && e.value("leaves_initialized") == 0.0 {
                vegetation::create_runtime_leaves(game, id);
                e = game.world.entities[index].clone();
            }
            vegetation::canopy(game, &mut e);
        }
        "oPsychicCreateP" | "oPsychicCreate2" => psychic::psychic_create(game, &mut e),
        "oIceBottom" => {
            e.alive = point_family(game, Vec2::new(e.pos.x + 8.0, e.pos.y - 1.0), "oSolid")
        }
        "oFrozenCaveman" => {
            if !point_family(game, e.pos, "oIce") {
                destroy_frozen_caveman(game, id);
            }
            // The shared Destroy callback owns the stored receiver, including
            // its retirement before the synchronous Caveman Create.
            return;
        }
        "oDetritus" | "oBlood" | "oBone" => detritus(game, &mut e),
        "oFlame" => particles::flame(game, &mut e),
        "oWeb" => {
            // Classic updates alpha from the current life before aging the
            // dying web, then destroys it once life reaches one.
            let life = e.value("life");
            e.data.insert("image_alpha".into(), life / 12.0);
            if e.value("dying") != 0.0 {
                e.data.insert("life".into(), life - 0.02);
            }
            if e.value("life") <= 1.0 {
                e.alive = false;
            }
        }
        "oLava" => fluid::lava(game, &mut e),
        "oPoof" | "oSmokePuff" | "oBloodSpark" | "oBloodTrail" | "oBubble" | "oSplash"
        | "oBurn" | "oFlareSpark" | "oLaserExplode" | "oFlameTrail" | "oYellowTrail"
        | "oLaserTrail" => particles::effect(game, &mut e),
        "oBones" | "oFakeBones" | "oParaUsed" => particles::fallen_decoration(game, &mut e),
        "oParachute" => e.pos = Vec2::new(game.player.pos.x - 8.0, game.player.pos.y - 16.0),
        "oYellHelp" => e.pos.y -= 0.1,
        "oSmallCollect" | "oBigCollect" | "oHeart" | "oItemsGet" => {
            particles::collect_effect(&mut e)
        }
        "oRubbleDark" => {
            e.pos.y += e.vel.y;
            e.vel.y += 0.6;
            if point_family(game, e.pos, "oBrick") || point_family(game, e.pos, "oBlock") {
                e.alive = false;
            }
        }
        _ if catalog::is_a(object, "oRubblePiece") => particles::rubble(game, &mut e),
        _ => {}
    }
    game.world.entities[index] = e;
}

pub(crate) fn alarm(game: &mut Game, id: u64, index: u8) {
    let Some(mut e) = game.world.entity(id).cloned() else {
        return;
    };
    match (e.object.as_str(), index) {
        ("oSmallCollect" | "oBigCollect" | "oHeart" | "oItemsGet" | "oYellHelp", 0) => {
            e.alive = false
        }
        ("oBlood", 1) => {
            e.data.insert("invincible".into(), 0.0);
            e.data.insert("bounce".into(), 1.0);
        }
        ("oBlood", 2) => {
            e.data.insert("collectible".into(), 1.0);
        }
        ("oBlood" | "oFlame", 0) => {
            let blood = e.object == "oBlood";
            if !blood || !game.flags.contains("low_graphics") {
                let trail = if blood { "oBloodTrail" } else { "oFlameTrail" };
                if game
                    .world
                    .live_named(trail)
                    .filter(|e| e.engine_active)
                    .take(12)
                    .count()
                    < 12
                {
                    spawn_effect(game, trail, e.pos);
                }
                e.alarms[0] = if blood { 4 } else { 2 };
            }
        }
        ("oIceBottom", 0) => {
            spawn_runtime_object(game, "oDrip", Vec2::new(e.pos.x + 8.0, e.pos.y + 4.0));
            e.alarms[0] = (20 + game.rng.range(381)) as i32;
        }
        _ => {}
    }
    game.world.replace_stored_entity(id, e);
}

pub(crate) fn animation_end(game: &mut Game, id: u64) {
    let Some(mut e) = game.world.entity(id).cloned() else {
        return;
    };
    match e.object.as_str() {
        "oPoof" | "oSmokePuff" | "oBloodSpark" | "oBloodTrail" | "oBubble" | "oSplash"
        | "oBurn" | "oFlareSpark" | "oLaserExplode" | "oFlameTrail" | "oYellowTrail"
        | "oLaserTrail" | "oLavaDrip" | "oPsychicCreateP" | "oPsychicCreate2" => e.alive = false,
        "oBone" if e.value("dying") != 0.0 => e.alive = false,
        "oParachute" if e.sprite == "sParaOpen" => e.set_sprite("sParachute"),
        "oFakeBones" if e.sprite == "sSkeletonCreateL" => {
            game.spawn("oSkeleton", e.pos);
            e.alive = false;
        }
        _ => {}
    }
    game.world.replace_stored_entity(id, e);
}

fn entrance_check_arrow_type(game: &Game, other: crate::dispatcher::Instance) -> bool {
    let receiver = match other {
        crate::dispatcher::Instance::Entity(id) => game.world.entity(id),
        crate::dispatcher::Instance::Terrain(index) => {
            let origin = game.world.tile_origin(index);
            let center = Vec2::new(origin.x + 8.0, origin.y + 8.0);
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
        "oWeb" => collide_web(game, &mut e, other, families),
        "oEntranceCheck" if families.contains(&"oSolid") => {
            if entrance_check_arrow_type(game, other) {
                match other {
                    crate::dispatcher::Instance::Entity(other_id) => {
                        crate::items::explosives::destroy_solid_self(game, other_id);
                    }
                    crate::dispatcher::Instance::Terrain(index) => {
                        crate::items::explosives::destroy_terrain_self(
                            game,
                            index % game.world.width,
                            index / game.world.width,
                        );
                    }
                    crate::dispatcher::Instance::Player => {}
                }
            }
            e.alive = false;
        }
        "oPsychicCreateP" if families.contains(&"oSolid") => e.alive = false,
        "oFlame" if families.contains(&"oWater") => {
            spawn_effect(game, "oSmokePuff", e.pos);
            particles::destroy_detritus(game, &mut e);
        }
        "oMsgSign" if families.contains(&"oCharacter") => messages::sign(game, &e),
        "oParachute" if families.contains(&"oItem") => {
            if let crate::dispatcher::Instance::Entity(other_id) = other
                && game
                    .world
                    .entity(other_id)
                    .is_some_and(|other| other.vel.x > 0.0 || other.vel.y > 0.0)
            {
                spawn_runtime_object(game, "oParaUsed", e.pos);
                e.alive = false;
                game.player.data.insert("parachute_open".into(), 0.0);
            }
        }
        _ => {}
    }
    game.world.replace_stored_entity(id, e);
}

fn collide_web(
    game: &mut Game,
    web: &mut Entity,
    other: crate::dispatcher::Instance,
    families: &[&str],
) {
    if ["oWater", "oLaser", "oSlash"]
        .iter()
        .any(|family| families.contains(family))
    {
        // These source handlers destroy the web instead of trapping a target.
        web.alive = false;
        return;
    }
    let crate::dispatcher::Instance::Entity(id) = other else {
        return;
    };
    let Some(target) = game.world.entity_mut(id) else {
        return;
    };

    let source_type = target
        .text
        .get("type")
        .map(String::as_str)
        .unwrap_or_default();
    if families.contains(&"oEnemy") {
        match source_type {
            "Spider" | "Giant Spider" => return,
            "Magma Man" => web.alive = false,
            "Shopkeeper" if target.health > 0 => target.state = 2,
            _ => {}
        }
        stop_source_motion(target);
    } else if families.contains(&"oItem") {
        if !target.held && source_type != "Rope" {
            stop_source_motion(target);
        }
    } else if families.contains(&"oRubblePiece") {
        stop_source_motion(target);
        target.set_image_speed(0.0);
    } else if families.contains(&"oTreasure") {
        stop_source_motion(target);
    }
}

fn stop_source_motion(entity: &mut Entity) {
    entity.vel = Vec2::default();
    entity.data.insert("xVel".into(), 0.0);
    entity.data.insert("yVel".into(), 0.0);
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
                crate::dispatcher::live_entity_source_name(game, e.id),
                Some("oTree" | "oLeaves" | "oTreeBranch")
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
    stored.data.insert("destroy_done".into(), 1.0);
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
    if adapted
        || game.flags.contains("cleanSolids")
        || game.data.get("cleanSolids").copied().unwrap_or(0.0) != 0.0
    {
        return;
    }
    let id = game.spawn("oCaveman", pos);
    let caveman = game.world.entity_mut(id).unwrap();
    caveman.state = 98;
    caveman.timer = caveman.value("stun_time") as u32;
    caveman.data.insert("invincible".into(), 20.0);
}

pub(crate) fn sync_parachute(game: &mut Game) {
    let open = game
        .player
        .data
        .get("parachute_open")
        .copied()
        .unwrap_or(0.0)
        != 0.0
        && game.player.health > 0.0
        && game.player.state != crate::PlayerState::Dead
        && !game.player.is_stunned();
    let existing = game
        .world
        .snapshot_entity_ids(|e| e.alive && e.object == "oParachute");
    if open && existing.is_empty() {
        game.world.spawn(
            "oParachute",
            Vec2::new(game.player.pos.x - 8.0, game.player.pos.y - 16.0),
        );
    }
    if !open {
        game.player.data.insert("parachute_open".into(), 0.0);
        for id in existing {
            if let Some(e) = game.world.entity_mut(id) {
                e.alive = false;
            }
            spawn_runtime_object(
                game,
                "oParaUsed",
                Vec2::new(game.player.pos.x - 8.0, game.player.pos.y - 24.0),
            );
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
