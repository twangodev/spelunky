//! Piranha and Jaws swimming, targeting, and animation callbacks.
use super::super::{center, create_blood, destroyed, motion, record_death};
use super::{Edge, countdown, water};
use crate::dispatcher::Instance;
use crate::{Entity, Game, Vec2, World};

const IDLE: i32 = 0;
const ATTACK: i32 = 1;
const PAUSE: i32 = 2;
const HUNT_NPC: i32 = 3;
const TURN: i32 = 3;

fn player_swimming(game: &Game) -> bool {
    !game.player_is_dead() && game.player.value("swimming") != 0.0
}

fn open_water(world: &World, point: Vec2) -> bool {
    water(world, point) && !world.active_solid_at(point)
}

pub(super) fn piranha(game: &mut Game, e: &mut Entity) {
    if e.health <= 0 {
        create_blood(game, e, e.pos.offset(4.0, 4.0), 3);
        record_death(game, e);
        e.alive = false;
        // The source retires this receiver, then executes the independent
        // swimming, bubble, and dry FishBone tail of its current Step.
        destroyed(game, e);
    }
    // All Piranha states pass displacement directly to moveTo; they never
    // assign xVel/yVel. Preserve velocity supplied by external collisions.
    let stored_velocity = e.vel;
    let hunting_player = player_swimming(game) && center(e).distance(game.player.pos) < 90.0;
    match e.state {
        IDLE => {
            e.vel = Vec2::new(e.facing as f64, 0.0);
            let probe = Vec2::new(e.pos.x + if e.facing > 0 { 10.0 } else { -2.0 }, e.pos.y);
            if open_water(&game.world, probe) {
                motion::move_to(&game.world, e, Entity::bounds);
            } else {
                e.facing *= -1;
                e.vel = Vec2::default();
            }
            if hunting_player {
                e.state = ATTACK;
            }
            // Source independently checks an NPC after selecting the player;
            // a swimming NPC therefore takes priority over a nearby player.
            if let Some(target) = nearest_swimmer(game, e.pos) {
                e.state = HUNT_NPC;
                e.set_value("fish_target", target as f64);
            }
        }
        ATTACK if hunting_player => {
            pursue_swimmer(game, e, game.player.pos);
        }
        ATTACK => pause_piranha(game, e),
        PAUSE => {
            e.set_value("can_bite", 1.0);
            e.vel = Vec2::default();
            if motion::tick_delay(&mut e.timer) {
                e.state = IDLE;
                e.facing = if game.rng.range(2) == 0 { 1 } else { -1 };
            }
        }
        HUNT_NPC => hunt_swimmer(game, e),
        _ => e.state = IDLE,
    }
    e.set_sprite(if e.facing < 0 {
        "sPiranhaLeft"
    } else {
        "sPiranhaRight"
    });
    bubbles(game, e);
    if !water(&game.world, e.pos.offset(4.0, 4.0)) {
        game.spawn("oFishBone", e.pos);
        e.alive = false;
        destroyed(game, e);
    }
    e.vel = stored_velocity;
}

fn hunt_swimmer(game: &mut Game, e: &mut Entity) {
    let Some(target) = nearest_swimmer(game, e.pos).and_then(|id| game.world.entity(id)) else {
        return pause_piranha(game, e);
    };
    let (id, pos) = (target.id, target.pos.offset(8.0, 8.0));
    e.set_value("fish_target", id as f64);
    if !pursue_swimmer(game, e, pos) {
        pause_piranha(game, e);
    }
    if center(e).distance(pos) < 4.0
        && let Some(target) = game.world.entity_mut(id)
    {
        target.state = 2;
        if e.value("can_bite") != 0.0 {
            target.health -= 1;
            e.set_value("can_bite", 0.0);
            e.alarms[0] = 10;
            create_blood(game, e, e.pos.offset(4.0, 4.0), 1);
        }
    }
}

fn pause_piranha(game: &mut Game, e: &mut Entity) {
    e.state = PAUSE;
    e.timer = 20 + game.rng.range(21);
}

pub(super) fn aim_piranha(game: &mut Game, e: &mut Entity, target: Vec2) {
    let heading = crate::world_events::psychic_direction(center(e), target);
    let direction = game.rng.scatter_axis(heading, 2);
    let (sin, cos) = direction.to_radians().sin_cos();
    e.vel = Vec2::new(cos, -sin);
    e.facing = if faces_left(direction) { -1 } else { 1 };
}

fn faces_left(direction: f64) -> bool {
    direction > 90.0 && direction < 270.0
}

pub(super) fn nearest_swimmer(game: &Game, pos: Vec2) -> Option<u64> {
    let families = ["oCaveman", "oShopkeeper", "oHawkman", "oYeti"];
    let registered = crate::dispatcher::descendant_families(game, families);
    for (family, registered) in families.into_iter().zip(registered) {
        // Equal distances favor registered family order, then newborns in birth order.
        let known: rustc_hash::FxHashSet<_> = registered.iter().copied().collect();
        let mut newborns: Vec<_> = game
            .world
            .active_family_entities(family, None)
            .filter(|target| !known.contains(&Instance::Entity(target.id)))
            .collect();
        newborns.sort_by_key(|target| target.creation_serial);
        let target = registered
            .into_iter()
            .filter_map(|instance| instance.live_entity(&game.world))
            .filter(|target| target.is_active_member_of(family))
            .chain(newborns)
            .min_by(|a, b| a.pos.distance(pos).total_cmp(&b.pos.distance(pos)));
        if let Some(target) = target
            && target.health > 0
        {
            return (target.value("swimming") != 0.0).then_some(target.id);
        }
    }
    None
}

fn pursue_swimmer(game: &mut Game, e: &mut Entity, target: Vec2) -> bool {
    aim_piranha(game, e, target);
    if !water(&game.world, e.pos + e.vel) {
        return false;
    }
    motion::move_to(&game.world, e, Entity::bounds);
    true
}

pub(super) fn jaws(game: &mut Game, e: &mut Entity) {
    let stored_velocity = e.vel;
    // Source tests the mouth, not the middle of the 64-pixel body.
    if !water(&game.world, e.pos.offset(8.0, 16.0)) {
        e.health -= 1;
    }
    if e.health <= 0 {
        record_death(game, e);
        jaws_loot(game, e);
        e.alive = false;
        // Mouth drying precedes the sole death block. Loot and immediate
        // Enemy Destroy finish before the remaining state/bubble statements.
        destroyed(game, e);
    }
    let swimming = player_swimming(game);
    match e.state {
        IDLE => {
            let moving_right = e.value("dir") == 0.0;
            let probe = e.pos.offset(if moving_right { 18.0 } else { -2.0 }, 16.0);
            if open_water(&game.world, probe) {
                e.vel = Vec2::new(if moving_right { 2.0 } else { -2.0 }, 0.0);
                motion::move_to(&game.world, e, Entity::bounds);
            } else {
                let turn_x = if moving_right {
                    e.pos.x - 32.0
                } else {
                    e.pos.x + 16.0
                };
                let free = crate::Rect::new(turn_x, e.pos.y, 32.0, 32.0);
                if !game.world.collides_except(free, e.id) {
                    begin_jaws_turn(e, moving_right);
                }
            }
            if !Edge::Bottom(2.0).blocked(&game.world, e) {
                e.pos.y += 1.0;
            }
            // The source deliberately overwrites TURN here. Animation end is
            // independent of the state and still finishes the turn later.
            if swimming {
                e.state = ATTACK;
            }
        }
        ATTACK if swimming => pursue_player(game, e),
        PAUSE if !motion::tick_delay(&mut e.timer) => {}
        ATTACK | PAUSE => {
            e.state = IDLE;
            let left = faces_left(e.value("dir"));
            e.set_value("dir", if left { 180.0 } else { 0.0 });
        }
        TURN => {}
        _ => e.state = IDLE,
    }
    // Source uses temporary moveTo arguments without assigning custom velocities.
    e.vel = stored_velocity;
    set_jaws_pose(e, jaws_turning(e));
    bubbles(game, e);
}

fn jaws_turning(e: &Entity) -> bool {
    matches!(e.sprite.as_str(), "sJawsTurnL" | "sJawsTurnR")
}

fn pursue_player(game: &Game, e: &mut Entity) {
    let direction = if jaws_turning(e) {
        // Turn artwork locks the stored heading even after the state changes.
        let radians = e.value("dir").to_radians();
        Vec2::new(radians.cos(), -radians.sin())
    } else {
        let mouth = e.pos.offset(8.0, 16.0);
        let wants_left = game.player.pos.x < mouth.x;
        let can_turn = if wants_left {
            !game
                .world
                .collides_except(crate::Rect::new(e.pos.x - 32.0, e.pos.y, 32.0, 32.0), e.id)
        } else {
            !game
                .world
                .active_solid_at(Vec2::new(e.pos.x - 2.0, mouth.y))
        };
        if wants_left != (e.facing < 0) && can_turn {
            return begin_jaws_turn(e, wants_left);
        }
        let target = Vec2::new(game.player.pos.x, game.player.pos.y - 8.0);
        let dist = mouth.distance(target);
        // Classic point_direction at coincident points is zero degrees.
        let dir = if dist == 0.0 {
            Vec2::new(1.0, 0.0)
        } else {
            Vec2::new((target.x - mouth.x) / dist, (target.y - mouth.y) / dist)
        };
        e.set_value("dir", (-dir.y).atan2(dir.x).to_degrees().rem_euclid(360.0));
        dir
    };
    let probe = e.pos + direction;
    if open_water(&game.world, probe) {
        e.vel = Vec2::new(direction.x * 3.0, direction.y * 3.0);
        motion::move_to(&game.world, e, Entity::bounds);
    }
}

fn begin_jaws_turn(e: &mut Entity, turn_left: bool) {
    e.state = TURN;
    e.facing = if turn_left { -1 } else { 1 };
    e.set_value("dir", if turn_left { 180.0 } else { 0.0 });
    e.vel = Vec2::default();
    e.animation = 0.0;
    set_jaws_pose(e, true);
    if turn_left {
        e.pos.x -= 48.0;
        e.previous_pos = e.pos;
    }
}

fn set_jaws_pose(e: &mut Entity, turning: bool) {
    let facing_left = e.facing < 0;
    if turning {
        // Turning sprites retain the previous collision rectangle in GameMaker.
        return e.set_sprite(if facing_left {
            "sJawsTurnL"
        } else {
            "sJawsTurnR"
        });
    }
    let (sprite, left, right) = if facing_left {
        ("sJawsLeft", 0.0, 64.0)
    } else {
        ("sJawsRight", -48.0, 16.0)
    };
    e.set_sprite(sprite);
    e.set_movement_bounds([left, 0.0, right, 32.0]);
}

pub(super) fn bubbles(game: &mut Game, e: &mut Entity) {
    if countdown(e, "bubble_timer") {
        return;
    }
    let pos = if e.object == "oJaws" {
        Vec2::new(e.pos.x, e.pos.y + 16.0)
    } else {
        e.pos
    };
    crate::world_events::spawn_effect(game, "oBubble", pos);
    let interval = if e.object == "oPiranha" {
        30 + game.rng.range(21)
    } else {
        40
    };
    e.set_value("bubble_timer", f64::from(interval));
}

pub(super) fn jaws_animation_end(e: &mut Entity, sprite: &str) {
    match sprite {
        "sJawsTurnL" => e.set_sprite("sJawsLeft"),
        "sJawsTurnR" => {
            e.set_sprite("sJawsRight");
            e.pos.x += 48.0;
            e.previous_pos = e.pos;
        }
        _ => return,
    }
    e.state = PAUSE;
    e.timer = 40;
}

fn jaws_loot(game: &mut Game, e: &Entity) {
    let origin = e.pos.offset(22.0, 14.0);
    let scatter = |rng: &mut crate::Rng, height| {
        origin.offset(f64::from(rng.range(5)), f64::from(rng.range(height)))
    };
    let blood = scatter(&mut game.rng, 5);
    create_blood(game, e, blood, 4);
    // Original Step executes all four Bone Create events before drawing
    // any crate launch velocity. Their random draws are synchronous.
    for _ in 0..4 {
        let bone = scatter(&mut game.rng, 7);
        crate::world_events::spawn_detritus(game, "oBone", bone);
    }
    for _ in 0..4 {
        let id = game.spawn("oCrate", e.pos.offset(16.0, 16.0));
        let velocity = Vec2::new(
            game.rng.scatter_axis(0.0, 4),
            -(1.0 + f64::from(game.rng.range(2))),
        );
        if let Some(item) = game.world.entity_mut(id) {
            item.vel = velocity;
        }
    }
}
