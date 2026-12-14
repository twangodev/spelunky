use crate::{Entity, Game, PlayerState, Vec2};

pub(super) fn player_alive_and_unstunned(game: &Game) -> bool {
    !game.player_is_dead()
        && match game.generation_revision {
            crate::GenerationRevision::SourceClassicV2 => !game.player.is_stunned(),
            crate::GenerationRevision::HistoricalV1 => {
                game.player.stun == 0 && game.player.state != PlayerState::Stunned
            }
        }
}

pub(super) fn airborne_above(game: &Game, ceiling: f64) -> bool {
    crate::player::source_airborne(game)
        && game.player.pos.y < ceiling
        && game.player.value("swimming") == 0.0
}

pub(crate) fn jumping_on(game: &Game, ceiling: f64) -> bool {
    !game.player_is_dead() && airborne_above(game, ceiling)
}

pub(super) enum Stomp {
    FloorGuarded,
    CeilDirect,
    AlienBoss,
    Inherited,
    Hawkman,
    TombLord,
    ManTrap,
}

pub(super) fn bounce_player(game: &mut Game) {
    game.player.vel.y = -6.0 - 0.2 * game.player.vel.y;
    game.player.set_value("fall_timer", 0.0);
}

// Classic casts before adding one except for the alien boss.
pub(super) fn stomp(game: &mut Game, enemy: &mut Entity, rule: Stomp) {
    use Stomp::*;
    let fall = game.player.value("fall_timer") / 16.0;
    let damage = match rule {
        AlienBoss => (fall.floor() + 1.0) as i32,
        CeilDirect => fall.ceil() as i32,
        _ => fall.floor() as i32 + 1,
    };
    let spiked = match rule {
        Inherited | Hawkman | TombLord => {
            ["SpikeShoes", "spike_shoes", "Spike Shoes", "oSpikeShoes"]
                .iter()
                .any(|name| game.player.has(name))
        }
        _ => game.player.has("SpikeShoes"),
    };
    enemy.health -= damage * if spiked { 3 } else { 1 };
    let wound = Vec2::new(game.player.pos.x, game.player.pos.y + 8.0);
    match rule {
        Inherited => {
            if spiked {
                super::create_blood(game, enemy, wound, 1);
            }
            if enemy.health <= 0 {
                enemy.set_value("killed_by_player", 1.0);
            }
            bounce_player(game);
        }
        Hawkman | TombLord | ManTrap => {
            bounce_player(game);
            if matches!(rule, Hawkman | TombLord) {
                super::set_counts_as_kill(enemy, true);
            }
            if matches!(rule, Hawkman | ManTrap) && spiked && enemy.value("bloodless") == 0.0 {
                crate::world_events::spawn_detritus(game, "oBlood", wound);
            }
        }
        FloorGuarded | CeilDirect | AlienBoss => {
            game.player.vel.y = -6.0 - 0.2 * game.player.vel.y;
            if spiked && (matches!(rule, CeilDirect) || enemy.value("bloodless") == 0.0) {
                game.spawn("oBlood", wound);
            }
            game.player.set_value("fall_timer", 0.0);
        }
    }
}

pub(super) fn stomp_for_credit(game: &mut Game, enemy: &mut Entity) {
    stomp(game, enemy, Stomp::FloorGuarded);
    super::set_counts_as_kill(enemy, true);
    stun_from_stomp(game, enemy);
    game.sound("sndHit", enemy.pos);
}

pub(super) fn stun_from_melee(enemy: &mut Entity, hit_from_left: bool) {
    enemy.state = 98;
    enemy.timer = enemy.value("stun_time") as u32;
    enemy.vel = Vec2::new(if hit_from_left { 2.0 } else { -2.0 }, -3.0);
    enemy.set_image_speed(0.5);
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
    game.player.set_value("blink", 30.0);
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
    game.world.active_solid_at(enemy.pos.offset(8.0, -4.0))
}

pub(super) fn throw_player(game: &mut Game, enemy: &mut Entity) {
    enemy.state = 3;
    enemy.facing = if game.player.pos.x > enemy.pos.x + 8.0 {
        1
    } else {
        -1
    };
    enemy.vel.x = 0.0;
    game.player.place_at(Vec2::new(
        enemy.pos.x + if enemy.facing > 0 { 0.0 } else { 16.0 },
        enemy.pos.y,
    ));
    game.player.vel = Vec2::new(6.0 * f64::from(enemy.facing), -6.0);
    crate::player::enter_stunned(game);
    game.player.set_value("bounced", 0.0);
}

pub(super) struct MeleeHit {
    pub x: f64,
    pub damage: i32,
    pub machete: bool,
}

pub(super) fn melee_hit(weapon: &Entity) -> Option<MeleeHit> {
    crate::catalog::is_any_a(&weapon.object, &["oWhip", "oWhipPre"]).then(|| MeleeHit {
        x: weapon.pos.x,
        damage: melee_damage(weapon),
        machete: is_machete(weapon),
    })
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
