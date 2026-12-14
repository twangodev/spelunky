//! Moon target actors and the legacy basketball adapter.

use super::{record, value};
use crate::dispatcher::Instance;
use crate::items::utility::{deflect_from_rim, score_basket, tick_rim_bounces};
use crate::{CollisionPrecision, Entity, Game, GameEvent, Rect, Vec2, items::player_dead};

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
    let difficulty = match e.pos.x {
        208.0 => 2.0,
        256.0 => 4.0,
        _ => 1.0,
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
pub(crate) fn bat_target_collision(game: &mut Game, id: u64, other: Instance) {
    let Some(target) = game.world.entity(id).cloned() else {
        return;
    };
    match other {
        Instance::Entity(arrow) if crate::catalog::is_a(other.object(game), "oArrow") => {
            defeat_bat_target(game, &target, Some(arrow));
        }
        // oPlayer1 is the source corpus's sole oCharacter descendant.
        Instance::Player => {
            if (game.player.pos.x - (target.pos.x + 8.0)).abs() > 12.0 {
                return;
            }
            bat_target_player_contact(game, &target);
        }
        _ => {}
    }
}

fn retire_arrow(game: &mut Game, id: u64) {
    if let Some(arrow) = game.world.entity_mut(id) {
        // Inherited Item Destroy uses held alone. pickupItemType survives.
        if arrow.held {
            game.player.held = None;
        }
        arrow.alive = false;
    }
}

fn defeat_bat_target(game: &mut Game, target: &Entity, arrow: Option<u64>) {
    game.sound("sndHit", target.pos);
    game.sound("sndCoin", target.pos);
    *game.data.entry("baskets".into()).or_default() += target.value("difficulty");
    let respawn_x = if let Some(id) = arrow {
        retire_arrow(game, id);
        target.value("xMid")
    } else {
        // A stomp respawns at the target's current X, including its oscillation.
        target.pos.x
    };
    spawn_target(game, respawn_x, -64.0);
    if arrow.is_some() && target.sprite == "sUFO" {
        game.spawn("oUFOCrash", target.pos);
    } else {
        let center = Vec2::new(target.pos.x + 8.0, target.pos.y + 8.0);
        crate::enemies::create_blood(game, target, center, 3);
    }
    game.world.entity_mut(target.id).unwrap().alive = false;
}

fn bat_target_player_contact(game: &mut Game, target: &Entity) {
    let stomp = !player_dead(game)
        && crate::player::source_airborne(game)
        && game.player.pos.y < target.pos.y + 8.0
        && game.player.data.get("swimming").copied().unwrap_or(0.0) == 0.0;
    if stomp {
        game.player.vel.y = -6.0 - 0.2 * game.player.vel.y;
        defeat_bat_target(game, target, None);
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

fn snapshot_in_creation_order<'a>(
    actors: impl Iterator<Item = &'a Entity>,
) -> Vec<(u64, u64, Vec2)> {
    let mut actors: Vec<_> = actors.map(|e| (e.creation_serial, e.id, e.pos)).collect();
    actors.sort_by_key(|(serial, _, _)| *serial);
    actors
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
    let targets = game
        .world
        .live_named("oBatTarget")
        .filter(|e| e.engine_active);
    for (_, id, pos) in snapshot_in_creation_order(targets) {
        for y_vel in [-1.0, 1.0] {
            let poof = game.spawn("oPoof", Vec2::new(pos.x + 8.0, pos.y));
            game.world.entity_mut(poof).unwrap().vel = Vec2::new(0.0, y_vel);
        }
        game.world.entity_mut(id).unwrap().alive = false;
    }
    for (_, id, pos) in snapshot_in_creation_order(game.world.live_named("oEntrance")) {
        game.spawn("oXScores", pos);
        game.world.entity_mut(id).unwrap().alive = false;
    }
    game.data.insert("hub_alarm10".into(), 30.0);
}

// Death reveals the score without replacing the targets and entrance as timeout does.
pub(super) fn record_death(game: &mut Game) {
    game.data.insert("timer".into(), -1.0);
    game.data.insert("hub_alarm10".into(), 30.0);
    game.data.insert("moon_death_recorded".into(), 1.0);
    record(game, "mini2", value(game, "baskets"));
}

pub(in crate::hub) fn step(game: &mut Game) {
    if !game.dispatcher.running && game.level_tick == 70 {
        spawn_opening_targets(game);
    }
    if (game.player.health <= 0.0 || player_dead(game)) && value(game, "moon_death_recorded") == 0.0
    {
        record_death(game);
    }
    // Live BatTarget Steps/Collisions are source-dispatched; preserve the
    // direct nonrunning adapter below for historical subsystem fixtures only.
    if game.dispatcher.running {
        return;
    }
    // Score/reveal bookkeeping does not disable the targets' independent
    // Step and collision callbacks. Timeout Alarm 11 destroys them explicitly.
    let ids = game
        .world
        .snapshot_entity_ids(|e| e.alive && e.object == "oBatTarget");
    for id in ids {
        let timer = value(game, "timer");
        let e = game.world.entity_mut(id).unwrap();
        // Historical adapters use literal direction values, including for
        // fixtures that bypass the BatTarget Create event.
        move_bat_target(e, timer, 0.0, 1.0);
        let bounds = e.sprite_bounds();
        let aligned = (game.player.pos.x - e.pos.x - 8.0).abs() <= 12.0;
        let arrow = game
            .world
            .live_named("oArrow")
            .find(|a| swept(a).intersects(bounds))
            .map(|a| a.id);
        if arrow.is_none() && !(aligned && game.player.sprite_bounds().intersects(bounds)) {
            continue;
        }
        let target = game.world.entity(id).unwrap().clone();
        if let Some(arrow) = arrow {
            defeat_bat_target(game, &target, Some(arrow));
        } else {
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
    for index in 0..game.world.entities.len() {
        let ball = &game.world.entities[index];
        if !ball.alive || ball.object != "oBasketball" {
            continue;
        }
        let mut ball = ball.clone();
        let origin = ball.pos;
        let by_distance =
            |a: &Entity, b: &Entity| a.pos.distance(origin).total_cmp(&b.pos.distance(origin));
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
            if let Some(rim) = game
                .world
                .live_named("oRimDeflect")
                .filter(|rim| rim.bounds().intersects(contact))
                .min_by(|a, b| by_distance(a, b))
            {
                ball.vel.y *= -0.8;
                deflect_from_rim(&mut ball, rim.pos.x);
            }
        }
        tick_rim_bounces(&mut ball);
        let inside = game
            .world
            .live_named("oRim")
            .any(|rim| rim.bounds().contains(ball.pos));
        if inside
            && ball.value("goingIn") == 0.0
            && (ball.vel.y > 0.0 || ball.held && crate::player::source_falling(game))
        {
            score_basket(game, &ball);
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
                .min_by(|a, b| by_distance(a, b))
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
    let Some(e) = game
        .world
        .entity_mut(id)
        .filter(|e| e.value("hub_initialized") == 0.0)
    else {
        return;
    };
    let direction = game.rng.range(2);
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

pub(crate) fn target_collision(game: &mut Game, id: u64, other: Instance) {
    let Instance::Entity(arrow) = other else {
        return;
    };
    let Some(projectile) = game
        .world
        .entity_mut(arrow)
        .filter(|e| crate::catalog::is_a(&e.object, "oArrow"))
    else {
        return;
    };
    let arrow_y = projectile.pos.y;
    projectile.vel = Vec2::default();
    let Some(target) = game.world.entity_mut(id) else {
        return;
    };
    let life = target.value("life");
    if target.value("dying") == 0.0 {
        target.data.insert("dying".into(), 1.0);
        let pos = target.pos;
        let distance = (arrow_y - pos.y).abs();
        let points = if distance <= 2.0 {
            game.sound("sndCoin", pos);
            5.0
        } else if (3.0..=6.0).contains(&distance) {
            3.0
        } else if (7.0..=10.0).contains(&distance) {
            2.0
        } else {
            1.0
        };
        *game.data.entry("baskets".into()).or_default() += points;
        game.sound("sndHit", pos);
    }
    if life <= 2.0 {
        retire_arrow(game, arrow);
    }
}

/// Compatibility for direct hub::tick callers without the engine dispatcher.
/// Live source Steps and precise Collision events use the callbacks above.
pub(in crate::hub) fn static_targets(game: &mut Game) {
    let ids = game
        .world
        .snapshot_entity_ids(|e| e.alive && e.engine_active && e.object == "oTarget");
    for id in ids {
        create_target(game, id);
        target_step(game, id);
        let target = game.world.entity(id).unwrap();
        let arrows = game.world.snapshot_entity_ids(|a| {
            a.alive
                && a.engine_active
                && crate::catalog::is_a(&a.object, "oArrow")
                && a.event_intersects(target)
        });
        for arrow in arrows {
            target_collision(game, id, Instance::Entity(arrow));
        }
    }
}
