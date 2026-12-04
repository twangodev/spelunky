//! Integer moveTo steps, slope correction, and the ball-and-chain tether.

use crate::dispatcher::Instance;
use crate::model::{GameEvent, InputFrame, Player, Vec2, World};

use super::probes::{Side, edge, edge_rect, first_solid_line, platform};
use super::{gm_round, grounded_state};

/// The original reciprocal/modulo rounding deliberately differs from a subpixel
/// accumulator: e.g. 0.3 moves every third tick, while 0.6 moves every second tick.
pub(super) fn displacement(velocity: f64, tick: u64) -> i32 {
    let magnitude = velocity.abs();
    let fraction = magnitude.fract();
    let period = if fraction > 0.0 {
        gm_round(1.0 / fraction) as u64
    } else {
        0
    };
    let extra = period > 0 && tick.is_multiple_of(period);
    (magnitude.floor() as i32 + i32::from(extra)) * if velocity < 0.0 { -1 } else { 1 }
}

pub(super) fn move_player(
    w: &mut World,
    p: &mut Player,
    tick: u64,
    down: bool,
    solid_order: &[Instance],
    events: &mut Vec<GameEvent>,
) {
    move_by(w, p, tick, down, p.vel, solid_order, events);
}

pub(super) fn move_by(
    w: &mut World,
    p: &mut Player,
    tick: u64,
    down: bool,
    movement: Vec2,
    solid_order: &[Instance],
    events: &mut Vec<GameEvent>,
) -> (i32, i32) {
    let dx = displacement(movement.x, tick);
    let dy = displacement(movement.y, tick);
    for _ in 0..dx.unsigned_abs() {
        let next = Vec2::new(p.pos.x + f64::from(dx.signum()), p.pos.y);
        let probe = edge_rect(p, if dx > 0 { Side::Right } else { Side::Left }, 1.0, true);
        if let Some(receiver) = first_solid_line(w, probe, solid_order)
            && !try_push_block(w, receiver, dx.signum(), solid_order, events)
        {
            break;
        }
        p.pos = next;
    }
    for _ in 0..dy.unsigned_abs() {
        let next = Vec2::new(p.pos.x, p.pos.y + f64::from(dy.signum()));
        if edge(w, p, if dy > 0 { Side::Bottom } else { Side::Top }, 1.0)
            || (!down && platform(w, p, p.pos, f64::from(dy.signum())))
        {
            break;
        }
        p.pos = next;
    }
    (dx, dy)
}

fn try_push_block(
    w: &mut World,
    receiver: Instance,
    step: i32,
    solid_order: &[Instance],
    events: &mut Vec<GameEvent>,
) -> bool {
    let Instance::Entity(id) = receiver else {
        return false;
    };
    let Some(index) = w.entities.iter().position(|entity| {
        entity.id == id
            && crate::catalog::object(&entity.object)
                .is_some_and(|object| object.parent == "oMoveableSolid")
    }) else {
        return false;
    };
    let destination = Vec2::new(
        w.entities[index].pos.x + f64::from(step),
        w.entities[index].pos.y,
    );
    // moveTo tests place_meeting in the block's own context.
    // Translate its source mask without changing the live receiver.
    let mut moved = w.entities[index].clone();
    moved.pos = destination;
    let mask = moved.collision_mask();
    let blocked = solid_order.iter().any(|instance| match *instance {
        Instance::Player => false,
        Instance::Terrain(index) => {
            let tile = &w.tiles[index];
            tile.engine_active
                && crate::catalog::is_a(&tile.object, "oSolid")
                && mask.intersects_mask(
                    &w.tile_collision_mask((index % w.width) as i32, (index / w.width) as i32),
                )
        }
        Instance::Entity(id) => {
            id != moved.id
                && w.entity(id).is_some_and(|other| {
                    other.alive
                        && other.engine_active
                        && crate::catalog::is_a(&other.object, "oSolid")
                        && mask.intersects_mask(&other.collision_mask())
                })
        }
    });
    if blocked {
        return false;
    }
    w.entities[index].pos = destination;
    events.push(GameEvent::SoundIfIdle {
        name: "sndPush".into(),
        pos: destination,
    });
    true
}

pub(super) fn slope_move(
    w: &mut World,
    p: &mut Player,
    time: u64,
    down: bool,
    col_top: bool,
    solid_order: &[Instance],
    events: &mut Vec<GameEvent>,
) {
    if !grounded_state(p.state) || p.vel.x == 0.0 {
        move_player(w, p, time, down, solid_order, events);
        return;
    }
    let original = p.pos;
    // Classic's inclusive `for(y=y; y>=previous-maxSlope; y-=1)` raises
    // maxSlope+1 pixels. colTop is the earlier cached collision result.
    let rise = if col_top { 0.0 } else { 5.0 };
    p.pos.y -= rise;
    let high = p.pos;
    let (ix, iy) = move_by(
        w,
        p,
        time,
        down,
        Vec2::new(p.vel.x, p.vel.y + rise),
        solid_order,
        events,
    );
    let distance = original.distance(p.pos);
    if distance > f64::from(ix.abs()) {
        let ratio = f64::from(ix.abs()) / distance * 0.9;
        p.pos = high;
        move_by(
            w,
            p,
            time,
            down,
            Vec2::new(
                gm_round(f64::from(ix) * ratio),
                gm_round(f64::from(iy) * ratio + rise),
            ),
            solid_order,
            events,
        );
    }
    // The original downhill loop checks cached colBot and restores its start
    // when false; it cannot add descent. moveTo above already settles downward.
}

pub(super) fn apply_ball_tether(w: &World, p: &mut Player, input: &InputFrame, fall: &mut f64) {
    let Some(ball) = w.entities.iter().find(|e| e.alive && e.object == "oBall") else {
        return;
    };
    // Source distance_to_object uses integer aggregate sprite envelopes,
    // including the previous Draw transform, independently of movement bounds.
    if crate::world_events::mask_distance(
        p.collision_mask().point_bounds(),
        ball.collision_mask().point_bounds(),
    ) < 24.0
    {
        return;
    }
    if (p.vel.x > 0.0 && ball.pos.x < p.pos.x && (ball.pos.x - p.pos.x).abs() > 24.0)
        || (p.vel.x < 0.0 && ball.pos.x > p.pos.x && (ball.pos.x - p.pos.x).abs() > 24.0)
    {
        p.vel.x = 0.0;
    }
    if p.vel.y > 0.0 && ball.pos.y < p.pos.y && (ball.pos.y - p.pos.y).abs() > 24.0 {
        if (ball.pos.x - p.pos.x).abs() < 1.0 {
            p.pos.x = ball.pos.x;
        } else if ball.pos.x < p.pos.x && !input.right {
            if p.vel.x > 0.0 {
                p.vel.x *= -0.25;
            } else if p.vel.x == 0.0 {
                p.vel.x = -1.0;
            }
        } else if ball.pos.x > p.pos.x && !input.left {
            if p.vel.x < 0.0 {
                p.vel.x *= -0.25;
            } else if p.vel.x == 0.0 {
                p.vel.x = 1.0;
            }
        }
        p.vel.y = 0.0;
        *fall = 0.0;
    }
    if p.vel.y < 0.0 && ball.pos.y > p.pos.y && (ball.pos.y - p.pos.y).abs() > 24.0 {
        p.vel.y = 0.0;
    }
}
