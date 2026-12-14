//! Moon target actors and the legacy basketball adapter.

use super::record;
use crate::dispatcher::Instance;
use crate::items::utility::{deflect_from_rim, score_basket, tick_rim_bounces};
use crate::{Entity, Game, GameEvent, Rect, Vec2};

fn initialize_target_motion(target: &mut Entity, direction: f64) {
    target.set_value("UP", 0.0);
    target.set_value("DOWN", 1.0);
    target.set_value("dir", direction);
    target.set_value("xDiff", 0.0);
}

fn oscillate_target(target: &mut Entity, center: f64, range: f64) {
    let phase = target.value("xDiff");
    target.pos.x = center - (crate::catalog::source_sin_degrees(phase) * range).abs();
    target.set_value("xDiff", phase + 0.01);
}

pub(super) fn spawn_opening_targets(game: &mut Game) {
    for (x, y) in [(160.0, -16.0), (208.0, -64.0), (256.0, -128.0)] {
        game.spawn("oBatTarget", Vec2::new(x, y));
    }
}

/// Root object: this Create has no Item/Enemy inheritance and no RNG draws.
pub(crate) fn create_bat_target(game: &mut Game, id: u64) {
    let ufo = game.value("timer") <= 20.0;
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
    initialize_target_motion(e, 1.0);
    // An explicit scale prevents the renderer from inferring a facing from the sprite name.
    e.set_value("image_xscale", 1.0);
    e.set_value("bat_target_create_initialized", 1.0);
    e.set_value("bloodless", 0.0);
    e.set_value("difficulty", difficulty + if ufo { 2.0 } else { 0.0 });
    e.set_value("xMid", e.pos.x);
    if ufo {
        e.set_sprite("sUFO");
    }
}

pub(crate) fn bat_target_step(game: &mut Game, id: u64) {
    let timer = game.value("timer");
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
            e.set_value("dir", down);
        }
    } else if e.value("dir") == down {
        e.pos.y += e.value("difficulty");
        if e.pos.y >= 160.0 {
            e.set_value("dir", up);
        }
    }
    if timer <= 20.0 && e.pos.y > 64.0 {
        oscillate_target(e, e.value("xMid"), 32.0);
    }
}

/// Source Collision supplies current precise mask overlap and active membership.
pub(crate) fn bat_target_collision(game: &mut Game, id: u64, other: Instance) {
    let Some(target) = game.world.entity(id) else {
        return;
    };
    let arrow = match other {
        Instance::Entity(arrow) if crate::catalog::is_a(other.object(game), "oArrow") => {
            Some(arrow)
        }
        Instance::Player => {
            if (game.player.pos.x - (target.pos.x + 8.0)).abs() > 12.0 {
                return;
            }
            None
        }
        _ => return,
    };
    let target = target.clone();
    hit_bat_target(game, &target, arrow);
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

fn hit_bat_target(game: &mut Game, target: &Entity, arrow: Option<u64>) {
    let respawn_x = match arrow {
        Some(_) => target.value("xMid"),
        None if crate::enemies::player_jumping_on(game, target.pos.y + 8.0) => {
            game.player.vel.y = -6.0 - 0.2 * game.player.vel.y;
            target.pos.x
        }
        None => return hurt_player(game, target),
    };
    game.sound("sndHit", target.pos);
    game.sound("sndCoin", target.pos);
    *game.data.entry("baskets".into()).or_default() += target.value("difficulty");
    if let Some(id) = arrow {
        retire_arrow(game, id);
    }
    game.spawn("oBatTarget", Vec2::new(respawn_x, -64.0));
    if arrow.is_some() && target.sprite == "sUFO" {
        game.spawn("oUFOCrash", target.pos);
    } else {
        let center = target.pos.offset(8.0, 8.0);
        crate::enemies::create_blood(game, target, center, 3);
    }
    game.world.entity_mut(target.id).unwrap().alive = false;
}

fn hurt_player(game: &mut Game, target: &Entity) {
    if game.player.invincible == 0 {
        // Dead characters retain this callback, with life clamped at zero.
        game.player.set_value("blink", 30.0);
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
        crate::enemies::create_blood(game, target, target.pos.offset(4.0, 4.0), 1);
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
    let timer = game.value("timer") - 1.0;
    game.set_value("timer", timer);
    if timer != 0.0 {
        game.set_value("hub_alarm11", 30.0);
        return;
    }
    record(game, "mini2", game.value("baskets"));
    game.set_value("timer", -1.0);
    game.game_over.draw_status = 1;
    for (_, id, pos) in snapshot_in_creation_order(game.world.active_named("oBatTarget")) {
        for y_vel in [-1.0, 1.0] {
            game.spawn_mut("oPoof", Vec2::new(pos.x + 8.0, pos.y)).vel = Vec2::new(0.0, y_vel);
        }
        game.world.entity_mut(id).unwrap().alive = false;
    }
    for (_, id, pos) in snapshot_in_creation_order(game.world.live_named("oEntrance")) {
        game.spawn("oXScores", pos);
        game.world.entity_mut(id).unwrap().alive = false;
    }
    game.set_value("hub_alarm10", 30.0);
}

// Death reveals the score without replacing the targets and entrance as timeout does.
pub(super) fn record_death(game: &mut Game) {
    game.set_value("timer", -1.0);
    game.set_value("hub_alarm10", 30.0);
    game.set_value("moon_death_recorded", 1.0);
    record(game, "mini2", game.value("baskets"));
}

pub(in crate::hub) fn step(game: &mut Game) {
    if !game.dispatcher.running && game.level_tick == 70 {
        spawn_opening_targets(game);
    }
    if (game.player.health <= 0.0 || game.player_is_dead())
        && game.value("moon_death_recorded") == 0.0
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
        let timer = game.value("timer");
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
        hit_bat_target(game, &target, arrow);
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
        ball.set_item_bounds([-4.0, -4.0, 4.0, 4.0]);
        ball.set_value("bounceFactor", 0.7);
        ball.set_value("frictionFactor", 0.6);
        if ball.previous_pos.x != ball.pos.x
            && ball.vel.x * (ball.pos.x - ball.previous_pos.x) < 0.0
        {
            ball.set_value("wallBounce", 1.0);
        }
        if ball.previous_pos.y < ball.pos.y && ball.vel.y <= 0.0 {
            ball.set_value("wallBounce", 0.0);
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
            ball.set_value("goingIn", 1.0);
            ball.vel = Vec2::default();
            ball.held = false;
            game.player.detach_held_instance(ball.id);
            game.set_value("hub_alarm0", 20.0);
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
            ball.set_value("goingIn", 0.0);
        }
        let floor = Vec2::new(ball.pos.x, ball.pos.y + 6.0);
        let dribbling = ball.held && game.world.active_solid_at(floor);
        ball.set_sprite(if dribbling { "sDribble" } else { "sBasketball" });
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
    initialize_target_motion(e, f64::from(game.rng.range(2)));
    e.set_value("hub_initialized", 1.0);
    e.set_value("life", 20.0);
    e.set_value("dying", 0.0);
    e.set_value("moveOff", 32.0);
    e.set_value("hard", f64::from(e.pos.x > 208.0));
}

pub(crate) fn target_step(game: &mut Game, id: u64) {
    let timer = game.value("timer");
    let Some(e) = game.world.entity_mut(id) else {
        return;
    };
    if e.value("dying") != 0.0 {
        if e.value("life") > 0.0 {
            e.set_value("life", e.value("life") - 1.0);
        } else {
            e.set_value("life", 20.0);
            e.set_value("dying", 0.0);
        }
        return;
    }

    let direction = e.value("dir");
    if direction == 0.0 || direction == 1.0 {
        let up = direction == 0.0;
        let speed = if e.value("hard") != 0.0 { 2.0 } else { 1.0 };
        e.pos.y += if up { -speed } else { speed };
        let elapsed = e.value("moveOff") + 1.0;
        if up && e.pos.y <= 64.0 || !up && e.pos.y >= 160.0 || elapsed > 64.0 {
            e.set_value("dir", f64::from(up));
            e.set_value("moveOff", 0.0);
        } else {
            e.set_value("moveOff", elapsed);
        }
    }
    if timer <= 30.0 {
        oscillate_target(e, 240.0, 64.0);
    }
}

pub(crate) fn target_collision(game: &mut Game, id: u64, other: Instance) {
    let Some(projectile) = other
        .live_entity_mut(&mut game.world)
        .filter(|e| crate::catalog::is_a(&e.object, "oArrow"))
    else {
        return;
    };
    let arrow = projectile.id;
    let arrow_y = projectile.pos.y;
    projectile.vel = Vec2::default();
    let Some(target) = game.world.entity_mut(id) else {
        return;
    };
    let life = target.value("life");
    if target.value("dying") == 0.0 {
        target.set_value("dying", 1.0);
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
        let arrows = game
            .world
            .snapshot_entity_ids(|a| a.is_active_member_of("oArrow") && a.event_intersects(target));
        for arrow in arrows {
            target_collision(game, id, Instance::Entity(arrow));
        }
    }
}
