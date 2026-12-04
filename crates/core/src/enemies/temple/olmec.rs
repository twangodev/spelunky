//! Olmec and the actors his attacks create.
use super::spawn;
use crate::dispatcher::Instance;
use crate::{Entity, Game, GameEvent, Rect, Vec2, World};

use super::super::{
    body_overlaps_solid, destroyed, inherited, motion::pixel_displacement, record_death, solid_mask,
};

// The source status codes are stored on the entity and used by replays.
const START2: i32 = -2;
const START1: i32 = -1;
const IDLE: i32 = 0;
const BOUNCE: i32 = 1;
const RECOVER: i32 = 2;
const DROWNING: i32 = 4;
const PREPARE: i32 = 5;
const SLAM: i32 = 6;
const CREATE: i32 = 7;

pub(super) fn init(e: &mut Entity) {
    match e.object.as_str() {
        "oOlmec" => {
            e.health = 1;
            e.solid = true;
            e.state = START1;
            e.timer = 0;
            e.set_sprite("sOlmecStart1");
            e.data.insert("intro_stage".into(), 0.0);
            e.data.insert("shopWall".into(), 0.0);
            e.data.insert("my_gravity".into(), 0.2);
            e.data.insert("invincible".into(), 1.0);
            e.data.insert("no_stomp".into(), 1.0);
            e.data.insert("no_whip".into(), 1.0);
        }
        "oOlmecSlam" => {
            e.alarms[0] = 1;
            e.set_sprite("sOlmecSlam");
        }
        _ => {}
    }
}

pub(super) fn create_local(rng: &mut crate::Rng, e: &mut Entity) {
    if e.object == "oOlmec" && e.value("olmec_facing_created") == 0.0 {
        // Bootstrap must preserve any producer writes after the initial draw.
        e.facing = if rng.range(2) == 0 { -1 } else { 1 };
        e.data.insert("olmec_facing_created".into(), 1.0);
    } else if e.object == "oOlmecDebris" {
        initialize_debris(rng, e);
    }
}

pub(super) fn create(game: &mut Game, e: &mut Entity) {
    match e.object.as_str() {
        "oOlmec" => {
            // Literal final Create writes. Automatic follow occurs pre-Draw,
            // after the first Level Step has observed this canonical Y400.
            game.data.insert("camera_hborder".into(), 0.0);
            game.data.insert("camera_vborder".into(), 0.0);
            game.camera.y = 400.0;
            game.view_target = crate::ViewTarget::Object("oOlmec".into());
        }
        // Slam Create keeps its invisible collision sprite and emits once.
        "oOlmecSlam" => game.sound("sndSlam", e.pos),
        "oYellowBall" => initialize_yellow_ball(&mut game.rng, e),
        _ => {}
    }
}

pub(super) fn alarm(game: &mut Game, e: &mut Entity, index: u8) {
    match (e.object.as_str(), index) {
        ("oOlmec", 1..=6) => intro_alarm(game, e, index),
        ("oOlmecSlam", 0) => e.alive = false,
        ("oYellowBall", 0) => {
            e.data.insert("invincible".into(), 0.0);
        }
        ("oYellowBall", 1) => {
            if game
                .world
                .entities
                .iter()
                .filter(|trail| {
                    trail.alive
                        && trail.engine_active
                        && crate::catalog::is_a(&trail.object, "oYellowTrail")
                })
                .count()
                < 12
            {
                crate::world_events::spawn_runtime_object(game, "oYellowTrail", e.pos);
            }
            e.alarms[1] = 4;
        }
        _ => {}
    }
}

pub(super) fn slam_solid_collision(game: &mut Game, other: Instance) {
    let origin = other.position(game);
    match other {
        Instance::Entity(id) => {
            if let Some(target) = game.world.entity_mut(id) {
                target.data.insert("cleanDeath".into(), 0.0);
            }
            remove_slam_decoration(game, origin);
            crate::items::explosives::destroy_solid_self(game, id);
        }
        Instance::Terrain(index) => {
            let x = index % game.world.width;
            let y = index / game.world.width;
            let center = Vec2::new(x as f64 * 16.0 + 8.0, y as f64 * 16.0 + 8.0);
            if let Some(metadata) = game.world.entities.iter_mut().find(|metadata| {
                metadata.alive && metadata.object == "oTerrainMetadata" && metadata.pos == center
            }) {
                metadata.data.insert("cleanDeath".into(), 0.0);
            }
            remove_slam_decoration(game, origin);
            crate::items::explosives::destroy_terrain_self(game, x, y);
        }
        _ => {}
    }
}

fn remove_slam_decoration(game: &mut Game, origin: Vec2) {
    game.dispatcher.remove_decoration_at(
        &mut game.world.entities,
        3.0,
        Vec2::new(origin.x, origin.y - 16.0),
    );
}

pub(super) fn bounds(e: &Entity) -> Rect {
    Rect::new(e.pos.x + 2.0, e.pos.y, 60.0, 64.0)
}
#[derive(Clone, Copy)]
enum Edge {
    Top,
    Left,
    Right,
    Bottom,
}
fn solid_line(world: &World, e: &Entity, first: Vec2, last: Vec2) -> bool {
    world.solid_line_except(
        Vec2::new(first.x.round_ties_even(), first.y.round_ties_even()),
        Vec2::new(last.x.round_ties_even(), last.y.round_ties_even()),
        e.id,
    )
}
fn contacts_edge(world: &World, e: &Entity, edge: Edge) -> bool {
    let (left, top, right, bottom) = (e.pos.x + 2.0, e.pos.y, e.pos.x + 62.0, e.pos.y + 64.0);
    let (first, last) = match edge {
        Edge::Top => (
            Vec2::new(left, top - 1.0),
            Vec2::new(right - 1.0, top - 1.0),
        ),
        Edge::Left => (
            Vec2::new(left - 1.0, top),
            Vec2::new(left - 1.0, bottom - 1.0),
        ),
        Edge::Right => (
            Vec2::new(right + 1.0 - 1.0, top),
            Vec2::new(right + 1.0 - 1.0, bottom - 1.0),
        ),
        Edge::Bottom => (
            Vec2::new(left, bottom + 1.0 - 1.0),
            Vec2::new(right - 1.0, bottom + 1.0 - 1.0),
        ),
    };
    solid_line(world, e, first, last)
}
fn is_grounded(world: &World, e: &Entity) -> bool {
    contacts_edge(world, e, Edge::Bottom)
}
pub(super) fn move_body(world: &World, e: &mut Entity) -> bool {
    let mut ceiling = false;
    for horizontal in [true, false] {
        let v = if horizontal { e.vel.x } else { e.vel.y };
        let n = pixel_displacement(v, e.value("simulation_tick") as u64);
        for _ in 0..n.unsigned_abs() {
            let b = bounds(e);
            let edge = if horizontal {
                Rect::new(
                    if n < 0 { b.x - 1.0 } else { b.x + b.w },
                    b.y + 5.0,
                    1.0,
                    b.h - 5.0,
                )
            } else {
                Rect::new(b.x, if n < 0 { b.y - 1.0 } else { b.y + b.h }, b.w, 1.0)
            };
            if solid_mask(world, edge, e.id) {
                if !horizontal && v < 0.0 {
                    ceiling = true;
                }
                break;
            }
            if horizontal {
                e.pos.x += f64::from(n.signum());
            } else {
                e.pos.y += f64::from(n.signum());
            }
        }
    }
    ceiling
}

fn active_family_positions(game: &Game, family: &str) -> Vec<(u64, Vec2)> {
    // A source with statement uses its current active family array. Storage
    // returns to its original order at frame end, unlike reactivated members.
    crate::dispatcher::descendant_instances(game, family)
        .into_iter()
        .filter_map(|instance| match instance {
            Instance::Entity(id) => game
                .world
                .entity(id)
                .filter(|entity| entity.engine_active)
                .map(|entity| (id, entity.pos)),
            _ => None,
        })
        .collect()
}

pub(super) fn intro_alarm(game: &mut Game, boss: &mut Entity, index: u8) {
    match index {
        1..=4 => {
            let stage = u32::from(index - 1);
            boss.data.insert("intro_stage".into(), f64::from(stage + 1));
            if stage < 3 {
                boss.set_sprite(match stage {
                    0 => "sOlmecStart2",
                    1 => "sOlmecStart3",
                    _ => "sOlmec",
                });
                for _ in 0..if stage < 2 { 6 } else { 12 } {
                    let pos = match stage {
                        0 => Vec2::new(
                            boss.pos.x + 32.0 + f64::from(game.rng.range(33)),
                            boss.pos.y + f64::from(game.rng.range(33)),
                        ),
                        1 => Vec2::new(
                            boss.pos.x + f64::from(game.rng.range(33)),
                            boss.pos.y + f64::from(game.rng.range(33)),
                        ),
                        _ => Vec2::new(
                            boss.pos.x + f64::from(game.rng.range(65)),
                            boss.pos.y + 32.0 + f64::from(game.rng.range(33)),
                        ),
                    };
                    let debris = spawn(game, "oOlmecDebris", pos);
                    // instance_create consumes the debris Create RNG before
                    // the caller writes either directional launch override.
                    let velocity = match stage {
                        0 => Vec2::new(
                            1.0 + f64::from(game.rng.range(4)),
                            -(1.0 + f64::from(game.rng.range(3))),
                        ),
                        1 => Vec2::new(
                            -(1.0 + f64::from(game.rng.range(4))),
                            -(1.0 + f64::from(game.rng.range(3))),
                        ),
                        _ => Vec2::new(
                            f64::from(game.rng.range(4)) - f64::from(game.rng.range(4)),
                            -(1.0 + f64::from(game.rng.range(3))),
                        ),
                    };
                    game.world.entity_mut(debris).unwrap().vel = velocity;
                }
                game.sound("sndThump", boss.pos);
                boss.alarms[usize::from(index + 1)] = 50;
                if stage == 0 {
                    let worshippers = active_family_positions(game, "oHawkmanWorship");
                    for (old_id, pos) in worshippers {
                        game.world.entity_mut(old_id).unwrap().alive = false;
                        let new_id = spawn(game, "oHawkman", pos);
                        let hawk = game.world.entity_mut(new_id).unwrap();
                        hawk.health = 1;
                        hawk.state = 98;
                        hawk.timer = 300;
                        hawk.vel = Vec2::new(-3.0, -5.0);
                    }
                    for (id, _) in active_family_positions(game, "oCavemanWorship") {
                        let Some(caveman) = game.world.entity_mut(id) else {
                            continue;
                        };
                        caveman.animation = 0.0;
                        caveman.data.insert("animation_speed".into(), 0.0);
                    }
                }
            } else {
                boss.state = BOUNCE;
                boss.timer = 0;
                boss.data.insert("toggle".into(), 1.0);
                boss.alarms[6] = 20;
                game.sound("sndBigJump", boss.pos);
                game.sound("sndAlert", boss.pos);
            }
        }
        6 => {
            let worshippers = active_family_positions(game, "oCavemanWorship");
            for (old_id, pos) in worshippers {
                game.world.entity_mut(old_id).unwrap().alive = false;
                let new_id = spawn(game, "oCaveman", pos);
                let caveman = game.world.entity_mut(new_id).unwrap();
                caveman.facing = 1;
                caveman.state = 2;
            }
        }
        5 => {
            game.data.insert("camera_hborder".into(), 128.0);
            game.data.insert("camera_vborder".into(), 64.0);
            game.camera.x = 0.0;
            game.view_target = crate::ViewTarget::Player;
            game.player.data.insert("active".into(), 1.0);
            boss.state = IDLE;
            boss.timer = 100;
            crate::music::play(game, "musBoss", true);
        }
        _ => {}
    }
}

pub(super) fn step(game: &mut Game, e: &mut Entity) {
    // Olmec has an additional raw-velocity carry in its own Step, after the
    // oGame moving-solid pass. This deliberately differs from moveTo's integer
    // displacement, and includes the source's persistent carryPlayer flag.
    if e.value("carryPlayer") != 0.0
        || (game.player.engine_active
            && game.player.collision_mask().intersects_rectangle_bbox(
                Vec2::new(e.pos.x - 1.0, e.pos.y),
                Vec2::new(e.pos.x + 66.0, e.pos.y + 62.0),
            ))
    {
        game.player.pos.x += e.vel.x;
        game.player.pos.y += e.vel.y;
    }
    move_body(&game.world, e);
    // Source myGrav is stateful, and its increment precedes the fresh full
    // contact probes. The literal comparison permits an overshoot above six.
    if e.vel.y < 6.0 {
        e.vel.y += e.data.get("my_gravity").copied().unwrap_or(0.2);
    }
    if contacts_edge(&game.world, e, Edge::Top) {
        spawn(game, "oOlmecSlam", Vec2::new(e.pos.x, e.pos.y - 16.0));
        e.pos.y += 1.0;
        if e.vel.y < 0.0 {
            e.vel.y = -e.vel.y * 0.8;
        }
    }
    if contacts_edge(&game.world, e, Edge::Left) {
        e.pos.x += 1.0;
        e.vel.x = 0.0;
    }
    if contacts_edge(&game.world, e, Edge::Right) {
        e.pos.x -= 1.0;
        e.vel.x = 0.0;
    }
    // Classic tests the left edge at the feet/head. Authored arenas store
    // lava as water-family entities, while custom levels can also use tiles.
    let lava = |world: &World, point: Vec2| world.point_family_active(point, "oLava");
    // Source foot lava selects DROWNING before the independent head test.
    if lava(&game.world, Vec2::new(e.pos.x, e.pos.y + 64.0)) {
        e.state = DROWNING;
    }
    if lava(&game.world, Vec2::new(e.pos.x, e.pos.y - 2.0)) {
        record_death(game, e);
        e.alive = false;
        if game.generation_revision == crate::GenerationRevision::SourceClassicV2 {
            // Object-qualified assignment selects the first active controller.
            crate::dispatcher::register_instances(game);
            let controller = crate::dispatcher::descendant_instances(game, "oFinalBoss")
                .into_iter()
                .find(|instance| crate::dispatcher::is_active(game, *instance));
            if let Some(crate::dispatcher::Instance::Entity(id)) = controller {
                if let Some(controller) = game.world.entity_mut(id) {
                    controller.data.insert("olmecDead".into(), 1.0);
                }
            }
        }
        game.flags.insert("olmec_dead".into());
        game.events
            .push(GameEvent::Message("Olmec has fallen!".into()));
        crate::items::explosives::destroy_detached_olmec(game, e);
        // instance_destroy does not abort the following state chain.
    }
    // Physical level callbacks retain a live engine Player. Like the other
    // enemy distance helpers, use inclusive cached sprite bounds, not smooth
    // selected-frame or controller rectangles.
    e.data.insert(
        "dist".into(),
        crate::world_events::mask_distance(
            e.collision_mask().point_bounds(),
            game.player.collision_mask().point_bounds(),
        ) + 32.0,
    );
    e.data.insert(
        "carryPlayer".into(),
        f64::from(
            game.player.engine_active
                && game.player.collision_mask().intersects_rectangle_bbox(
                    Vec2::new(e.pos.x, e.pos.y - 2.0),
                    Vec2::new(e.pos.x + 64.0, e.pos.y + 64.0),
                ),
        ),
    );
    let grounded = is_grounded(&game.world, e);
    match e.state {
        START1 => {
            if game.camera.x < 176.0 {
                game.camera.x += 2.0;
            } else {
                e.state = START2;
                e.alarms[1] = 100;
            }
            if grounded {
                e.vel.y = 0.0;
            }
        }
        START2 => {
            if grounded {
                e.vel.y = 0.0;
            }
        }
        IDLE => {
            e.data.insert("toggle".into(), 1.0);
            if grounded {
                e.vel.y = 0.0;
            }
            if e.timer > 0 {
                e.timer -= 1;
            }
            if e.timer == 0 {
                e.state = BOUNCE;
            }
        }
        BOUNCE => {
            if grounded {
                e.vel.y = -4.0;
            } else {
                e.state = RECOVER;
                e.timer = 10;
                game.sound("sndBigJump", e.pos);
            }
        }
        RECOVER => {
            if grounded {
                e.state = IDLE;
                e.timer = 40 + game.rng.range(61);
                e.vel = Vec2::default();
                game.sound("sndThump", e.pos);
            } else {
                if e.timer > 1 {
                    e.timer -= 1;
                } else if e.timer == 1 {
                    e.vel.x = if game.player.pos.x < e.pos.x {
                        -0.25
                    } else if game.player.pos.x > e.pos.x + 64.0 {
                        0.25
                    } else {
                        0.0
                    };
                    e.timer = 0;
                } else {
                    let toggle = e.value("toggle") != 0.0;
                    if e.vel.x < 0.0 && toggle {
                        e.vel.x -= 0.25;
                    } else if e.vel.x < 0.0 && !toggle {
                        e.vel.x += 0.25;
                    }
                    // These source tests are sequential: the first block may
                    // cross zero before the positive block reads xVel again.
                    if e.vel.x > 0.0 && toggle {
                        e.vel.x += 0.25;
                    } else if e.vel.x > 0.0 && !toggle {
                        e.vel.x -= 0.25;
                    }
                    if e.vel.x <= -2.0 || e.vel.x >= 2.0 {
                        e.data.insert("toggle".into(), f64::from(!toggle));
                    }
                }
                let inactive = game.player.data.get("active") == Some(&0.0);
                if (inactive && e.vel.y >= 0.0)
                    || (game.player.pos.y > e.pos.y
                        && (game.player.pos.x - (e.pos.x + 32.0)).abs() < 32.0
                        && e.vel.x > -1.0)
                {
                    e.state = PREPARE;
                    e.timer = 20;
                    e.vel = Vec2::default();
                    e.data.insert("my_gravity".into(), 0.0);
                }
            }
        }
        DROWNING => {
            e.vel = Vec2::new(0.0, 0.1);
            e.data.insert("my_gravity".into(), 0.0);
            crate::camera_shake::request(game, 10.0);
            game.sound_if_idle("sndFlame", e.pos);
        }
        PREPARE => {
            if e.timer > 0 {
                e.timer -= 1;
            } else {
                e.state = SLAM;
                e.vel.y = 5.0;
                e.data.insert("my_gravity".into(), 0.2);
                e.data.insert("slammed".into(), 0.0);
            }
        }
        SLAM => {
            e.data.insert("carryPlayer".into(), 0.0);
            if grounded {
                if e.value("slammed") == 0.0 {
                    spawn(game, "oOlmecSlam", Vec2::new(e.pos.x, e.pos.y + 64.0));
                    e.data.insert("slammed".into(), 1.0);
                    crate::camera_shake::request(game, 5.0);
                } else {
                    let idle = game.rng.chance(1, 2);
                    let inactive = game.player.data.get("active") == Some(&0.0);
                    e.state = if idle || inactive { IDLE } else { CREATE };
                    e.vel = Vec2::default();
                    e.timer = 60;
                    if inactive {
                        e.alarms[5] = 50;
                    }
                }
            }
        }
        CREATE => {
            for _ in 0..6 {
                let pos = Vec2::new(
                    e.pos.x + 32.0 + f64::from(game.rng.range(33)) - f64::from(game.rng.range(33)),
                    e.pos.y + 14.0 + f64::from(game.rng.range(33)) - f64::from(game.rng.range(33)),
                );
                if let Some(target) = crate::world_events::qualified_olmec_target(game, Some(e)) {
                    crate::world_events::spawn_psychic_create_2(game, pos, target);
                } else {
                    // Under Ignore, the failed child Create still returns its
                    // newborn ID, so Olmec's repeat and later emissions resume.
                    crate::world_events::spawn_psychic_create_2_without_owner(game, pos);
                }
            }
            for _ in 0..3 {
                spawn(
                    game,
                    "oYellowBall",
                    Vec2::new(e.pos.x + 32.0, e.pos.y + 16.0),
                );
            }
            game.sound("sndPsychic", e.pos);
            e.state = IDLE;
        }
        _ => {}
    }
    if contacts_edge(&game.world, e, Edge::Top) {
        e.vel.y = 1.0;
    }
    if contacts_edge(&game.world, e, Edge::Left) || contacts_edge(&game.world, e, Edge::Right) {
        e.vel.x = -e.vel.x;
    }
    if body_overlaps_solid(&game.world, e) {
        e.pos.y -= 2.0;
    }
}

pub(super) fn initialize_debris(rng: &mut crate::Rng, e: &mut Entity) {
    if e.value("started") == 0.0 {
        // Inherited oDrawnSprite Create precedes the own random launch.
        e.text.insert("type".into(), String::new());
        e.data.insert("blinkToggle".into(), 0.0);
        e.vel = Vec2::new(rng.unit() * 4.0 - rng.unit() * 4.0, -1.0 - rng.unit() * 2.0);
        e.data.insert("started".into(), 1.0);
        e.data.insert("gravity".into(), 0.6);
        e.data.insert("invincible".into(), 1.0);
        e.data.insert("bounce".into(), 1.0);
        for (key, value) in [
            ("collision_left", -4.0),
            ("collision_top", -4.0),
            ("collision_right", 4.0),
            ("collision_bottom", 4.0),
        ] {
            e.data.insert(key.into(), value);
        }
        e.set_sprite(match rng.range(3) {
            0 => "sOlmecDebris2",
            1 => "sOlmecDebris3",
            _ => "sOlmecDebris",
        });
    }
}
pub(super) fn step_debris(game: &mut Game, e: &mut Entity) {
    initialize_debris(&mut game.rng, e);
    // Unlike oDetritus, this object moves directly through other solids.
    // Its only bounce probe is a bounding-box point against oTemple.
    e.pos.x += e.vel.x;
    e.pos.y += e.vel.y;
    if e.vel.y < 6.0 {
        e.vel.y += 0.6;
    }
    if inherited::point(&game.world, Vec2::new(e.pos.x, e.pos.y + 4.0), "oTemple") {
        if e.vel.y > 1.0 {
            e.vel.y *= -0.4;
        } else {
            crate::world_events::spawn_runtime_object(game, "oSmokePuff", e.pos);
            e.alive = false;
        }
        e.vel.x = if e.vel.x.abs() < 0.1 {
            0.0
        } else {
            e.vel.x * 0.3
        };
    }
}
pub(super) fn initialize_yellow_ball(rng: &mut crate::Rng, e: &mut Entity) {
    if e.value("launch") != 0.0 {
        // Inherited DrawnSprite Create precedes the three launch draws.
        e.text.insert("type".into(), String::new());
        e.data.insert("blinkToggle".into(), 0.0);
        // Source Create consumes yVel, xVel, then the sign draw, immediately
        // after its caller's preceding emissions have been created.
        let vy = -4.0 - rng.unit() * 3.0;
        let mut vx = f64::from(2 + rng.range(4));
        if rng.chance(1, 2) {
            vx = -vx;
        }
        e.vel = Vec2::new(vx, vy);
        e.data.insert("launch".into(), 0.0);
    }
}
/// Literal collision_rectangle(..., family, precise=0, notme=0).
/// YellowBall is not a member of either queried family, so its detached
/// executing receiver cannot be a missing target in these active arrays.
fn yellow_ball_rectangle(game: &Game, first: Vec2, last: Vec2, family: &str) -> bool {
    crate::dispatcher::descendant_instances(game, family)
        .into_iter()
        .filter(|instance| crate::dispatcher::is_active(game, *instance))
        .any(|instance| match instance {
            Instance::Entity(id) => game.world.entity(id).is_some_and(|target| {
                target
                    .collision_mask()
                    .intersects_rectangle_bbox(first, last)
            }),
            Instance::Terrain(index) => game
                .world
                .tile_collision_mask(
                    (index % game.world.width) as i32,
                    (index / game.world.width) as i32,
                )
                .intersects_rectangle_bbox(first, last),
            Instance::Player => false,
        })
}

pub(super) fn step_yellow_ball(game: &mut Game, e: &mut Entity) {
    initialize_yellow_ball(&mut game.rng, e);
    e.pos.x += e.vel.x;
    e.pos.y += e.vel.y;
    let first = Vec2::new(e.pos.x - 8.0, e.pos.y - 8.0);
    let last = Vec2::new(e.pos.x + 8.0, e.pos.y + 8.0);
    if yellow_ball_rectangle(game, first, last, "oSolid")
        && !yellow_ball_rectangle(game, first, last, "oOlmec")
    {
        e.pos.x -= e.vel.x;
        e.pos.y -= e.vel.y;
        let n = if game.rng.chance(1, 2) {
            game.rng.range(4)
        } else {
            game.rng.range(5)
        };
        spawn(
            game,
            ["oBat", "oSpider", "oSnake", "oFrog", "oFireFrog"][n as usize],
            Vec2::new(e.pos.x - 8.0, e.pos.y - 8.0),
        );
        e.alive = false;
        destroyed(game, e);
    }
    // Source's independent tail runs after impact/Destroy and may cross 6.
    if e.vel.y < 6.0 {
        e.vel.y += 0.15;
    }
}
