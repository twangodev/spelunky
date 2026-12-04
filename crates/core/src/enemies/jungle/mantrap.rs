//! ManTrap movement, eating, and its own collision callbacks.
use super::super::{
    BodyContacts, body_overlaps_solid, center, create_blood, finish_actor_destroy, inherited,
    init_entity, move_body, player_alive, record_death, set_counts_as_kill, settle_body,
};
use super::{collision_offset, ground};
use crate::dispatcher::Instance;
use crate::{CollisionPrecision, Entity, Game, Vec2};

const IDLE: i32 = 0;
const WALK: i32 = 1;
const SLEEPY: i32 = 96;
const EATING: i32 = 97;
const STUNNED: i32 = 98;

pub(super) fn animation_end(e: &mut Entity, sprite: &str) {
    if e.state == EATING {
        e.set_sprite("sManTrapSleepL");
        e.state = SLEEPY;
    } else if sprite == "sManTrapSleepL" {
        e.set_sprite("sManTrapStunL");
        e.state = STUNNED;
        e.timer = (e.value("stun_time") * 2.0) as u32;
    }
}

fn die(game: &mut Game, e: &mut Entity) {
    record_death(game, e);
    mantrap_leaf_burst(game, e);
    create_blood(game, e, Vec2::new(e.pos.x + 8.0, e.pos.y + 8.0), 1);
    if e.value("ate_shopkeeper") != 0.0 {
        release_shopkeeper(game, e);
    }
    e.alive = false;
}

fn mantrap_leaf_burst(game: &mut Game, e: &Entity) {
    for _ in 0..3 {
        let pos = Vec2::new(
            e.pos.x + f64::from(game.rng.range(17)),
            e.pos.y - 8.0 + f64::from(game.rng.range(17)),
        );
        crate::world_events::spawn_effect(game, "oLeaf", pos);
    }
}

fn release_shopkeeper(game: &mut Game, e: &Entity) {
    let pos = e.pos;
    let id = game.spawn("oShopkeeper", pos);
    if let Some(shopkeeper) = game.world.entity_mut(id) {
        init_entity(shopkeeper);
        shopkeeper.state = 2;
        shopkeeper.data.insert("has_gun".into(), 0.0);
    }
    mantrap_leaf_burst(game, e);
    create_blood(game, e, Vec2::new(pos.x + 8.0, pos.y + 8.0), 1);
    game.sound("sndSmallExplode", pos);
}

pub(super) fn step(game: &mut Game, e: &mut Entity) {
    let gravity = if e.value("swimming") > 0.0 { 0.2 } else { 0.6 };
    let incoming_y = if e.held { 0.0 } else { e.vel.y };
    if e.held {
        e.vel = Vec2::default();
    } else {
        move_body(&game.world, e, gravity);
    }
    // moveTo does not clear source yVel at a collision. Preserve the incoming
    // speed for scrCheckCollisions' stunned-body bounce.
    e.vel.y = if e.held {
        0.0
    } else {
        (incoming_y + gravity).min(10.0)
    };
    if e.health <= 0 {
        // instance_destroy marks this receiver; the current GML event continues.
        die(game, e);
    }
    let left = collision_offset(&game.world, e, -1.0, 0.0);
    let right = collision_offset(&game.world, e, 1.0, 0.0);
    let top = collision_offset(&game.world, e, 0.0, -1.0);
    let grounded = ground(&game.world, e);
    if grounded && e.state != STUNNED {
        e.vel.y = 0.0;
    }
    match e.state {
        IDLE => {
            if e.timer > 0 {
                e.timer -= 1;
            }
            if e.timer == 0 {
                e.state = WALK;
                e.facing = if game.rng.chance(1, 2) { -1 } else { 1 };
            }
        }
        WALK => {
            if left || right {
                e.facing *= -1;
            }
            // Classic's registered collision_point handler at 0x55C044
            // compares both flags with 0.5, so the source -1,-1 probes use
            // bbox masks and do not exclude the calling instance.
            let left_top =
                inherited::point(&game.world, Vec2::new(e.pos.x - 1.0, e.pos.y), "oSolid");
            let left_floor = inherited::point(
                &game.world,
                Vec2::new(e.pos.x - 1.0, e.pos.y + 16.0),
                "oSolid",
            );
            let right_top =
                inherited::point(&game.world, Vec2::new(e.pos.x + 16.0, e.pos.y), "oSolid");
            let right_floor = inherited::point(
                &game.world,
                Vec2::new(e.pos.x + 16.0, e.pos.y + 16.0),
                "oSolid",
            );
            if e.facing < 0 && !left_top && !left_floor {
                e.facing = 1;
            } else if e.facing > 0 && !right_top && !right_floor {
                e.facing = -1;
            }
            if (!left_floor || left_top) && (!right_floor || right_top) {
                e.facing = if left_top { 1 } else { -1 };
                e.vel.x = 0.0;
            } else {
                e.vel.x = e.facing as f64;
            }
            if game.rng.chance(1, 100) {
                e.state = IDLE;
                e.timer = 20 + game.rng.range(31);
                e.vel.x = 0.0;
            }
        }
        EATING | SLEEPY => {
            e.vel.x = 0.0;
        }
        STUNNED => {
            e.set_sprite("sManTrapStunL");
            if grounded && e.value("bounced") == 0.0 {
                e.data.insert("bounced".into(), 1.0);
                create_blood(game, e, Vec2::new(e.pos.x + 8.0, e.pos.y + 8.0), 1);
            }
            if grounded || e.held {
                if e.timer > 0 {
                    e.timer -= 1;
                } else if e.value("ate_shopkeeper") != 0.0 {
                    release_shopkeeper(game, e);
                    e.alive = false;
                } else if e.health > 0 {
                    e.state = IDLE;
                    e.timer = 20 + game.rng.range(31);
                    if e.held {
                        if game.world.solid_point_active(
                            Vec2::new(e.pos.x + 16.0, e.pos.y + 8.0),
                            CollisionPrecision::BoundingBox,
                            None,
                        ) {
                            e.pos.x = game.player.pos.x - 12.0;
                        } else if game.world.solid_point_active(
                            Vec2::new(e.pos.x, e.pos.y + 8.0),
                            CollisionPrecision::BoundingBox,
                            None,
                        ) {
                            e.pos.x = game.player.pos.x - 4.0;
                        }
                        e.pos.y = game.player.pos.y - 8.0;
                    }
                    e.held = false;
                    if game.player.held == Some(e.id) {
                        game.player.held = None;
                        game.player.pickup_item_type.clear();
                    }
                }
            }
        }
        _ => {}
    }
    if e.state >= STUNNED {
        let impact_y = e.vel.y;
        settle_body(
            e,
            BodyContacts {
                left,
                right,
                top,
                bottom: grounded,
            },
            impact_y,
        );
    }
    if grounded {
        if e.vel.x.abs() < 0.1 {
            e.vel.x = 0.0;
        } else {
            e.vel.x *= 0.3;
        }
    }
    if body_overlaps_solid(&game.world, e) {
        e.pos.y -= 2.0;
    }
    if e.state == EATING && e.animation == 8.0 {
        create_blood(game, e, Vec2::new(e.pos.x + 8.0, e.pos.y), 1);
    }
    // GML evaluates the tail roll even when status or the real image phase
    // excludes a Bone. Blood Create above must consume its RNG first.
    let spit_bone = game.rng.range(8) == 0;
    if e.state == SLEEPY && e.animation == 6.0 && spit_bone {
        let pos = Vec2::new(
            e.pos.x + if e.facing < 0 { 2.0 } else { 14.0 },
            e.pos.y + 4.0,
        );
        let bone = crate::world_events::spawn_detritus(game, "oBone", pos);
        if let Some(bone) = game.world.entity_mut(bone) {
            bone.vel.x = if e.facing < 0 { -2.0 } else { 2.0 };
        }
    }
    if e.state < SLEEPY {
        e.set_sprite("sManTrapLeft");
    }
}

// Both local Whip events replace Enemy's handler, including its invincibility
// guard. Machete's two canonical children finish Create with type="Machete".
fn mantrap_whip_collision(game: &mut Game, e: &mut Entity, attack: &Entity) {
    if e.state == STUNNED {
        return;
    }
    let machete = attack.text.get("type").map_or_else(
        || {
            crate::catalog::is_a(&attack.object, "oSlash")
                || crate::catalog::is_a(&attack.object, "oMachetePre")
        },
        |kind| kind == "Machete",
    );
    let damage = attack.value("damage") as i32;
    e.health -= damage * if machete { 2 } else { 1 };
    set_counts_as_kill(e, true);
    e.state = STUNNED;
    e.timer = e.value("stun_time") as u32;
    e.vel.y = -3.0;
    e.vel.x = if attack.pos.x < e.pos.x + 8.0 {
        2.0
    } else {
        -2.0
    };
    e.set_image_speed(0.5);
    let pos = Vec2::new(
        e.pos.x + f64::from(game.rng.range(17)),
        e.pos.y - 8.0 + f64::from(game.rng.range(17)),
    );
    game.spawn("oLeaf", pos);
    game.sound("sndHit", e.pos);
}

pub(super) fn collision(game: &mut Game, e: &mut Entity, other: Instance) -> bool {
    if other == Instance::Player {
        if !e.alive || (game.player.pos.x - (e.pos.x + 8.0)).abs() > 8.0 {
            return true;
        }
        let stomp = (game.player.has("SpikeShoes") || e.state == EATING)
            && player_alive(game)
            && if game.generation_revision == crate::GenerationRevision::SourceClassicV2 {
                !game.player.is_stunned()
            } else {
                game.player.stun == 0
            }
            && crate::player::source_airborne(game)
            && game.player.pos.y < e.pos.y + 5.0
            && game.player.data.get("swimming").copied().unwrap_or(0.0) == 0.0;
        if stomp {
            let shoes = game.player.has("SpikeShoes");
            let falls = game.player.data.get("fall_timer").copied().unwrap_or(0.0);
            let damage = (falls / 16.0).floor() as i32 + 1;
            game.player.vel.y = -6.0 - 0.2 * game.player.vel.y;
            game.player.data.insert("fall_timer".into(), 0.0);
            e.health -= damage * if shoes { 3 } else { 1 };
            if shoes && e.value("bloodless") == 0.0 {
                crate::world_events::spawn_detritus(
                    game,
                    "oBlood",
                    Vec2::new(game.player.pos.x, game.player.pos.y + 8.0),
                );
            }
            e.data.insert("counts_as_kill".into(), 1.0);
            e.data.insert("environmental_death".into(), 0.0);
            e.state = STUNNED;
            e.timer = e.value("stun_time") as u32;
            e.vel.y = -6.0;
            e.vel.x += if game.player.pos.x < e.pos.x + 8.0 {
                1.0
            } else {
                -1.0
            };
            e.data.insert("animation_speed".into(), 0.5);
            game.sound("sndHit", e.pos);
        } else if !game.player.cheat_invulnerable
            && game.player.data.get("hidden").copied().unwrap_or(0.0) == 0.0
            && game.player.invincible == 0
            && !matches!(e.state, EATING | STUNNED)
        {
            let sprite = if game.flags.contains("character_damsel") {
                "sManTrapEatDamselL"
            } else if game.flags.contains("character_tunnelman") {
                "sManTrapEatTunnelL"
            } else {
                "sManTrapEatL"
            };
            eat(e, sprite, game.player.pos.x);
            game.player.health = -99.0;
            game.player.invincible = 9999;
            game.player.data.insert("hidden".into(), 1.0);
            game.player.data.insert("bounced".into(), 1.0);
            game.data.insert("draw_hud".into(), 0.0);
            if crate::statistics::is_real_level(game) {
                game.lifetime_stats
                    .enemy_death(crate::statistics::EnemyDeath::ManTrap);
            }
            if let Some(id) = game.player.held.take() {
                game.player.pickup_item_type.clear();
                if e.held {
                    e.held = false;
                } else if let Some(item) = game.world.entity_mut(id) {
                    item.held = false;
                    item.vel = Vec2::new(e.facing as f64 * 2.0, -4.0);
                }
            }
            game.sound("sndDie", game.player.pos);
        }
        return true;
    }
    let Instance::Entity(id) = other else {
        return false;
    };
    let Some(victim) = game.world.entity(id) else {
        return false;
    };
    if crate::catalog::is_a(&victim.object, "oWhip")
        || crate::catalog::is_a(&victim.object, "oWhipPre")
    {
        let attack = victim.clone();
        mantrap_whip_collision(game, e, &attack);
        return true;
    }
    let (family, sprite) = if crate::catalog::is_a(&victim.object, "oCaveman") {
        ("oCaveman", "sManTrapEatCavemanL")
    } else if crate::catalog::is_a(&victim.object, "oDamsel") {
        ("oDamsel", "sManTrapEatDamselL")
    } else if crate::catalog::is_a(&victim.object, "oShopkeeper") {
        ("oShopkeeper", "sManTrapEatShopkeeperL")
    } else {
        return false;
    };
    if !e.alive || matches!(e.state, EATING | STUNNED) {
        return true;
    }
    let (pos, velocity_x, health, held, has_gun) = (
        victim.pos,
        victim.vel.x,
        victim.health,
        victim.held,
        victim.data.get("has_gun").copied().unwrap_or(1.0) != 0.0,
    );
    eat(e, sprite, pos.x);
    e.facing = if pos.x > e.pos.x { 1 } else { -1 };
    if family == "oShopkeeper" {
        if health > 0 {
            e.data.insert("ate_shopkeeper".into(), 1.0);
        }
        if has_gun {
            let gun = game.spawn("oShotgun", Vec2::new(pos.x + 8.0, pos.y + 8.0));
            let vertical = f64::from(4 + game.rng.range(3));
            let horizontal =
                f64::from(4 + game.rng.range(3)) * if velocity_x < 0.0 { -1.0 } else { 1.0 };
            if let Some(gun) = game.world.entity_mut(gun) {
                gun.vel = Vec2::new(horizontal, vertical);
                gun.data.insert("cost".into(), 0.0);
                gun.data.insert("forSale".into(), 0.0);
                gun.data.insert("for_sale".into(), 0.0);
                gun.data
                    .insert("released_by_enemy_tick".into(), game.tick as f64);
            }
        }
    }
    if family == "oDamsel" && held {
        game.player.held = None;
        game.player.pickup_item_type.clear();
    }
    if let Some(victim) = game.world.entity_mut(id) {
        victim.alive = false;
        if family == "oShopkeeper" {
            victim.data.insert("has_gun".into(), 0.0);
        }
    }
    // `instance_destroy()` in the source collision runs Destroy immediately.
    // In particular, a Damsel clears an attached bomb before its later End Step.
    finish_actor_destroy(game, id);
    true
}

fn eat(e: &mut Entity, sprite: &str, x: f64) {
    e.state = EATING;
    e.vel.x = 0.0;
    e.facing = if x > center(e).x { 1 } else { -1 };
    e.set_sprite(sprite);
}
