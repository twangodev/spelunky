use crate::{CollisionPrecision, Entity, Game, Vec2};

pub(super) fn airborne_above(game: &Game, ceiling: f64) -> bool {
    crate::player::source_airborne(game)
        && game.player.pos.y < ceiling
        && game.player.data.get("swimming").copied().unwrap_or(0.0) == 0.0
}

pub(super) fn jumping_on(game: &Game, ceiling: f64) -> bool {
    super::player_alive(game) && airborne_above(game, ceiling)
}

pub(super) enum Stomp {
    FloorGuarded,
    CeilDirect,
    AlienBoss,
}

// Classic casts before adding one except for the alien boss.
pub(super) fn stomp(game: &mut Game, enemy: &mut Entity, rule: Stomp) {
    let fall_units = game.player.data.get("fall_timer").copied().unwrap_or(0.0) / 16.0;
    let (damage, bleed) = match rule {
        Stomp::FloorGuarded => (
            fall_units.floor() as i32 + 1,
            enemy.value("bloodless") == 0.0,
        ),
        Stomp::CeilDirect => (fall_units.ceil() as i32, true),
        Stomp::AlienBoss => (
            (fall_units.floor() + 1.0) as i32,
            enemy.value("bloodless") == 0.0,
        ),
    };
    game.player.vel.y = -6.0 - 0.2 * game.player.vel.y;
    let spiked = game.player.has("SpikeShoes");
    enemy.health -= damage * if spiked { 3 } else { 1 };
    if spiked && bleed {
        game.spawn(
            "oBlood",
            Vec2::new(game.player.pos.x, game.player.pos.y + 8.0),
        );
    }
    game.player.data.insert("fall_timer".into(), 0.0);
}

pub(super) fn stun_from_stomp(game: &Game, enemy: &mut Entity) {
    enemy.state = 98;
    enemy.timer = enemy.value("stun_time") as u32;
    enemy.vel.y = -6.0;
    enemy.vel.x += if game.player.pos.x < enemy.pos.x + 8.0 {
        1.0
    } else {
        -1.0
    };
    enemy.set_image_speed(0.5);
}

pub(super) fn push_sideways(game: &mut Game, enemy: &Entity) {
    game.player.invincible = 30;
    game.player.data.insert("blink".into(), 30.0);
    game.player.vel.x = if game.player.pos.x < enemy.pos.x {
        -6.0
    } else {
        6.0
    };
}

pub(super) fn knock_back(game: &mut Game, enemy: &Entity) {
    push_sideways(game, enemy);
    if game.player.pos.y < enemy.pos.y {
        game.player.vel.y = -6.0;
    }
}

pub(super) fn throw_blocked(game: &Game, enemy: &Entity) -> bool {
    game.world.solid_point_active(
        Vec2::new(enemy.pos.x + 8.0, enemy.pos.y - 4.0),
        CollisionPrecision::BoundingBox,
        None,
    )
}

pub(super) fn throw_player(game: &mut Game, enemy: &mut Entity) {
    enemy.state = 3;
    enemy.facing = if game.player.pos.x > enemy.pos.x + 8.0 {
        1
    } else {
        -1
    };
    enemy.vel.x = 0.0;
    game.player.pos = Vec2::new(
        enemy.pos.x + if enemy.facing > 0 { 0.0 } else { 16.0 },
        enemy.pos.y,
    );
    game.player.previous_pos = game.player.pos;
    game.player.vel = Vec2::new(6.0 * f64::from(enemy.facing), -6.0);
    crate::player::enter_stunned(game);
    game.player.data.insert("bounced".into(), 0.0);
}

pub(super) fn is_machete(attack: &Entity) -> bool {
    attack.text.get("type").map_or_else(
        || crate::catalog::is_any_a(&attack.object, &["oSlash", "oMachetePre"]),
        |kind| kind == "Machete",
    )
}

/// Native Create defaults for directly authored hitboxes without damage.
pub(super) fn melee_damage(attack: &Entity) -> i32 {
    attack.data.get("damage").copied().unwrap_or_else(|| {
        if crate::catalog::is_any_a(
            &attack.object,
            &["oSlash", "oMachetePre", "oMattockHit", "oMattockPre"],
        ) {
            2.0
        } else {
            1.0
        }
    }) as i32
}
