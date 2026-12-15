//! Integer moveTo steps, slope correction, and the ball-and-chain tether.

use crate::collision_queries::active_receiver;
use crate::dispatcher::Instance;
use crate::model::{Game, GameEvent, InputFrame, Player, Vec2, World};
use crate::movement::displacement;

use super::probes::{Side, edge, edge_rect, first_solid_line, platform};
use super::{gm_round, grounded_state};

pub(super) struct PlayerMotion<'a> {
    pub tick: u64,
    pub down: bool,
    pub solids: &'a [Instance],
}

impl PlayerMotion<'_> {
    pub fn move_by(&self, game: &mut Game, movement: Vec2) -> (i32, i32) {
        let p = &mut game.player;
        let w = &mut game.world;
        let dx = displacement(movement.x, self.tick);
        let dy = displacement(movement.y, self.tick);
        let horizontal = if dx > 0 { Side::Right } else { Side::Left };
        let vertical = if dy > 0 { Side::Bottom } else { Side::Top };
        for _ in 0..dx.unsigned_abs() {
            let next = Vec2::new(p.pos.x + f64::from(dx.signum()), p.pos.y);
            let probe = edge_rect(p.bounds(), horizontal, 1.0, true);
            if let Some(receiver) = first_solid_line(w, probe, self.solids)
                && !try_push_block(w, receiver, dx.signum(), self.solids, &mut game.events)
            {
                break;
            }
            p.pos = next;
        }
        for _ in 0..dy.unsigned_abs() {
            let next = Vec2::new(p.pos.x, p.pos.y + f64::from(dy.signum()));
            if edge(w, p, vertical, 1.0)
                || (!self.down && platform(w, p, p.pos, f64::from(dy.signum())))
            {
                break;
            }
            p.pos = next;
        }
        (dx, dy)
    }

    pub fn follow_slope(&self, game: &mut Game, ceiling: bool) {
        let p = &mut game.player;
        let velocity = p.vel;
        if !grounded_state(p.state) || velocity.x == 0.0 {
            self.move_by(game, velocity);
            return;
        }

        // The inclusive slope loop raises maxSlope + 1 pixels unless the initial probe hit a ceiling.
        let rise = if ceiling { 0.0 } else { 5.0 };
        let original = p.pos;
        p.pos.y -= rise;
        let high = p.pos;
        let (ix, iy) = self.move_by(game, Vec2::new(velocity.x, velocity.y + rise));
        let distance = original.distance(game.player.pos);
        if distance > f64::from(ix.abs()) {
            let ratio = f64::from(ix.abs()) / distance * 0.9;
            game.player.pos = high;
            let damped = Vec2::new(
                gm_round(f64::from(ix) * ratio),
                gm_round(f64::from(iy) * ratio + rise),
            );
            self.move_by(game, damped);
        }
    }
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
    let block = &w.entities[index];
    let destination = Vec2::new(block.pos.x + f64::from(step), block.pos.y);
    let mask = block.collision_mask_at(destination);
    let blocked = solid_order
        .iter()
        .filter(|&&other| other != receiver)
        .filter_map(|&other| active_receiver(w, other, Some("oSolid")))
        .any(|other| mask.intersects_mask(&other.mask));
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

pub(super) fn apply_ball_tether(w: &World, p: &mut Player, input: &InputFrame, fall: &mut f64) {
    const LENGTH: f64 = 24.0;
    let Some(ball) = w.first_live("oBall") else {
        return;
    };
    // Source distance_to_object uses integer aggregate sprite envelopes,
    // including the previous Draw transform, independently of movement bounds.
    if crate::world_events::mask_distance(
        p.collision_mask().point_bounds(),
        ball.collision_mask().point_bounds(),
    ) < LENGTH
    {
        return;
    }
    let dx = ball.pos.x - p.pos.x;
    let dy = ball.pos.y - p.pos.y;
    if (p.vel.x > 0.0 && dx < -LENGTH) || (p.vel.x < 0.0 && dx > LENGTH) {
        p.vel.x = 0.0;
    }
    if p.vel.y > 0.0 && dy < -LENGTH {
        if dx.abs() < 1.0 {
            p.pos.x = ball.pos.x;
        } else if (dx < 0.0 && !input.right) || (dx > 0.0 && !input.left) {
            if p.vel.x == 0.0 {
                p.vel.x = dx.signum();
            } else if p.vel.x.signum() == -dx.signum() {
                p.vel.x *= -0.25;
            }
        }
        p.vel.y = 0.0;
        *fall = 0.0;
    } else if p.vel.y < 0.0 && dy > LENGTH {
        p.vel.y = 0.0;
    }
}
