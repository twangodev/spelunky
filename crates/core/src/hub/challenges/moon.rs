//! Moon target actors and the legacy basketball adapter.

use super::{record, value};
use crate::{CollisionPrecision, Entity, Game, GameEvent, PlayerState, Rect, RunState, Vec2};

fn spawn_target(game: &mut Game, x: f64, y: f64) {
    game.spawn("oBatTarget", Vec2::new(x, y));
}

pub(super) fn spawn_opening_targets(game: &mut Game) {
    for (x, y) in [(160.0, -16.0), (208.0, -64.0), (256.0, -128.0)] {
        spawn_target(game, x, y);
    }
}

/// Root object: this Create has no Item/Enemy inheritance and no RNG draws.
pub(crate) fn create_bat_target(game: &mut Game, id: u64) {
    let ufo = value(game, "timer") <= 20.0;
    let Some(e) = game.world.entity_mut(id) else {
        return;
    };
    if e.value("bat_target_create_initialized") != 0.0 {
        return;
    }
    let difficulty = if e.pos.x == 208.0 {
        2.0
    } else if e.pos.x == 256.0 {
        4.0
    } else {
        1.0
    };
    for (name, field) in [
        // Explicit builtin default bypasses Scene's directional-name fallback;
        // this parentless object's source Create never flips the sprite.
        ("image_xscale", 1.0),
        ("bat_target_create_initialized", 1.0),
        ("bloodless", 0.0),
        ("UP", 0.0),
        ("DOWN", 1.0),
        ("dir", 1.0),
        ("difficulty", difficulty + if ufo { 2.0 } else { 0.0 }),
        ("xMid", e.pos.x),
        ("xDiff", 0.0),
    ] {
        e.data.insert(name.into(), field);
    }
    if ufo {
        e.set_sprite("sUFO");
    }
}

pub(crate) fn bat_target_step(game: &mut Game, id: u64) {
    let timer = value(game, "timer");
    let Some(e) = game.world.entity_mut(id) else {
        return;
    };
    let [up, down] = [e.value("UP"), e.value("DOWN")];
    move_bat_target(e, timer, up, down);
}

fn move_bat_target(e: &mut Entity, timer: f64, up: f64, down: f64) {
    if e.value("dir") == up {
        e.pos.y -= e.value("difficulty");
        if e.pos.y <= 64.0 {
            e.data.insert("dir".into(), down);
        }
    } else if e.value("dir") == down {
        e.pos.y += e.value("difficulty");
        if e.pos.y >= 160.0 {
            e.data.insert("dir".into(), up);
        }
    }
    if timer <= 20.0 && e.pos.y > 64.0 {
        e.pos.x =
            e.value("xMid") - (crate::catalog::source_sin_degrees(e.value("xDiff")) * 32.0).abs();
        e.data.insert("xDiff".into(), e.value("xDiff") + 0.01);
    }
}

/// Source Collision supplies current precise mask overlap and active membership.
pub(crate) fn bat_target_collision(game: &mut Game, id: u64, other: crate::dispatcher::Instance) {
    let Some(target) = game.world.entity(id).cloned() else {
        return;
    };
    match other {
        crate::dispatcher::Instance::Entity(arrow)
            if crate::catalog::is_a(other.object(game), "oArrow") =>
        {
            bat_target_arrow_hit(game, &target, arrow);
        }
        // oPlayer1 is the source corpus's sole oCharacter descendant.
        crate::dispatcher::Instance::Player => {
            if (game.player.pos.x - (target.pos.x + 8.0)).abs() > 12.0 {
                return;
            }
            bat_target_player_contact(game, &target);
        }
        _ => {}
    }
}

fn credit_bat_target(game: &mut Game, target: &Entity) {
    game.sound("sndHit", target.pos);
    game.sound("sndCoin", target.pos);
    *game.data.entry("baskets".into()).or_default() += target.value("difficulty");
}

fn bat_target_arrow_hit(game: &mut Game, target: &Entity, arrow: u64) {
    credit_bat_target(game, target);
    // Inherited Item Destroy uses held alone; pickupItemType survives.
    if game.world.entity(arrow).is_some_and(|e| e.held) {
        game.player.held = None;
    }
    if let Some(e) = game.world.entity_mut(arrow) {
        e.alive = false;
    }
    spawn_target(game, target.value("xMid"), -64.0);
    if target.sprite == "sUFO" {
        game.spawn("oUFOCrash", target.pos);
    } else {
        bat_target_hit_blood(game, target);
    }
    game.world.entity_mut(target.id).unwrap().alive = false;
}

fn bat_target_hit_blood(game: &mut Game, target: &Entity) {
    crate::enemies::create_blood(
        game,
        target,
        Vec2::new(target.pos.x + 8.0, target.pos.y + 8.0),
        3,
    );
}

fn bat_target_player_contact(game: &mut Game, target: &Entity) {
    let stomp = !crate::items::player_dead(game)
        && crate::player::source_airborne(game)
        && game.player.pos.y < target.pos.y + 8.0
        && game.player.data.get("swimming").copied().unwrap_or(0.0) == 0.0;
    if stomp {
        game.player.vel.y = -6.0 - 0.2 * game.player.vel.y;
        credit_bat_target(game, target);
        // The Character callback uses the target's current X, including its oscillation.
        spawn_target(game, target.pos.x, -64.0);
        bat_target_hit_blood(game, target);
        game.world.entity_mut(target.id).unwrap().alive = false;
    } else if game.player.invincible == 0 {
        // Dead characters retain this callback, with life clamped at zero.
        game.player.data.insert("blink".into(), 30.0);
        game.player.invincible = 30;
        game.player.vel.x = if game.player.pos.x < target.pos.x {
            -6.0
        } else {
            6.0
        };
        if game.player.health > 0.0 {
            game.player.lose_health(1);
            game.events.push(GameEvent::Damage { amount: 1 });
        }
        crate::enemies::create_blood(
            game,
            target,
            Vec2::new(target.pos.x + 4.0, target.pos.y + 4.0),
            1,
        );
        game.sound("sndHurt", game.player.pos);
    }
}

// Literal oMoonRoom Alarm 11: record/reveal, targets in creation order,
// then entrance replacement. New instances run Create before producer writes.
pub(super) fn moon_alarm11(game: &mut Game) {
    let timer = value(game, "timer") - 1.0;
    game.data.insert("timer".into(), timer);
    if timer != 0.0 {
        game.data.insert("hub_alarm11".into(), 30.0);
        return;
    }
    record(game, "mini2", value(game, "baskets"));
    game.data.insert("timer".into(), -1.0);
    game.game_over.draw_status = 1;
    let mut targets: Vec<_> = game
        .world
        .entities
        .iter()
        .filter(|e| e.alive && e.engine_active && e.object == "oBatTarget")
        .map(|e| (e.creation_serial, e.id, e.pos))
        .collect();
    targets.sort_by_key(|(serial, _, _)| *serial);
    for (_, id, pos) in targets {
        for y_vel in [-1.0, 1.0] {
            let poof = game.spawn("oPoof", Vec2::new(pos.x + 8.0, pos.y));
            game.world.entity_mut(poof).unwrap().vel = Vec2::new(0.0, y_vel);
        }
        game.world.entity_mut(id).unwrap().alive = false;
    }
    let mut doors: Vec<_> = game
        .world
        .entities
        .iter()
        .filter(|e| e.alive && e.object == "oEntrance")
        .map(|e| (e.creation_serial, e.id, e.pos))
        .collect();
    doors.sort_by_key(|(serial, _, _)| *serial);
    for (_, id, pos) in doors {
        game.spawn("oXScores", pos);
        game.world.entity_mut(id).unwrap().alive = false;
    }
    game.data.insert("hub_alarm10".into(), 30.0);
}

pub(in crate::hub) fn step(game: &mut Game) {
    if !game.dispatcher.running && game.level_tick == 70 {
        spawn_opening_targets(game);
    }
    let died = game.player.health <= 0.0
        || game.player.state == PlayerState::Dead
        || game.state == RunState::Dead;
    // Player's first fatal Step records Moon and schedules its own 30-tick
    // reveal, but does not run the living-timeout target/entrance replacement.
    if died && value(game, "moon_death_recorded") == 0.0 {
        record(game, "mini2", value(game, "baskets"));
        game.data.insert("timer".into(), -1.0);
        game.data.insert("hub_alarm10".into(), 30.0);
        game.data.insert("moon_death_recorded".into(), 1.0);
    }
    // Live BatTarget Steps/Collisions are source-dispatched; preserve the
    // direct nonrunning adapter below for historical subsystem fixtures only.
    if game.dispatcher.running {
        return;
    }
    // Score/reveal bookkeeping does not disable the targets' independent
    // Step and collision callbacks. Timeout Alarm 11 destroys them explicitly.
    let ids: Vec<_> = game
        .world
        .entities
        .iter()
        .filter(|e| e.alive && e.object == "oBatTarget")
        .map(|e| e.id)
        .collect();
    for id in ids {
        let timer = value(game, "timer");
        let e = game.world.entity_mut(id).unwrap();
        // Historical adapters use literal direction values, including for
        // fixtures that bypass the BatTarget Create event.
        move_bat_target(e, timer, 0.0, 1.0);
        let target = e.clone();
        let arrow = game
            .world
            .entities
            .iter()
            .find(|a| {
                a.alive && a.object == "oArrow" && swept(a).intersects(target.sprite_bounds())
            })
            .map(|a| a.id);
        let aligned = (game.player.pos.x - target.pos.x - 8.0).abs() <= 12.0;
        let touching = game
            .player
            .sprite_bounds()
            .intersects(target.sprite_bounds())
            && aligned;
        if let Some(arrow) = arrow {
            bat_target_arrow_hit(game, &target, arrow);
        } else if touching {
            bat_target_player_contact(game, &target);
        }
    }
}
fn swept(e: &Entity) -> Rect {
    let now = e.sprite_bounds();
    Rect::new(
        now.x.min(now.x + e.previous_pos.x - e.pos.x),
        now.y.min(now.y + e.previous_pos.y - e.pos.y),
        now.w + (e.pos.x - e.previous_pos.x).abs(),
        now.h + (e.pos.y - e.previous_pos.y).abs(),
    )
}

/// Legacy basketball objects are supported even though Classic 1.1's Moon room
/// has no basketball instances (its spawning controller code is commented out).
pub(in crate::hub) fn basketball(game: &mut Game) {
    let rims: Vec<_> = game
        .world
        .entities
        .iter()
        .filter(|e| e.alive && e.object == "oRim")
        .map(Entity::bounds)
        .collect();
    let deflectors: Vec<_> = game
        .world
        .entities
        .iter()
        .filter(|e| e.alive && e.object == "oRimDeflect")
        .cloned()
        .collect();
    for index in 0..game.world.entities.len() {
        let mut ball = game.world.entities[index].clone();
        if !ball.alive || ball.object != "oBasketball" {
            continue;
        }
        ball.data.insert("bboxLeft".into(), -4.0);
        ball.data.insert("bboxRight".into(), 4.0);
        ball.data.insert("bboxTop".into(), -4.0);
        ball.data.insert("bboxBottom".into(), 4.0);
        ball.data.insert("bounceFactor".into(), 0.7);
        ball.data.insert("frictionFactor".into(), 0.6);
        if ball.previous_pos.x != ball.pos.x
            && ball.vel.x * (ball.pos.x - ball.previous_pos.x) < 0.0
        {
            ball.data.insert("wallBounce".into(), 1.0);
        }
        if ball.previous_pos.y < ball.pos.y && ball.vel.y <= 0.0 {
            ball.data.insert("wallBounce".into(), 0.0);
        }
        if ball.value("goingIn") == 0.0 && ball.value("bounces") < 40.0 {
            let contact = Rect::new(ball.pos.x - 1.0, ball.pos.y + 4.0, 2.0, 1.0);
            if let Some(rim) = deflectors
                .iter()
                .filter(|rim| rim.bounds().intersects(contact))
                .min_by(|a, b| {
                    a.pos
                        .distance(ball.pos)
                        .total_cmp(&b.pos.distance(ball.pos))
                })
            {
                ball.vel.y *= -0.8;
                let center = rim.pos.x + 8.0;
                let distance = (center - ball.pos.x).abs();
                if ball.pos.x < center && distance > 7.0 {
                    ball.vel = Vec2::new(-2.0, -0.5);
                } else if ball.pos.x > center && distance > 7.0 {
                    ball.vel = Vec2::new(2.0, -0.5);
                } else if distance < 4.0 {
                    ball.vel = Vec2::new(if ball.pos.x < center { 1.0 } else { -0.2 }, -0.5);
                }
                ball.data
                    .insert("bounces".into(), ball.value("bounces") + 10.0);
            }
        }
        if ball.value("bounces") > 0.0 {
            ball.data
                .insert("bounces".into(), ball.value("bounces") - 1.0);
        }
        let inside = rims.iter().any(|r| r.contains(ball.pos));
        if inside
            && ball.value("goingIn") == 0.0
            && (ball.vel.y > 0.0 || ball.held && crate::player::source_falling(game))
        {
            let points = if ball.held {
                1.0
            } else if ball.value("wallBounce") != 0.0 {
                3.0
            } else {
                2.0
            };
            *game.data.entry("baskets".into()).or_default() += points;
            ball.data.insert("goingIn".into(), 1.0);
            ball.vel = Vec2::default();
            ball.held = false;
            if game.player.held == Some(ball.id) {
                game.player.held = None;
            }
            game.data.insert("hub_alarm0".into(), 20.0);
            if let Some(basket) = game
                .world
                .entities
                .iter_mut()
                .filter(|e| e.object == "oBasket")
                .min_by(|a, b| {
                    a.pos
                        .distance(ball.pos)
                        .total_cmp(&b.pos.distance(ball.pos))
                })
            {
                basket.set_sprite("sBasketSwoosh");
                basket.animation = 0.0;
            }
        } else if !inside {
            ball.data.insert("goingIn".into(), 0.0);
        }
        ball.set_sprite(
            if ball.held
                && game.world.solid_point_active(
                    Vec2::new(ball.pos.x, ball.pos.y + 6.0),
                    CollisionPrecision::BoundingBox,
                    None,
                )
            {
                "sDribble"
            } else {
                "sBasketball"
            },
        );
        game.world.entities[index] = ball;
    }
}
/// Literal oTarget Create; normal Game.spawn invokes this synchronously.
pub(crate) fn create_target(game: &mut Game, id: u64) {
    if !game
        .world
        .entity(id)
        .is_some_and(|e| e.value("hub_initialized") == 0.0)
    {
        return;
    }
    let direction = game.rng.range(2);
    let e = game.world.entity_mut(id).unwrap();
    for (name, value) in [
        ("hub_initialized", 1.0),
        ("life", 20.0),
        ("dying", 0.0),
        ("UP", 0.0),
        ("DOWN", 1.0),
        ("dir", f64::from(direction)),
        ("moveOff", 32.0),
        ("hard", f64::from(e.pos.x > 208.0)),
        ("xDiff", 0.0),
    ] {
        e.data.insert(name.into(), value);
    }
}

pub(crate) fn target_step(game: &mut Game, id: u64) {
    let timer = value(game, "timer");
    let Some(e) = game.world.entity_mut(id) else {
        return;
    };
    if e.value("dying") != 0.0 {
        if e.value("life") > 0.0 {
            e.data.insert("life".into(), e.value("life") - 1.0);
        } else {
            e.data.insert("life".into(), 20.0);
            e.data.insert("dying".into(), 0.0);
        }
    } else {
        if e.value("dir") == 0.0 || e.value("dir") == 1.0 {
            let up = e.value("dir") == 0.0;
            let speed = if e.value("hard") != 0.0 { 2.0 } else { 1.0 };
            e.pos.y += if up { -speed } else { speed };
            e.data.insert("moveOff".into(), e.value("moveOff") + 1.0);
            if up && e.pos.y <= 64.0 || !up && e.pos.y >= 160.0 || e.value("moveOff") > 64.0 {
                e.data.insert("dir".into(), f64::from(up));
                e.data.insert("moveOff".into(), 0.0);
            }
        }
        if timer <= 30.0 {
            e.pos.x = 240.0 - (crate::catalog::source_sin_degrees(e.value("xDiff")) * 64.0).abs();
            e.data.insert("xDiff".into(), e.value("xDiff") + 0.01);
        }
    }
}

pub(crate) fn target_collision(game: &mut Game, id: u64, other: crate::dispatcher::Instance) {
    let crate::dispatcher::Instance::Entity(arrow) = other else {
        return;
    };
    let Some(a) = game.world.entity(arrow) else {
        return;
    };
    if !crate::catalog::is_a(&a.object, "oArrow") {
        return;
    }
    let arrow_y = a.pos.y;
    game.world.entity_mut(arrow).unwrap().vel = Vec2::default();
    let Some(target) = game.world.entity(id).cloned() else {
        return;
    };
    if target.value("dying") == 0.0 {
        game.world
            .entity_mut(id)
            .unwrap()
            .data
            .insert("dying".into(), 1.0);
        let distance = (arrow_y - target.pos.y).abs();
        let points = if distance <= 2.0 {
            game.sound("sndCoin", target.pos);
            5.0
        } else if (3.0..=6.0).contains(&distance) {
            3.0
        } else if (7.0..=10.0).contains(&distance) {
            2.0
        } else {
            1.0
        };
        *game.data.entry("baskets".into()).or_default() += points;
        game.sound("sndHit", target.pos);
    }
    if target.value("life") <= 2.0 {
        // Arrow inherits only oItem's held-hand cleanup in Destroy.
        if game.world.entity(arrow).is_some_and(|e| e.held) {
            game.player.held = None;
        }
        game.world.entity_mut(arrow).unwrap().alive = false;
    }
}

/// Compatibility for direct hub::tick callers without the engine dispatcher.
/// Live source Steps and precise Collision events use the callbacks above.
pub(in crate::hub) fn static_targets(game: &mut Game) {
    let ids: Vec<_> = game
        .world
        .entities
        .iter()
        .filter(|e| e.alive && e.engine_active && e.object == "oTarget")
        .map(|e| e.id)
        .collect();
    for id in ids {
        create_target(game, id);
        target_step(game, id);
        let target = game.world.entity(id).unwrap().clone();
        let arrows: Vec<_> = game
            .world
            .entities
            .iter()
            .filter(|a| {
                a.alive
                    && a.engine_active
                    && crate::catalog::is_a(&a.object, "oArrow")
                    && a.event_intersects(&target)
            })
            .map(|a| a.id)
            .collect();
        for arrow in arrows {
            target_collision(game, id, crate::dispatcher::Instance::Entity(arrow));
        }
    }
}
