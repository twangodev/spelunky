//! Piranha and Jaws swimming, targeting, and animation callbacks.
use super::super::{center, create_blood, destroyed, move_body, player_alive, record_death};
use super::{collision_offset, countdown, water};
use crate::{CollisionPrecision, Entity, Game, Vec2, World};

const IDLE: i32 = 0;
const ATTACK: i32 = 1;
const PAUSE: i32 = 2;
const HUNT_NPC: i32 = 3;
const TURN: i32 = 3;

fn player_swimming(game: &Game) -> bool {
    player_alive(game) && game.player.data.get("swimming").copied().unwrap_or(0.0) != 0.0
}

fn open_water(world: &World, point: Vec2) -> bool {
    water(world, point) && !world.solid_point_active(point, CollisionPrecision::BoundingBox, None)
}

pub(super) fn piranha(game: &mut Game, e: &mut Entity) {
    if e.health <= 0 {
        create_blood(game, e, Vec2::new(e.pos.x + 4.0, e.pos.y + 4.0), 3);
        record_death(game, e);
        e.alive = false;
        // The source retires this receiver, then executes the independent
        // swimming, bubble, and dry FishBone tail of its current Step.
        destroyed(game, e);
    }
    // All Piranha states pass displacement directly to moveTo; they never
    // assign xVel/yVel. Preserve velocity supplied by external collisions.
    let stored_velocity = e.vel;
    let target_swimming = player_swimming(game);
    let near = center(e).distance(game.player.pos) < 90.0;
    match e.state {
        IDLE => {
            e.vel = Vec2::new(e.facing as f64, 0.0);
            let probe = Vec2::new(e.pos.x + if e.facing > 0 { 10.0 } else { -2.0 }, e.pos.y);
            if open_water(&game.world, probe) {
                move_body(&game.world, e, 0.0);
            } else {
                e.facing *= -1;
                e.vel = Vec2::default();
            }
            if target_swimming && near {
                e.state = ATTACK;
            }
            // Source independently checks an NPC after selecting the player;
            // a swimming NPC therefore takes priority over a nearby player.
            if let Some(target) = nearest_swimmer(game, e.pos) {
                e.state = HUNT_NPC;
                e.data.insert("fish_target".into(), target as f64);
            }
        }
        ATTACK => {
            if target_swimming && near {
                let target = game.player.pos;
                aim_piranha(game, e, target);
                swim_move(&game.world, e);
            } else {
                e.state = PAUSE;
                e.timer = 20 + game.rng.range(21);
            }
        }
        PAUSE => {
            e.data.insert("can_bite".into(), 1.0);
            e.vel = Vec2::default();
            if e.timer > 0 {
                e.timer -= 1;
            } else {
                e.state = IDLE;
                e.facing = if game.rng.range(2) == 0 { 1 } else { -1 };
            }
        }
        HUNT_NPC => {
            // instance_nearest is evaluated afresh every tick in the source.
            let target = nearest_swimmer(game, e.pos)
                .and_then(|id| game.world.entity(id))
                .map(|t| (t.id, Vec2::new(t.pos.x + 8.0, t.pos.y + 8.0)));
            if let Some((id, pos)) = target {
                e.data.insert("fish_target".into(), id as f64);
                aim_piranha(game, e, pos);
                if !swim_move(&game.world, e) {
                    e.state = PAUSE;
                    e.timer = 20 + game.rng.range(21);
                }
                if center(e).distance(pos) < 4.0 {
                    let bite = e.value("can_bite") != 0.0;
                    if let Some(target) = game.world.entity_mut(id) {
                        target.state = 2;
                        if bite {
                            target.health -= 1;
                        }
                    }
                    if bite {
                        e.data.insert("can_bite".into(), 0.0);
                        e.alarms[0] = 10;
                        create_blood(game, e, Vec2::new(e.pos.x + 4.0, e.pos.y + 4.0), 1);
                    }
                }
            } else {
                e.state = PAUSE;
                e.timer = 20 + game.rng.range(21);
            }
        }
        _ => {
            e.state = IDLE;
        }
    }
    let sprite = if e.facing < 0 {
        "sPiranhaLeft"
    } else {
        "sPiranhaRight"
    };
    e.set_sprite(sprite);
    bubbles(game, e);
    if !water(&game.world, Vec2::new(e.pos.x + 4.0, e.pos.y + 4.0)) {
        game.spawn("oFishBone", e.pos);
        e.alive = false;
        destroyed(game, e);
    }
    e.vel = stored_velocity;
}

pub(super) fn aim_piranha(game: &mut Game, e: &mut Entity, target: Vec2) {
    // GameMaker angles increase toward the top of the screen. Keep the
    // source's ordered jitter draws, then choose artwork from the final dir.
    let direction = crate::world_events::psychic_direction(center(e), target)
        + f64::from(game.rng.range(2))
        - f64::from(game.rng.range(2));
    let (sin, cos) = direction.to_radians().sin_cos();
    e.vel = Vec2::new(cos, -sin);
    e.facing = if direction > 90.0 && direction < 270.0 {
        -1
    } else {
        1
    };
}

pub(super) fn nearest_swimmer(game: &Game, pos: Vec2) -> Option<u64> {
    // Classic checks each family in this order, rather than choosing globally.
    for family in ["oCaveman", "oShopkeeper", "oHawkman", "oYeti"] {
        // instance_nearest follows the active native family array, not the
        // current storage vector. Preserve that tie-break even after an
        // activation/compaction has reordered World.entities. Newborns that
        // have not entered the array yet append in their source birth order.
        let instances = crate::dispatcher::descendant_instances(game, family);
        let mut known = std::collections::HashSet::with_capacity(instances.len());
        let mut candidates: Vec<_> = instances
            .into_iter()
            .filter_map(|instance| match instance {
                crate::dispatcher::Instance::Entity(id) => {
                    known.insert(id);
                    game.world.entity(id)
                }
                _ => None,
            })
            .filter(|target| target.engine_active && crate::catalog::is_a(&target.object, family))
            .collect();
        let mut newborns: Vec<_> = game
            .world
            .entities
            .iter()
            .filter(|target| {
                target.alive
                    && target.engine_active
                    && !known.contains(&target.id)
                    && crate::catalog::is_a(&target.object, family)
            })
            .collect();
        newborns.sort_by_key(|target| target.creation_serial);
        candidates.extend(newborns);
        let target = candidates
            .into_iter()
            .min_by(|a, b| a.pos.distance(pos).total_cmp(&b.pos.distance(pos)));
        if let Some(target) = target
            && target.health > 0
        {
            return (target.value("swimming") != 0.0).then_some(target.id);
        }
    }
    None
}

fn swim_move(world: &World, e: &mut Entity) -> bool {
    let next = Vec2::new(e.pos.x + e.vel.x, e.pos.y + e.vel.y);
    if !water(world, next) {
        return false;
    }
    move_body(world, e, 0.0);
    true
}

pub(super) fn jaws(game: &mut Game, e: &mut Entity) {
    let stored_velocity = e.vel;
    // Source tests the mouth, not the middle of the 64-pixel body.
    if !water(&game.world, Vec2::new(e.pos.x + 8.0, e.pos.y + 16.0)) {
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
    let turn_before = matches!(e.sprite.as_str(), "sJawsTurnL" | "sJawsTurnR");
    match e.state {
        IDLE => {
            let moving_right = e.value("dir") == 0.0;
            let probe = Vec2::new(
                e.pos.x + if moving_right { 18.0 } else { -2.0 },
                e.pos.y + 16.0,
            );
            if open_water(&game.world, probe) {
                e.vel = Vec2::new(if moving_right { 2.0 } else { -2.0 }, 0.0);
                move_body(&game.world, e, 0.0);
            } else {
                let free = if moving_right {
                    crate::Rect::new(e.pos.x - 32.0, e.pos.y, 32.0, 32.0)
                } else {
                    crate::Rect::new(e.pos.x + 16.0, e.pos.y, 32.0, 32.0)
                };
                if !game.world.collides_except(free, e.id) {
                    begin_jaws_turn(e, moving_right);
                }
            }
            if !collision_offset(&game.world, e, 0.0, 2.0) {
                e.pos.y += 1.0;
            }
            // The source deliberately overwrites TURN here. Animation end is
            // independent of the state and still finishes the turn later.
            if swimming {
                e.state = ATTACK;
            }
        }
        ATTACK => {
            if !swimming {
                e.state = IDLE;
                snap_jaws_direction(e);
            } else if turn_before {
                // Turn sprites suppress re-aiming; source dir is the direction
                // established when the turn began and remains independent of
                // the sprite/facing bookkeeping.
                let radians = e.value("dir").to_radians();
                let direction = Vec2::new(radians.cos(), -radians.sin());
                let probe = Vec2::new(e.pos.x + direction.x, e.pos.y + direction.y);
                if open_water(&game.world, probe) {
                    e.vel = Vec2::new(direction.x * 3.0, direction.y * 3.0);
                    move_body(&game.world, e, 0.0);
                }
            } else {
                let wants_left = game.player.pos.x < e.pos.x + 8.0;
                let can_turn = if wants_left {
                    !game.world.collides_except(
                        crate::Rect::new(e.pos.x - 32.0, e.pos.y, 32.0, 32.0),
                        e.id,
                    )
                } else {
                    !game.world.solid_point_active(
                        Vec2::new(e.pos.x - 2.0, e.pos.y + 16.0),
                        CollisionPrecision::BoundingBox,
                        None,
                    )
                };
                if wants_left != (e.facing < 0) && can_turn {
                    begin_jaws_turn(e, wants_left);
                } else {
                    let origin = Vec2::new(e.pos.x + 8.0, e.pos.y + 16.0);
                    let target = Vec2::new(game.player.pos.x, game.player.pos.y - 8.0);
                    let dist = origin.distance(target);
                    // GameMaker point_direction returns 0 when both points
                    // coincide, so its cos/sin movement still probes one
                    // pixel right and advances three pixels if that point is
                    // clear water. The normalized Rust vector needs this
                    // explicit zero-length direction.
                    let dir = if dist == 0.0 {
                        Vec2::new(1.0, 0.0)
                    } else {
                        Vec2::new((target.x - origin.x) / dist, (target.y - origin.y) / dist)
                    };
                    e.data.insert(
                        "dir".into(),
                        (-dir.y).atan2(dir.x).to_degrees().rem_euclid(360.0),
                    );
                    let probe = Vec2::new(e.pos.x + dir.x, e.pos.y + dir.y);
                    if open_water(&game.world, probe) {
                        e.vel = Vec2::new(dir.x * 3.0, dir.y * 3.0);
                        move_body(&game.world, e, 0.0);
                    }
                }
            }
        }
        PAUSE => {
            if e.timer > 0 {
                e.timer -= 1;
            } else {
                e.state = IDLE;
                snap_jaws_direction(e);
            }
        }
        TURN => {}
        _ => {
            e.state = IDLE;
        }
    }
    // Source uses temporary moveTo arguments without assigning custom velocities.
    e.vel = stored_velocity;
    let turning = matches!(e.sprite.as_str(), "sJawsTurnL" | "sJawsTurnR");
    let sprite = match (turning, e.facing < 0) {
        (true, true) => "sJawsTurnL",
        (true, false) => "sJawsTurnR",
        (false, true) => "sJawsLeft",
        (false, false) => "sJawsRight",
    };
    e.set_sprite(sprite);
    // Turning sprites retain the previous collision rectangle in GameMaker.
    if !turning {
        jaws_bounds(e);
    }
    bubbles(game, e);
}

fn begin_jaws_turn(e: &mut Entity, turn_left: bool) {
    e.state = TURN;
    e.facing = if turn_left { -1 } else { 1 };
    e.data
        .insert("dir".into(), if turn_left { 180.0 } else { 0.0 });
    e.vel = Vec2::default();
    e.animation = 0.0;
    let sprite = if turn_left {
        "sJawsTurnL"
    } else {
        "sJawsTurnR"
    };
    e.set_sprite(sprite);
    if turn_left {
        e.pos.x -= 48.0;
        e.previous_pos = e.pos;
    }
}

fn snap_jaws_direction(e: &mut Entity) {
    let dir = e.value("dir");
    e.data.insert(
        "dir".into(),
        if dir > 90.0 && dir < 270.0 {
            180.0
        } else {
            0.0
        },
    );
}

fn jaws_bounds(e: &mut Entity) {
    let [left, right] = if e.facing < 0 {
        [0.0, 64.0]
    } else {
        [-48.0, 16.0]
    };
    for (key, value) in [
        ("collision_left", left),
        ("collision_right", right),
        ("collision_top", 0.0),
        ("collision_bottom", 32.0),
    ] {
        e.data.insert(key.into(), value);
    }
}

pub(super) fn bubbles(game: &mut Game, e: &mut Entity) {
    if e.value("bubble_timer") > 0.0 {
        countdown(e, "bubble_timer");
    } else {
        let pos = if e.object == "oJaws" {
            Vec2::new(e.pos.x, e.pos.y + 16.0)
        } else {
            e.pos
        };
        crate::world_events::spawn_effect(game, "oBubble", pos);
        e.data.insert(
            "bubble_timer".into(),
            if e.object == "oPiranha" {
                30.0 + game.rng.range(21) as f64
            } else {
                40.0
            },
        );
    }
}

/// Original Alarm 0 is an engine event, independently of Piranha's Step.
pub(super) fn alarm(_game: &mut Game, e: &mut Entity, index: u8) {
    if e.object == "oPiranha" && index == 0 {
        e.data.insert("can_bite".into(), 1.0);
    }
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
    let blood = Vec2::new(
        e.pos.x + 22.0 + f64::from(game.rng.range(5)),
        e.pos.y + 14.0 + f64::from(game.rng.range(5)),
    );
    create_blood(game, e, blood, 4);
    // Original Step executes all four Bone Create events before drawing
    // any crate launch velocity. Their random draws are synchronous.
    for _ in 0..4 {
        let bone = Vec2::new(
            e.pos.x + 22.0 + game.rng.range(5) as f64,
            e.pos.y + 14.0 + game.rng.range(7) as f64,
        );
        crate::world_events::spawn_detritus(game, "oBone", bone);
    }
    for _ in 0..4 {
        let id = game.spawn("oCrate", Vec2::new(e.pos.x + 16.0, e.pos.y + 16.0));
        let velocity = Vec2::new(
            game.rng.range(4) as f64 - game.rng.range(4) as f64,
            -(1.0 + game.rng.range(2) as f64),
        );
        if let Some(item) = game.world.entity_mut(id) {
            item.vel = velocity;
        }
    }
}
