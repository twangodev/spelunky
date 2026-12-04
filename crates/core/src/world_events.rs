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
    create_instance, create_local, init_entity, initialize_source_ball_create,
    initialize_source_big_treasure_create, initialize_source_drawn_sprite_create,
    initialize_source_ending_silhouette_create, initialize_source_generated_create,
    spawn_runtime_object,
};
pub(crate) use vegetation::{initialize_leaves, initialize_tree};

#[cfg(test)]
use particles::{bubble_water_point, displacement};
#[cfg(test)]
use source_create::{SOURCE_CREATE_SKIPS_DRAWN_SPRITE, source_uses_make_active};

pub(crate) fn prepare_tick(game: &mut Game) {
    vegetation::register_raw_trees(game);
    for e in &mut game.world.entities {
        if e.object == "oIceBottom" && e.value("drip_alarm_adapted") == 0.0 {
            if let Some(value) = e.data.get("drip_alarm") {
                e.alarms[0] = *value as i32;
                e.data.insert("drip_alarm_adapted".into(), 1.0);
            }
        }
        if e.object == "oTerrainMetadata" {
            let x = (e.pos.x / 16.0).floor() as i32;
            let y = (e.pos.y / 16.0).floor() as i32;
            let index = (x >= 0
                && y >= 0
                && (x as usize) < game.world.width
                && (y as usize) < game.world.height)
                .then_some(y.max(0) as usize * game.world.width + x.max(0) as usize);
            if let Some(tile) = index.and_then(|index| game.world.tiles.get(index)) {
                if tile.object == "oLava" {
                    e.data.entry("animation_speed".into()).or_insert(0.4);
                    if let Some(object) = catalog::object(&tile.object) {
                        e.text
                            .entry("terrain_sprite".into())
                            .or_insert_with(|| object.sprite.clone());
                    }
                }
            }
        }
    }
}

pub(crate) fn source_object(game: &Game, id: u64) -> Option<String> {
    let e = game.world.entity(id)?;
    if e.object != "oTerrainMetadata" {
        return Some(e.object.clone());
    }
    let x = (e.pos.x / 16.0).floor() as i32;
    let y = (e.pos.y / 16.0).floor() as i32;
    let object = &game.world.tile(x, y)?.object;
    matches!(object.as_str(), "oTree" | "oLava").then(|| object.clone())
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
    let Some(object) = source_object(game, id) else {
        return;
    };
    match object.as_str() {
        "oCape" => {
            let dummy = game
                .world
                .entities
                .iter()
                .find(|actor| actor.alive && actor.object == "oPDummy")
                .cloned();
            let transition = game
                .world
                .entities
                .iter()
                .any(|actor| actor.alive && actor.object == "oTransition");
            if transition && dummy.is_none() {
                e.alive = false;
            } else if let Some(dummy) = dummy {
                let exit = matches!(
                    dummy.sprite.as_str(),
                    "sPExit" | "sDamselExit" | "sTunnelExit"
                );
                e.pos = Vec2::new(
                    dummy.pos.x + if exit { 0.0 } else { -4.0 },
                    dummy.pos.y + if exit { 4.0 } else { -2.0 },
                );
                e.set_sprite(if exit {
                    "sCapeBack"
                } else if matches!(
                    dummy.sprite.as_str(),
                    "sRunLeft" | "sDamselRunL" | "sTunnelRunL"
                ) {
                    "sCapeRight"
                } else {
                    "sCapeDR"
                });
                e.data
                    .insert("depth".into(), if exit { 0.0 } else { 100.0 });
            } else {
                let player_sprite = game.player.sprite.as_str();
                let exit = matches!(player_sprite, "sPExit" | "sDamselExit" | "sTunnelExit");
                let back =
                    (crate::player::source_climbing(game) || exit) && game.player.attack_timer == 0;
                let right = game.player.facing > 0;
                let open = game.player.data.get("cape_open").copied().unwrap_or(0.0) > 0.0;
                e.data.insert("open".into(), f64::from(open));
                if back {
                    e.pos = Vec2::new(game.player.pos.x, game.player.pos.y + 4.0);
                    e.set_sprite("sCapeBack");
                    e.data.insert("depth".into(), 0.0);
                } else if right {
                    e.pos = Vec2::new(game.player.pos.x - 4.0, game.player.pos.y - 2.0);
                    e.set_sprite(if open {
                        "sCapeUR"
                    } else if game.player.vel.x.abs() > 0.0 {
                        "sCapeRight"
                    } else {
                        "sCapeDR"
                    });
                    e.data.insert("depth".into(), 100.0);
                } else {
                    e.pos = Vec2::new(game.player.pos.x + 4.0, game.player.pos.y - 2.0);
                    e.set_sprite(if open {
                        "sCapeUL"
                    } else if game.player.vel.x.abs() > 0.0 {
                        "sCapeLeft"
                    } else {
                        "sCapeDL"
                    });
                    e.data.insert("depth".into(), 100.0);
                }
                if game.player.data.get("visible").copied().unwrap_or(1.0) == 0.0 {
                    e.alive = false;
                }
            }
        }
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
        "oTree" => {
            let terrain = e.object == "oTerrainMetadata";
            vegetation::tree(game, &mut e, terrain);
        }
        "oLeaves" | "oTreeBranch" => {
            if object == "oLeaves" && e.value("leaves_initialized") == 0.0 {
                let cemetery = game.flags.contains("cemetery") || game.flags.contains("cemetary");
                initialize_leaves(&mut game.world, id, cemetery);
                e = game.world.entities[index].clone();
            }
            vegetation::canopy(game, &mut e);
        }
        "oPsychicCreateP" | "oPsychicCreate2" => psychic::psychic_create(game, &mut e),
        "oIceBottom" => ice_bottom(game, &mut e),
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
        "oLava" => {
            let terrain = e.object == "oTerrainMetadata";
            fluid::lava(game, &mut e, terrain);
        }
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
        _ if catalog::is_a(&object, "oRubblePiece") => particles::rubble(game, &mut e),
        _ => {}
    }
    game.world.entities[index] = e;
}

pub(crate) fn builtin_motion(_game: &mut Game, _id: u64) {}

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
                    .entities
                    .iter()
                    .filter(|e| e.alive && e.engine_active && e.object == trail)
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
    if let Some(index) = game.world.entities.iter().position(|other| other.id == id) {
        game.world.entities[index] = e;
    }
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
    if let Some(index) = game.world.entities.iter().position(|other| other.id == id) {
        game.world.entities[index] = e;
    }
}

fn entrance_check_arrow_type(game: &Game, other: crate::dispatcher::Instance) -> bool {
    let object = other.object(game);
    let explicit = match other {
        crate::dispatcher::Instance::Entity(id) => game
            .world
            .entity(id)
            .and_then(|entity| entity.text.get("type")),
        crate::dispatcher::Instance::Terrain(index) => {
            let pos = Vec2::new(
                (index % game.world.width) as f64 * 16.0 + 8.0,
                (index / game.world.width) as f64 * 16.0 + 8.0,
            );
            let serial = game.world.tiles[index].creation_serial.to_string();
            let at_receiver = |entity: &&Entity| {
                entity.alive && entity.object == "oTerrainMetadata" && entity.pos == pos
            };
            // V3 producers bind this descriptor before the terrain Create.
            // A matching receiver wins over any overlapping legacy descriptor;
            // stale/invalid marked descriptors never become a legacy fallback.
            // Unmarked imports retain the existing coordinate-only limitation.
            game.world
                .entities
                .iter()
                .filter(at_receiver)
                .find(|entity| entity.text.get("source_terrain_serial") == Some(&serial))
                .or_else(|| {
                    game.world
                        .entities
                        .iter()
                        .filter(at_receiver)
                        .find(|entity| !entity.text.contains_key("source_terrain_serial"))
                })
                .and_then(|entity| entity.text.get("type"))
        }
        crate::dispatcher::Instance::Player => None,
    };
    explicit.map_or_else(
        || {
            [
                "oArrowTrapLeft",
                "oArrowTrapRight",
                "oArrowRepeaterL",
                "oArrowRepeaterR",
                "oTemp",
            ]
            .iter()
            .any(|family| catalog::is_a(object, family))
        },
        |kind| kind == "Arrow Trap",
    )
}

pub(crate) fn collision(game: &mut Game, id: u64, other: crate::dispatcher::Instance) {
    let Some(mut e) = game.world.entity(id).cloned() else {
        return;
    };
    let object = other.object(game).to_owned();
    match e.object.as_str() {
        "oWeb" => collide_web(game, &mut e, other, &object),
        "oEntranceCheck" if catalog::is_a(&object, "oSolid") => {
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
        "oPsychicCreateP" if catalog::is_a(&object, "oSolid") => e.alive = false,
        "oFlame" if catalog::is_a(&object, "oWater") => {
            spawn_effect(game, "oSmokePuff", e.pos);
            particles::destroy_detritus(game, &mut e);
        }
        "oMsgSign" if catalog::is_a(&object, "oCharacter") => messages::sign(game, &e),
        "oParachute" if catalog::is_a(&object, "oItem") => {
            if let crate::dispatcher::Instance::Entity(other_id) = other {
                if game
                    .world
                    .entity(other_id)
                    .is_some_and(|other| other.vel.x > 0.0 || other.vel.y > 0.0)
                {
                    spawn_runtime_object(game, "oParaUsed", e.pos);
                    e.alive = false;
                    game.player.data.insert("parachute_open".into(), 0.0);
                }
            }
        }
        _ => {}
    }
    if let Some(index) = game.world.entities.iter().position(|other| other.id == id) {
        game.world.entities[index] = e;
    }
}

fn collide_web(
    game: &mut Game,
    web: &mut Entity,
    other: crate::dispatcher::Instance,
    object: &str,
) {
    if ["oWater", "oLaser", "oSlash"]
        .into_iter()
        .any(|family| catalog::is_a(object, family))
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

    if catalog::is_a(object, "oEnemy") {
        let source_type = target.text.get("type").map(String::as_str).unwrap_or("");
        let should_freeze = !matches!(source_type, "Spider" | "Giant Spider");
        let is_magma_man = source_type == "Magma Man";
        let is_living_shopkeeper = source_type == "Shopkeeper" && target.health > 0;
        if should_freeze {
            stop_source_motion(target);
        }
        if is_magma_man {
            web.alive = false;
        }
        if is_living_shopkeeper {
            target.state = 2;
        }
    } else if catalog::is_a(object, "oItem") {
        let source_type = target.text.get("type").map(String::as_str).unwrap_or("");
        if !target.held && source_type != "Rope" {
            stop_source_motion(target);
        }
    } else if catalog::is_a(object, "oRubblePiece") {
        stop_source_motion(target);
        target.set_image_speed(0.0);
    } else if catalog::is_a(object, "oTreasure") {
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
                source_object(game, e.id).as_deref(),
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
    world_point_family(&game.world, point, family)
}

fn world_point_family(world: &crate::World, point: Vec2, family: &str) -> bool {
    world.point_family_active(point, family)
}

fn ice_bottom(game: &mut Game, e: &mut Entity) {
    if !point_family(game, Vec2::new(e.pos.x + 8.0, e.pos.y - 1.0), "oSolid") {
        e.alive = false;
        return;
    }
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
    let e = stored.clone();
    // Generated ice stores the frozen occupant on terrain metadata, whose
    // destruction adapter already owns its release. Explicit instances (e.g.
    // imported rooms) need the source Destroy event here instead.
    let adapted = game.world.entities.iter().any(|other| {
        other.object == "oTerrainMetadata"
            && other.value("frozen_caveman") != 0.0
            && (other.value("frozen_caveman_released") != 0.0
                || other.value("frozen_caveman_release_pending") != 0.0)
            && (other.pos.x / 16.0).floor() == (e.pos.x / 16.0).floor()
            && (other.pos.y / 16.0).floor() == (e.pos.y / 16.0).floor()
    });
    if adapted
        || game.flags.contains("cleanSolids")
        || game.data.get("cleanSolids").copied().unwrap_or(0.0) != 0.0
    {
        return;
    }
    let id = game.spawn("oCaveman", e.pos);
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
    let existing: Vec<_> = game
        .world
        .entities
        .iter()
        .filter(|e| e.alive && e.object == "oParachute")
        .map(|e| e.id)
        .collect();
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
