//! Transient effects, detritus and rubble callback bodies.
use crate::{Entity, Game, Vec2, catalog};

use super::{
    point_family,
    source_create::{initialize_source_motion_fields, source_uses_make_active},
    spawn_runtime_object,
    world_point_family,
};

/// Create callbacks requiring the game's RNG or event queue.
pub(crate) fn spawn_effect(game: &mut Game, object: &str, pos: Vec2) -> u64 {
    let id = spawn_runtime_object(game, object, pos);
    let mut e = game.world.entity(id).unwrap().clone();
    initialize_effect(game, &mut e);
    let index = game.world.entities.iter().position(|e| e.id == id).unwrap();
    game.world.entities[index] = e;
    id
}

pub(super) fn initialize_effect(game: &mut Game, e: &mut Entity) {
    if e.value("world_effect_initialized") != 0.0 {
        return;
    }
    match e.object.as_str() {
        "oBloodSpark" => e.vel.y = -f64::from(1 + game.rng.range(3)) * 0.2,
        "oBubble" => e.vel.y = -f64::from(1 + game.rng.range(3)) * 0.1,
        "oLaserExplode" => game.sound("sndSmallExplode", e.pos),
        "oIceBottom" => {
            e.alarms[0] = (20 + game.rng.range(381)) as i32;
        }
        _ => {}
    }
    e.data.insert("world_effect_initialized".into(), 1.0);
}

pub(super) fn effect(game: &mut Game, e: &mut Entity) {
    initialize_effect(game, e);
    match e.object.as_str() {
        "oPoof" => {
            e.pos.x += e.vel.x;
            e.pos.y += e.vel.y;
        }
        "oSmokePuff" => e.pos.y -= e.vel.y,
        "oBloodSpark" | "oBubble" | "oBurn" | "oFlareSpark" => e.pos.y += e.vel.y,
        _ => {}
    }
    if (e.object == "oBubble" && !bubble_water_point(&game.world, e.pos))
        || (matches!(e.object.as_str(), "oBurn" | "oFlareSpark")
            && point_family(game, e.pos, "oSolid"))
    {
        e.alive = false;
    }
}

/// Bubble Step uses collision_point(..., oWater, 0, 0): active cached
/// bounding boxes, including fractional origins rounded by the engine.
pub(super) fn bubble_water_point(world: &crate::World, point: Vec2) -> bool {
    world_point_family(world, point, "oWater")
}

pub(super) fn collect_effect(e: &mut Entity) {
    let items = e.object == "oItemsGet";
    if items {
        e.pos.y = (e.pos.y - 0.1).ceil();
        e.pos.x = e.pos.x.ceil();
    } else {
        e.pos.y -= 1.0;
        if e.object == "oSmallCollect" {
            e.pos.x = e.pos.x.ceil();
            e.pos.y = e.pos.y.ceil();
        }
    }
}

pub(super) fn flame(game: &mut Game, e: &mut Entity) {
    detritus(game, e);
    // Inherited self-destruction does not abort the following child action.
    if e.vel.y > 6.0 {
        destroy_detritus(game, e);
    }
    // `isCollisionBottom(1)` calls collision_line(round(lb), round(bb),
    // round(rb - 1), round(bb), oSolid, 1, 1). Query the active oSolid family
    // directly; engine `solid` flags do not control an explicit family query.
    let y = (e.pos.y + 4.0).round();
    if game.world.solid_line_except(
        Vec2::new((e.pos.x - 4.0).round(), y),
        Vec2::new((e.pos.x + 3.0).round(), y),
        e.id,
    ) && e.value("life") > 20.0
    {
        e.data.insert("life".into(), 20.0);
    }
}

/// Each reached instance_destroy executes Destroy synchronously, even if an
/// earlier call in this same Code action already marked the receiver. Source
/// oFlame Destroy creates Smoke at the call position, before later movement.
pub(super) fn destroy_detritus(game: &mut Game, e: &mut Entity) {
    if e.object == "oFlame" {
        spawn_effect(game, "oSmokePuff", e.pos);
    }
    e.alive = false;
    if let Some(stored) = game
        .world
        .entities
        .iter_mut()
        .find(|stored| stored.id == e.id)
    {
        stored.alive = false;
    }
}

fn outside(game: &Game, p: Vec2, margin: f64) -> bool {
    let view = game.simulation_view_rect();
    p.x < view.x - margin
        || p.x > view.x + view.w + margin
        || p.y < view.y - margin
        || p.y > view.y + view.h + margin
}

/// The source's two dark-debris Outside Room events contain action_kill_object.
/// Boundary eligibility belongs to the engine phase, after Normal Step/motion.
pub(crate) fn outside_room(game: &mut Game, id: u64) {
    if let Some(e) = game.world.entity_mut(id) {
        if matches!(e.object.as_str(), "oRubbleDark" | "oRubbleDarkSmall") {
            e.alive = false;
        }
    }
}

pub(super) fn rubble(game: &Game, e: &mut Entity) {
    if e.value("world_effect_initialized") == 0.0 {
        if e.object == "oLeaf" {
            e.vel.y = 0.4;
        }
        e.data.insert("world_effect_initialized".into(), 1.0);
    }
    e.pos.x += e.vel.x;
    e.pos.y += e.vel.y;
    e.vel.y += e.data.get("gravity").copied().unwrap_or(0.6);
    if point_family(game, e.pos, "oWaterSwim") {
        if e.object == "oDrip" {
            e.alive = false;
        } else if e.object == "oLeaf" {
            e.vel.y = 0.0;
            e.set_sprite("sLeafStill");
        } else {
            e.vel.y = 0.2;
        }
    } else if point_family(game, e.pos, "oLava") {
        e.alive = false;
    }
    if point_family(game, e.pos, "oSolid") || outside(game, e.pos, 32.0) {
        e.alive = false;
    }
}

// moveTo uses reciprocal/modulo displacement, rather than accumulating fractions.
pub(super) fn displacement(v: f64, tick: u64) -> i32 {
    let fraction = v.abs().fract();
    let extra =
        fraction != 0.0 && tick.is_multiple_of((1.0 / fraction).round_ties_even().max(1.0) as u64);
    (v.abs().floor() as i32 + i32::from(extra)) * if v < 0.0 { -1 } else { 1 }
}

/// Execute inherited/child Create before the producer's following RNG draws
/// and velocity overrides. Capped-instance continuation remains unchanged.
pub(crate) fn spawn_detritus(game: &mut Game, object: &str, pos: Vec2) -> u64 {
    let id = game.world.spawn(object, pos);
    let mut e = game.world.entity(id).unwrap().clone();
    initialize_detritus(game, &mut e);
    if game.generation_revision == crate::GenerationRevision::SourceClassicV2
        && source_uses_make_active(object)
    {
        initialize_source_motion_fields(&mut e);
    }
    let index = game.world.entities.iter().position(|e| e.id == id).unwrap();
    game.world.entities[index] = e;
    id
}

/// scrCreateFlame checks the shared detritus cap before each synchronous Create.
/// The graphics setting belongs to each caller, rather than this script.
pub(crate) fn create_flames(game: &mut Game, pos: Vec2, count: usize) {
    for _ in 0..count {
        if detritus_instance_count(game) < 16 {
            game.spawn("oFlame", pos);
        }
    }
}

fn live_detritus_instances(game: &Game) -> impl Iterator<Item = &Entity> {
    game.world.entities.iter().filter(|entity| {
        entity.alive && entity.engine_active && catalog::is_a(&entity.object, "oDetritus")
    })
}

/// GameMaker's `instance_number(oDetritus)` excludes instances deactivated by
/// the level controller, which the dispatcher keeps in hidden storage.
pub(crate) fn detritus_instance_count(game: &Game) -> usize {
    live_detritus_instances(game).count()
}

pub(super) fn initialize_blood(entity: &mut Entity) {
    entity.data.insert("invincible".into(), 1.0);
    entity.data.insert("bounce".into(), 0.0);
    entity.data.insert("collectible".into(), 0.0);
    entity.alarms[..3].copy_from_slice(&[1, 1, 5]);
}

pub(super) fn set_flame_alarms(entity: &mut Entity) {
    entity.alarms[..2].copy_from_slice(&[2, 50]);
}

pub(crate) fn initialize_detritus(game: &mut Game, e: &mut Entity) {
    if e.value("world_effect_initialized") != 0.0 {
        return;
    }
    e.data.insert("world_effect_initialized".into(), 1.0);
    // oDrawnSprite Create, then oDetritus Create, before the child's
    // image_speed/random/alarms action.
    e.text.insert("type".into(), String::new());
    e.data.insert("blinkToggle".into(), 0.0);
    for (key, value) in [
        ("collision_left", -4.0),
        ("collision_top", -4.0),
        ("collision_right", 4.0),
        ("collision_bottom", 4.0),
        ("life", 60.0),
        ("gravity", 0.6),
        ("bounce", 1.0),
        ("dying", 0.0),
        ("invincible", 0.0),
    ] {
        e.data.insert(key.into(), value);
    }
    // The current receiver has already been registered; include it even when
    // an actor adapter temporarily owns it outside world storage.
    let others = live_detritus_instances(game)
        .filter(|other| other.id != e.id)
        .count();
    if others + 1 > 32 {
        destroy_detritus(game, e);
    }
    // Only the four concrete children own this second Create action. The bare
    // parent retains its defaults without consuming any child random draws.
    if !matches!(e.object.as_str(), "oFlame" | "oBlood" | "oBone" | "oMagma") {
        return;
    }
    // Child Create continues after inherited Destroy, including all four draws.
    e.set_image_speed(0.3);
    e.vel = Vec2::new(
        game.rng.unit() * 4.0 - game.rng.unit() * 4.0,
        -1.0 - game.rng.unit() * 2.0,
    );
    e.data
        .insert("gravity".into(), f64::from(1 + game.rng.range(6)) * 0.1);
    match e.object.as_str() {
        "oBlood" => initialize_blood(e),
        "oFlame" | "oMagma" => {
            set_flame_alarms(e);
            if e.object == "oMagma" {
                e.health = 200;
                for (key, value) in [
                    ("collision_left", -8.0),
                    ("collision_top", -8.0),
                    ("collision_right", 8.0),
                    ("collision_bottom", 8.0),
                ] {
                    e.data.insert(key.into(), value);
                }
            }
        }
        _ => {}
    }
}

pub(crate) fn detritus(game: &mut Game, e: &mut Entity) {
    initialize_detritus(game, e);
    if outside(game, e.pos, 4.0) {
        destroy_detritus(game, e);
    }
    let life = e.value("life");
    if life > 0.0 {
        e.data.insert("life".into(), life - 1.0);
    } else {
        destroy_detritus(game, e);
    }
    let dx = displacement(e.vel.x, game.engine_time());
    let dy = displacement(e.vel.y, game.engine_time());
    for _ in 0..dx.unsigned_abs() {
        let bounds = e.bounds();
        // getIdCollisionLeft/Right use tb+5, unlike the full-height bounce
        // queries below. Round the complete expressions, not their operands.
        let x = if dx > 0 {
            bounds.x + bounds.w
        } else {
            bounds.x - 1.0
        }
        .round_ties_even();
        if game.world.solid_line_except(
            Vec2::new(x, (bounds.y + 5.0).round_ties_even()),
            Vec2::new(x, ((bounds.y + bounds.h) - 1.0).round_ties_even()),
            e.id,
        ) {
            break;
        }
        e.pos.x += f64::from(dx.signum());
    }
    for _ in 0..dy.unsigned_abs() {
        let bounds = e.bounds();
        let y = if dy > 0 {
            bounds.y + bounds.h
        } else {
            bounds.y - 1.0
        }
        .round_ties_even();
        if game.world.solid_line_except(
            Vec2::new(bounds.x.round_ties_even(), y),
            Vec2::new(((bounds.x + bounds.w) - 1.0).round_ties_even(), y),
            e.id,
        ) {
            break;
        }
        e.pos.y += f64::from(dy.signum());
    }
    if point_family(game, Vec2::new(e.pos.x, e.pos.y - 4.0), "oLava") {
        destroy_detritus(game, e);
    }
    let bounds = e.bounds();
    let left = bounds.x.round_ties_even();
    let right = ((bounds.x + bounds.w) - 1.0).round_ties_even();
    let top = bounds.y.round_ties_even();
    let bottom_row = ((bounds.y + bounds.h) - 1.0).round_ties_even();
    let bottom = game.world.solid_line_except(
        Vec2::new(left, (bounds.y + bounds.h).round_ties_even()),
        Vec2::new(right, (bounds.y + bounds.h).round_ties_even()),
        e.id,
    );
    if e.value("bounce") != 0.0 {
        if e.vel.y < 6.0 {
            e.vel.y += e.value("gravity");
        }
        let ceiling = (bounds.y - 1.0).round_ties_even();
        if e.vel.y < 0.0
            && game.world.solid_line_except(
                Vec2::new(left, ceiling),
                Vec2::new(right, ceiling),
                e.id,
            )
        {
            e.vel.y *= -0.8;
        }
        let outside_left = (bounds.x - 1.0).round_ties_even();
        let outside_right = (bounds.x + bounds.w).round_ties_even();
        if game.world.solid_line_except(
            Vec2::new(outside_left, top),
            Vec2::new(outside_left, bottom_row),
            e.id,
        ) || game.world.solid_line_except(
            Vec2::new(outside_right, top),
            Vec2::new(outside_right, bottom_row),
            e.id,
        ) {
            e.vel.x *= -0.5;
        }
        if bottom {
            e.vel.y = if e.vel.y > 1.0 { e.vel.y * -0.5 } else { 0.0 };
        }
    }
    if e.object == "oBlood" {
        if e.vel.y > 6.0 {
            destroy_detritus(game, e);
        }
        if bottom && e.value("life") > 20.0 {
            e.data.insert("life".into(), 20.0);
        }
    } else if e.object == "oBone" && bottom {
        e.set_sprite("sSmokePuff");
        e.data.insert("dying".into(), 1.0);
    }
}

pub(super) fn fallen_decoration(game: &mut Game, e: &mut Entity) {
    let view = game.simulation_view_rect();
    if e.object == "oFakeBones"
        && !(e.pos.x > view.x - 16.0
            && e.pos.x < view.x + view.w
            && e.pos.y > view.y - 16.0
            && e.pos.y < view.y + view.h)
    {
        return;
    }
    if !point_family(game, Vec2::new(e.pos.x + 8.0, e.pos.y + 16.0), "oSolid") {
        e.pos.y += e.vel.y;
        e.vel.y += e.data.get("gravity").copied().unwrap_or(0.2);
    }
    if point_family(game, Vec2::new(e.pos.x + 8.0, e.pos.y + 15.0), "oSolid") {
        e.pos.y -= 1.0;
    }
    if e.object == "oFakeBones" {
        if (game.player.pos.y - (e.pos.y + 8.0)).abs() < 8.0
            && (game.player.pos.x - (e.pos.x + 8.0)).abs() < 64.0
        {
            e.set_sprite("sSkeletonCreateL");
        }
    }
}
