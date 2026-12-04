//! Player environment effects, fall damage and the separate stunned/dead controller.

use crate::model::{
    CollisionPrecision, Game, GameEvent, Player, PlayerState, Rect, RunState, TILE_SIZE, Vec2,
    World,
};

use super::animation::character_sprite;
use super::motion::move_player;
use super::probes::{
    Side, below, collision_rect, edge, edge_rect, ledge_point, object_at, precise_line, solid_point,
};
use super::{has, platform_state, set, value};

pub(super) fn prepare_step(game: &mut Game) {
    // scrStealItem destroys the Cape when a Jetpack replaces it. This port
    // stores Cape openness on the player, so discard that derived state once
    // its owning equipment is gone, before it can reset fall time or add drag.
    // Pickups run after this controller: their pickup tick retains source drag.
    if !has(&game.player, &["Cape", "cape"]) {
        set(&mut game.player, "cape_open", 0.0);
    } else if value(&game.player, "cape_open", 0.0) > 0.0 {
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
        set(p, "jetpack_fuel", 50.0);
    }
    pit_prelude(game);
}

pub(crate) fn record_fall_time(player: &mut Player, ticks: f64) {
    set(player, "fall_timer", ticks);
    set(player, "fall_ticks", ticks);
}

fn stop_dead_motion(player: &mut Player) {
    player.vel = Vec2::default();
    set(player, "gravity", 0.0);
    set(player, "my_gravity", 0.0);
    set(player, "bounced", 1.0);
}

pub(super) fn swimming_without_lava(w: &World, p: &Player) -> bool {
    value(p, "swimming", 0.0) > 0.0 && !ledge_point(w, p.pos, "oLava")
}

/// oPlayer1 runs these effects before entering its dead/stunned controller.
/// The swimming flag starts only in oWaterSwim; ordinary movement clears it
/// after leaving water and webs. Bubble emission belongs to the active branch.
pub(super) fn environmental_prelude(game: &mut Game) {
    let red = value(&game.player, "red_color", 0.0);
    if red > 0.0 {
        if value(&game.player, "red_toggle", 0.0) != 0.0 {
            set(&mut game.player, "red_color", red - 5.0);
        } else if red < 20.0 {
            set(&mut game.player, "red_color", red + 5.0);
        } else {
            set(&mut game.player, "red_toggle", 1.0);
        }
    } else {
        set(&mut game.player, "red_color", 0.0);
    }
    // oPlayer1 Step78-86 resets hidden corpses before environmental and
    // dead/stunned motion. The later bounced branch still adds one pixel.
    let dead = game.player.state == PlayerState::Dead || game.state == RunState::Dead;
    let invisible =
        value(&game.player, "hidden", 0.0) != 0.0 || value(&game.player, "visible", 1.0) == 0.0;
    if dead && invisible {
        stop_dead_motion(&mut game.player);
    }
    let pos = game.player.pos;
    if ledge_point(&game.world, pos, "oWaterSwim") && value(&game.player, "swimming", 0.0) == 0.0 {
        set(&mut game.player, "swimming", 1.0);
        crate::world_events::spawn_runtime_object(game, "oSplash", Vec2::new(pos.x, pos.y - 8.0));
        game.sound("sndSplash", pos);
    }
    let burning = value(&game.player, "burning", 0.0);
    if burning > 0.0 {
        if game.rng.range(5) == 0 {
            let x = pos.x - 8.0 + 4.0 + f64::from(game.rng.range(9));
            let y = pos.y - 8.0 + 4.0 + f64::from(game.rng.range(9));
            crate::world_events::spawn_runtime_object(game, "oBurn", Vec2::new(x, y));
        }
        set(&mut game.player, "burning", burning - 1.0);
    }
}

fn swimming_effects(game: &mut Game) {
    let pos = game.player.pos;
    let bubble_max = value(&game.player, "bubble_timer_max", 20.0);
    if swimming_without_lava(&game.world, &game.player) {
        record_fall_time(&mut game.player, 0.0);
        let bubble = value(&game.player, "bubble_timer", 0.0);
        if bubble > 0.0 {
            set(&mut game.player, "bubble_timer", bubble - 1.0);
        } else {
            crate::world_events::spawn_effect(game, "oBubble", Vec2::new(pos.x, pos.y - 4.0));
            set(&mut game.player, "bubble_timer", bubble_max);
        }
    } else {
        set(&mut game.player, "bubble_timer", bubble_max);
    }
}

/// The active Player Step prelude runs even when characterStepEvent is skipped
/// by a stun, death, ledge transition, or exit animation. Its fall injury and
/// synchronous Create events precede the swimming/bubble branch.
pub(super) fn active_prelude(game: &mut Game) {
    let canonical = platform_state::canonical(game);
    let parachute_exists = game
        .world
        .entities
        .iter()
        .any(|entity| entity.alive && entity.engine_active && entity.object == "oParachute");
    let p = &mut game.player;
    let stationary = matches!(
        p.sprite.as_str(),
        "sStunL" | "sDamselStunL" | "sTunnelStunL"
    );
    if p.stun > 0 && stationary {
        p.set_image_speed(0.4);
        p.stun -= 1;
    }
    if p.stun == 0 && stationary {
        // Source clears its independent stunned flag only on the stationary
        // stun sprite, including a zero-timer throw completed during Animation End.
        p.data.remove("source_stunned");
        platform_state::recovered(p, canonical);
    }
    let mut fall = value(p, "fall_timer", 0.0);
    // This is a derived controller cache, not the source existence predicate.
    set(p, "parachute_open", f64::from(parachute_exists));
    if parachute_exists {
        fall = 0.0;
    }
    let mut deploy_parachute = false;
    let mut remove_parachute = false;
    let mut injury = 0;
    let hidden_state = matches!(p.state, PlayerState::Stunned | PlayerState::Dead);
    let climbing = if canonical {
        match platform_state::read(p, true) {
            Some(state) => state == platform_state::State::Climbing,
            None => hidden_state && value(p, "source_platform_climbing", 0.0) != 0.0,
        }
    } else {
        p.state == PlayerState::Climbing
            || (hidden_state && value(p, "source_platform_climbing", 0.0) != 0.0)
    };
    if p.vel.y > 0.0 && !climbing {
        fall += 1.0;
        if fall > 16.0 {
            set(p, "wall_hurt", 0.0);
            set(p, "wallHurt", 0.0);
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
        game.spawn(
            "oParachute",
            Vec2::new(game.player.pos.x - 8.0, game.player.pos.y - 16.0),
        );
        record_fall_time(&mut game.player, 0.0);
        game.player.equipment.remove("Parachute");
        game.player.equipment.remove("parachute");
        set(&mut game.player, "parachute_open", 1.0);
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
            for _ in 0..3 {
                if value(&game.player, "bloodless", 0.0) == 0.0
                    && crate::world_events::detritus_instance_count(game) < 16
                {
                    game.spawn("oBlood", game.player.pos);
                }
            }
            if crate::statistics::is_real_level(game) {
                game.lifetime_stats
                    .misc_death(crate::statistics::MiscDeath::LongFall);
            }
        }
        set(&mut game.player, "bounced", 1.0);
        game.player.stun += 60;
        game.player.vel.y = -3.0;
        for (offset, velocity) in [(-4.0, -0.4), (4.0, 0.4)] {
            let id = crate::world_events::spawn_effect(
                game,
                "oPoof",
                Vec2::new(game.player.pos.x + offset, game.player.pos.y + 6.0),
            );
            game.world.entity_mut(id).unwrap().vel.x = velocity;
        }
        game.sound("sndThud", game.player.pos);
    }
    swimming_effects(game);
}

fn pit_prelude(game: &mut Game) {
    if game.player.pos.y <= game.world.height as f64 * 16.0 + 16.0
        || game.state == RunState::Dead
        || game.player.state == PlayerState::Dead
    {
        return;
    }
    if crate::statistics::is_real_level(game) {
        game.lifetime_stats
            .misc_death(crate::statistics::MiscDeath::Pit);
    }
    game.player.lose_health(99);
    stop_dead_motion(&mut game.player);
    if let Some(id) = game.player.held.take() {
        game.player.pickup_item_type.clear();
        if let Some(held) = game.world.entity_mut(id) {
            held.data.insert("visible".into(), 1.0);
            held.held = false;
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
        game.data.insert("bloodLevel".into(), 0.0);
        game.player.health += 1.0;
        crate::world_events::spawn_effect(
            game,
            "oHeart",
            Vec2::new(game.player.pos.x, game.player.pos.y - 8.0),
        );
        game.sound("sndKiss", game.player.pos);
    }
    let red = value(&game.player, "red_color", 0.0);
    if red < 55.0 {
        set(&mut game.player, "red_color", red + 5.0);
    }
    set(&mut game.player, "red_toggle", 0.0);
}
pub(super) fn stunned_tick(
    w: &mut World,
    p: &mut Player,
    time: u64,
    canonical: bool,
    retain_ducking: bool,
    solid_order: &[crate::dispatcher::Instance],
    events: &mut Vec<GameEvent>,
) {
    let dead = p.state == PlayerState::Dead;
    let bounced = value(p, "bounced", 0.0) > 0.0;
    p.vel.y += if bounced { 1.0 } else { 0.6 };
    if p.vel.y < 0.0 && edge(w, p, Side::Top, 1.0) {
        p.vel.y *= -0.8;
    }
    if edge(w, p, Side::Left, 1.0) || edge(w, p, Side::Right, 1.0) {
        p.vel.x *= -0.5;
    }
    // Source Step376 uses the pure platform-bottom line here. The separate
    // downward moveTo query still rejects platforms overlapping the body.
    if edge(w, p, Side::Bottom, 1.0)
        || precise_line(w, edge_rect(p, Side::Bottom, 1.0, false), "oPlatform")
    {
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
        set(p, "bounced", 1.0);
    }
    // xVelLimit is a persistent source variable, also read after recovery.
    set(p, "velocity_limit_x", 10.0);
    p.vel.x = p.vel.x.clamp(-10.0, 10.0);
    p.vel.y = p.vel.y.clamp(-10.0, 10.0);
    let down = value(p, "source_k_down", 0.0) != 0.0;
    move_player(w, p, time, down, solid_order, events);
    p.grounded = below(w, p);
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
    if value(&game.player, "bloodless", 0.0) != 0.0 {
        return;
    }
    for _ in 0..count {
        if crate::world_events::detritus_instance_count(game) < 16 {
            game.spawn("oBlood", game.player.pos);
        }
    }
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

fn wall_injury(game: &mut Game) {
    game.player.lose_health(1);
    let remaining = value(
        &game.player,
        "wall_hurt",
        value(&game.player, "wallHurt", 0.0),
    ) - 1.0;
    set(&mut game.player, "wall_hurt", remaining);
    set(&mut game.player, "wallHurt", remaining);
    game.events.push(GameEvent::Damage { amount: 1 });
}

/// Both source canopy cleanup sites create one used canopy before retiring all
/// active parachutes. The caller supplies the exact phase and Player origin.
fn remove_player_parachutes(game: &mut Game) {
    if game
        .world
        .entities
        .iter()
        .any(|entity| entity.alive && entity.engine_active && entity.object == "oParachute")
    {
        game.spawn(
            "oParaUsed",
            Vec2::new(game.player.pos.x - 8.0, game.player.pos.y - 24.0),
        );
        for entity in &mut game.world.entities {
            if entity.alive && entity.engine_active && entity.object == "oParachute" {
                entity.alive = false;
            }
        }
    }
    set(&mut game.player, "parachute_open", 0.0);
}

/// oPlayer1 Step1808-1913, after own-Step hurt and held release, before DIED.
/// Automatic Collision has not run, so its newly assigned stun belongs to the
/// following Player Step. The prior dead flag is independent of current HP.
pub(crate) fn late_hurt_step(game: &mut Game) {
    let dead = game.player.state == PlayerState::Dead || game.state == RunState::Dead;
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
        } else if value(p, "bounced", 0.0) > 0.0 {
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
        && value(
            &game.player,
            "wall_hurt",
            value(&game.player, "wallHurt", 0.0),
        ) > 0.0
    {
        // Direct births deliberately bypass scrCreateBlood's bloodless/16 gate.
        for _ in 0..3 {
            game.spawn("oBlood", game.player.pos);
        }
        wall_injury(game);
        game.sound("sndHurt", game.player.pos);
    }
    // This independent test follows sprite selection and can injure again.
    if edge(&game.world, &game.player, Side::Bottom, 1.0)
        && value(&game.player, "bounced", 0.0) == 0.0
    {
        set(&mut game.player, "bounced", 1.0);
        script_player_blood(game, 3);
        if value(
            &game.player,
            "wall_hurt",
            value(&game.player, "wallHurt", 0.0),
        ) > 0.0
        {
            wall_injury(game);
        }
    }
}
