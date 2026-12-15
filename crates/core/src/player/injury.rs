//! Player environment effects, fall damage and the separate stunned/dead controller.

use crate::dispatcher::descendant_instances;
use crate::model::{
    CollisionPrecision, Game, GameEvent, Player, PlayerState, Rect, TILE_SIZE, Vec2, World,
};

use super::animation::character_sprite;
use super::motion::PlayerMotion;
use super::probes::{
    Side, below, collision_rect, edge, edge_rect, ledge_point, object_at, precise_line, solid_point,
};
use super::{has, platform_state};

pub(super) fn prepare_step(game: &mut Game) {
    // scrStealItem destroys the Cape when a Jetpack replaces it. This port
    // stores Cape openness on the player, so discard that derived state once
    // its owning equipment is gone, before it can reset fall time or add drag.
    // Pickups run after this controller: their pickup tick retains source drag.
    if !has(&game.player, &["Cape", "cape"]) {
        game.player.set_value("cape_open", 0.0);
    } else if game.player.value("cape_open") > 0.0 {
        record_fall_time(&mut game.player, 0.0);
    }
    environmental_prelude(game);
    // Source burning ticks before the separate lava branch resets it to 100.
    // Keeping lava outside this prelude would shorten its lifetime on entry.
    crate::traps::player_lava(game);
    // Source refuels before the active/controller guard, and only an owned
    // Jetpack. A pickup later in this Step cannot retroactively refill it.
    let grounded = platform_state::prelude_grounded(&game.player, platform_state::canonical(game));
    let p = &mut game.player;
    if grounded && has(p, &["Jetpack", "jetpack"]) {
        p.set_value("jetpack_fuel", 50.0);
    }
    pit_prelude(game);
}

pub(crate) fn record_fall_time(player: &mut Player, ticks: f64) {
    player.set_value("fall_timer", ticks);
    player.set_value("fall_ticks", ticks);
}

fn stop_dead_motion(player: &mut Player) {
    player.vel = Vec2::default();
    player.set_value("gravity", 0.0);
    player.set_value("my_gravity", 0.0);
    player.set_value("bounced", 1.0);
}

pub(super) fn swimming_without_lava(w: &World, p: &Player) -> bool {
    p.value("swimming") > 0.0 && !ledge_point(w, p.pos, "oLava")
}

/// oPlayer1 runs these effects before entering its dead/stunned controller.
/// The swimming flag starts only in oWaterSwim; ordinary movement clears it
/// after leaving water and webs. Bubble emission belongs to the active branch.
pub(super) fn environmental_prelude(game: &mut Game) {
    let red = game.player.value("red_color");
    if red > 0.0 {
        if game.player.value("red_toggle") != 0.0 {
            game.player.set_value("red_color", red - 5.0);
        } else if red < 20.0 {
            game.player.set_value("red_color", red + 5.0);
        } else {
            game.player.set_value("red_toggle", 1.0);
        }
    } else {
        game.player.set_value("red_color", 0.0);
    }
    // oPlayer1 Step78-86 resets hidden corpses before environmental and
    // dead/stunned motion. The later bounced branch still adds one pixel.
    if game.player_is_dead() && !game.player.is_visible() {
        stop_dead_motion(&mut game.player);
    }
    let pos = game.player.pos;
    if ledge_point(&game.world, pos, "oWaterSwim") && game.player.value("swimming") == 0.0 {
        game.player.set_value("swimming", 1.0);
        crate::world_events::spawn_runtime_object(game, "oSplash", Vec2::new(pos.x, pos.y - 8.0));
        game.sound("sndSplash", pos);
    }
    let burning = game.player.value("burning");
    if burning > 0.0 {
        if game.rng.range(5) == 0 {
            let x = pos.x - 8.0 + 4.0 + f64::from(game.rng.range(9));
            let y = pos.y - 8.0 + 4.0 + f64::from(game.rng.range(9));
            crate::world_events::spawn_runtime_object(game, "oBurn", Vec2::new(x, y));
        }
        game.player.set_value("burning", burning - 1.0);
    }
}

fn swimming_effects(game: &mut Game) {
    let bubble_max = game.player.value_or("bubble_timer_max", 20.0);
    if swimming_without_lava(&game.world, &game.player) {
        record_fall_time(&mut game.player, 0.0);
        let bubble = game.player.value("bubble_timer");
        if bubble > 0.0 {
            game.player.set_value("bubble_timer", bubble - 1.0);
            return;
        }
        let pos = game.player.pos;
        crate::world_events::spawn_effect(game, "oBubble", Vec2::new(pos.x, pos.y - 4.0));
    }
    game.player.set_value("bubble_timer", bubble_max);
}

/// The active Player Step prelude runs even when characterStepEvent is skipped
/// by a stun, death, ledge transition, or exit animation. Its fall injury and
/// synchronous Create events precede the swimming/bubble branch.
pub(super) fn active_prelude(game: &mut Game) {
    let canonical = platform_state::canonical(game);
    let parachute_exists = game.world.has_active("oParachute");
    let p = &mut game.player;
    if matches!(
        p.sprite.as_str(),
        "sStunL" | "sDamselStunL" | "sTunnelStunL"
    ) {
        if p.stun > 0 {
            p.set_image_speed(0.4);
            p.stun -= 1;
        }
        // Only this sprite clears the independent stunned flag. A throw can
        // reach it with a zero timer at Animation End.
        if p.stun == 0 {
            p.data.remove("source_stunned");
            platform_state::recovered(p, canonical);
        }
    }
    let mut fall = p.value("fall_timer");
    // This is a derived controller cache, not the source existence predicate.
    p.set_value("parachute_open", f64::from(parachute_exists));
    if parachute_exists {
        fall = 0.0;
    }
    let mut deploy_parachute = false;
    let mut remove_parachute = false;
    let mut injury = 0;
    if p.vel.y > 0.0 && !platform_state::prelude_climbing(p, canonical) {
        fall += 1.0;
        if fall > 16.0 {
            p.set_value("wall_hurt", 0.0);
            p.set_value("wallHurt", 0.0);
        }
        if has(p, &["Parachute", "parachute"])
            && !p.is_stunned()
            && fall > 14.0
            && !solid_point(&game.world, Vec2::new(p.pos.x, p.pos.y + 32.0))
        {
            deploy_parachute = true;
        }
    } else if platform_state::prelude_grounded(p, canonical)
        && fall > 16.0
        && !collision_rect(
            &game.world,
            Rect::new(p.pos.x - 8.0, p.pos.y - 8.0, 17.0, 17.0),
            "oSpringTrap",
        )
    {
        injury = if fall > 48.0 {
            10
        } else if fall > 32.0 {
            2
        } else {
            1
        };
        fall = 0.0;
    } else {
        fall = 0.0;
        remove_parachute = true;
    }
    record_fall_time(p, fall);
    if deploy_parachute {
        // Step276: synchronous Create precedes both the timer reset and the
        // inventory clear; own-Step hurt later in this same Step sees it.
        game.spawn("oParachute", game.player.pos.offset(-8.0, -16.0));
        record_fall_time(&mut game.player, 0.0);
        game.player.equipment.remove("Parachute");
        game.player.equipment.remove("parachute");
        game.player.set_value("parachute_open", 1.0);
    } else if remove_parachute {
        // Step309: retire the canopy at the pre-movement Player origin.
        remove_player_parachutes(game);
    }
    if injury > 0 {
        // The source subtracts life directly: fall injury bypasses the hit
        // invulnerability check and does not invent its hurt sound or flash.
        game.player.lose_health(injury);
        game.events.push(GameEvent::Damage { amount: injury });
        if game.player.health < 1.0 {
            script_player_blood(game, 3);
            if crate::statistics::is_real_level(game) {
                game.lifetime_stats
                    .misc_death(crate::statistics::MiscDeath::LongFall);
            }
        }
        game.player.set_value("bounced", 1.0);
        game.player.stun += 60;
        game.player.vel.y = -3.0;
        for (offset, velocity) in [(-4.0, -0.4), (4.0, 0.4)] {
            let id = crate::world_events::spawn_effect(
                game,
                "oPoof",
                game.player.pos.offset(offset, 6.0),
            );
            game.world.entity_mut(id).unwrap().vel.x = velocity;
        }
        game.sound("sndThud", game.player.pos);
    }
    swimming_effects(game);
}

fn pit_prelude(game: &mut Game) {
    if game.player.pos.y <= game.world.height as f64 * 16.0 + 16.0 || game.player_is_dead() {
        return;
    }
    if crate::statistics::is_real_level(game) {
        game.lifetime_stats
            .misc_death(crate::statistics::MiscDeath::Pit);
    }
    game.player.lose_health(99);
    stop_dead_motion(&mut game.player);
    if game.player.held.is_some() {
        game.player.pickup_item_type.clear();
        if let Some(held) = game.release_held_entity() {
            held.set_value("visible", 1.0);
        }
    }
    game.sound("sndThud", game.player.pos);
    game.sound("sndDie", game.player.pos);
}
/// oPlayer1 owns the Blood collision event; dead Kapala corpses can collect and
/// heal without clearing the independent dead flag.
pub fn collision(game: &mut Game, other: crate::dispatcher::Instance) {
    let crate::dispatcher::Instance::Entity(id) = other else {
        return;
    };
    if !has(&game.player, &["Kapala", "kapala"]) {
        return;
    }
    let Some(blood) = game.world.entity(id) else {
        return;
    };
    if !crate::catalog::is_a(&blood.object, "oBlood") || blood.value("collectible") == 0.0 {
        return;
    }
    let pos = blood.pos;
    let count = game.data.entry("bloodLevel".into()).or_default();
    *count += 1.0;
    let heal = *count > 8.0;
    crate::world_events::spawn_effect(game, "oBloodSpark", pos);
    if let Some(blood) = game.world.entity_mut(id) {
        blood.alive = false;
    }
    if heal {
        game.set_value("bloodLevel", 0.0);
        game.player.health += 1.0;
        crate::world_events::spawn_effect(
            game,
            "oHeart",
            Vec2::new(game.player.pos.x, game.player.pos.y - 8.0),
        );
        game.sound("sndKiss", game.player.pos);
    }
    let red = game.player.value("red_color");
    if red < 55.0 {
        game.player.set_value("red_color", red + 5.0);
    }
    game.player.set_value("red_toggle", 0.0);
}

pub(super) fn stunned_tick(game: &mut Game, active: bool, time: u64) {
    let solids = descendant_instances(game, "oSolid");
    let canonical = platform_state::canonical(game);
    if active {
        // Fall damage needs the preceding platform state until the active prelude finishes.
        platform_state::settle_after_injury(&mut game.player, canonical);
    }
    crate::items::release_held_before_stunned_motion(game);
    let retain_ducking = canonical && platform_state::source_ducking(game);
    let p = &mut game.player;
    let w = &mut game.world;
    let dead = p.state == PlayerState::Dead;
    let bounced = p.value("bounced") > 0.0;
    p.vel.y += if bounced { 1.0 } else { 0.6 };
    if p.vel.y < 0.0 && edge(w, p, Side::Top, 1.0) {
        p.vel.y *= -0.8;
    }
    if edge(w, p, Side::Left, 1.0) || edge(w, p, Side::Right, 1.0) {
        p.vel.x *= -0.5;
    }
    // Source Step376 uses the pure platform-bottom line here. The separate
    // downward moveTo query still rejects platforms overlapping the body.
    let bottom = edge_rect(p.bounds(), Side::Bottom, 1.0, false);
    if precise_line(w, bottom, "oSolid") || precise_line(w, bottom, "oPlatform") {
        p.vel.y = if p.vel.y > 1.0 { -p.vel.y * 0.5 } else { 0.0 };
        // Source Step384 tests the incoming speed before floor friction.
        if p.vel.x.abs() < 0.1 {
            p.vel.x = 0.0;
        } else {
            p.vel.x *= if object_at(w, Vec2::new(p.pos.x, p.pos.y + 16.0), &["oIce"]) {
                0.8
            } else {
                0.3
            };
        }
        p.set_value("bounced", 1.0);
    }
    // xVelLimit is a persistent source variable, also read after recovery.
    p.set_value("velocity_limit_x", 10.0);
    p.vel.x = p.vel.x.clamp(-10.0, 10.0);
    p.vel.y = p.vel.y.clamp(-10.0, 10.0);
    let down = p.value("source_k_down") != 0.0;
    let velocity = p.vel;
    PlayerMotion {
        tick: time,
        down,
        solids: &solids,
    }
    .move_by(game, velocity);
    let p = &mut game.player;
    p.grounded = below(&game.world, p);
    // Timer-only Arrow/Bullet/Rock/explosion hits do not enter the producer
    // collapse helper. Capture every physical-tail collapse as well.
    platform_state::capture(p, canonical);
    p.state = if dead {
        PlayerState::Dead
    } else if p.is_stunned() {
        // oPlayer1 Step338 preserves DUCKING while the independent stunned
        // flag owns motion. Its eventual Down release must still clear xAcc.
        if retain_ducking {
            PlayerState::Ducking
        } else {
            PlayerState::Stunned
        }
    } else {
        PlayerState::Falling
    };
}

pub(crate) fn script_player_blood(game: &mut Game, count: u32) {
    if game.player.value("bloodless") != 0.0 {
        return;
    }
    crate::world_events::detritus_burst(game, count, |game| game.spawn("oBlood", game.player.pos));
}

fn player_origin_on_spikes(world: &World, pos: Vec2) -> bool {
    if !pos.x.is_finite() || !pos.y.is_finite() {
        return false;
    }
    if world.width > 0 && world.height > 0 {
        let envelope =
            crate::catalog::group_bounds("oSpikes").unwrap_or(Rect::new(0.0, 0.0, 16.0, 16.0));
        let x0 = (((pos.x - envelope.x - envelope.w) / TILE_SIZE).floor() as i32).max(0);
        let y0 = (((pos.y - envelope.y - envelope.h) / TILE_SIZE).floor() as i32).max(0);
        let x1 = (((pos.x - envelope.x) / TILE_SIZE).floor() as i32).min(world.width as i32 - 1);
        let y1 = (((pos.y - envelope.y) / TILE_SIZE).floor() as i32).min(world.height as i32 - 1);
        for y in y0..=y1 {
            for x in x0..=x1 {
                if world.tile(x, y).is_some_and(|tile| {
                    tile.engine_active && crate::catalog::is_a(&tile.object, "oSpikes")
                }) && world
                    .tile_collision_mask(x, y)
                    .contains(pos, CollisionPrecision::BoundingBox)
                {
                    return true;
                }
            }
        }
    }
    world.entities.iter().any(|entity| {
        entity.alive
            && entity.engine_active
            && crate::catalog::is_a(&entity.object, "oSpikes")
            && entity.mask_contains(pos, CollisionPrecision::BoundingBox)
    })
}

fn wall_hits_remaining(player: &Player) -> f64 {
    player.value_or("wall_hurt", player.value("wallHurt"))
}

fn wall_injury(game: &mut Game) {
    game.player.lose_health(1);
    let remaining = wall_hits_remaining(&game.player) - 1.0;
    game.player.set_value("wall_hurt", remaining);
    game.player.set_value("wallHurt", remaining);
    game.events.push(GameEvent::Damage { amount: 1 });
}

/// Both source canopy cleanup sites create one used canopy before retiring all
/// active parachutes. The caller supplies the exact phase and Player origin.
fn remove_player_parachutes(game: &mut Game) {
    if game.world.has_active("oParachute") {
        game.spawn("oParaUsed", game.player.pos.offset(-8.0, -24.0));
        for entity in &mut game.world.entities {
            if entity.alive && entity.engine_active && entity.object == "oParachute" {
                entity.alive = false;
            }
        }
    }
    game.player.set_value("parachute_open", 0.0);
}

/// oPlayer1 Step1808-1913, after own-Step hurt and held release, before DIED.
/// Automatic Collision has not run, so its newly assigned stun belongs to the
/// following Player Step. The prior dead flag is independent of current HP.
pub(crate) fn late_hurt_step(game: &mut Game) {
    let dead = game.player_is_dead();
    if !dead && !game.player.is_stunned() {
        return;
    }
    remove_player_parachutes(game);
    crate::items::cancel_player_attack_after_hurt(game);
    let p = &mut game.player;
    let sprite = character_sprite(
        p,
        if p.vel.x == 0.0 {
            if dead { "sDieL" } else { "sStunL" }
        } else if p.value("bounced") > 0.0 {
            if p.vel.y < 0.0 {
                "sDieLBounce"
            } else {
                "sDieLFall"
            }
        } else if p.vel.x < 0.0 {
            "sDieLL"
        } else {
            "sDieLR"
        },
    );
    p.set_sprite(sprite);
    // Canonical normal Step enters with other==self; these source other.x/y
    // expressions therefore use the current Player origin, after all withs.
    if dead
        && p.vel.y != 0.0
        && player_origin_on_spikes(&game.world, p.pos)
        && game.rng.range(8) == 0
    {
        script_player_blood(game, 1);
    }
    if (edge(&game.world, &game.player, Side::Right, 1.0)
        || edge(&game.world, &game.player, Side::Left, 1.0)
        || edge(&game.world, &game.player, Side::Bottom, 1.0))
        && wall_hits_remaining(&game.player) > 0.0
    {
        // Direct births deliberately bypass scrCreateBlood's bloodless/16 gate.
        for _ in 0..3 {
            game.spawn("oBlood", game.player.pos);
        }
        wall_injury(game);
        game.sound("sndHurt", game.player.pos);
    }
    // This independent test follows sprite selection and can injure again.
    if edge(&game.world, &game.player, Side::Bottom, 1.0) && game.player.value("bounced") == 0.0 {
        game.player.set_value("bounced", 1.0);
        script_player_blood(game, 3);
        if wall_hits_remaining(&game.player) > 0.0 {
            wall_injury(game);
        }
    }
}
