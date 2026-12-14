//! Ladder point and placement queries in source receiver order.

use crate::catalog::CollisionMask;
use crate::collision_queries::active_receiver;
use crate::dispatcher::{Instance, descendant_instances};
use crate::model::{CollisionPrecision, Game, Player, PlayerState, Vec2, World};

use super::probes::ledge_point;

pub(super) fn try_attach(p: &mut Player, ladder: Vec2, acceleration: &mut Vec2) -> bool {
    let in_reach = (p.pos.x - ladder.x).abs() < 4.0;
    if in_reach {
        p.pos.x = ladder.x;
        p.vel = Vec2::default();
        *acceleration = Vec2::default();
        p.state = PlayerState::Climbing;
    }
    in_reach
}

pub(super) fn source_ladder_at(world: &World, point: Vec2) -> bool {
    ledge_point(world, point, "oLadder") || ledge_point(world, point, "oLadderTop")
}

/// characterStepEvent's climbing continuation uses collision_point for both
/// ladder families in SourceClassicV2. HistoricalV1 keeps its older tile-first
/// adapter, while the source query excludes deactivated instances.
pub(super) fn climbing_ladder_point(w: &World, pos: Vec2, source_collision_point: bool) -> bool {
    if source_collision_point {
        source_ladder_at(w, pos)
    } else {
        ladder_match(w, pos, true).is_some()
    }
}

pub(super) fn ladder_segment_at(w: &World, pos: Vec2) -> Option<Vec2> {
    ladder_match(w, pos, false)
}

/// Climbing's collision_point returns the first source-family receiver,
/// independently of whether its storage happens to be terrain or an entity.
pub(super) fn ordered_ladder_segment_at(
    w: &World,
    point: Vec2,
    order: &[Instance],
) -> Option<Vec2> {
    first_ladder_anchor(w, order.iter().copied(), Some("oLadder"), |mask| {
        mask.contains(point, CollisionPrecision::BoundingBox)
    })
}
/// Literal instance_place: translate the current Player sprite mask without
/// changing its transform or frame, then return the first active source-family
/// instance in registration order. This is separate from ladder point probes.
pub(super) fn ladder_place(w: &World, p: &Player, pos: Vec2, order: &[Instance]) -> Option<Vec2> {
    let caller = p.collision_mask_at(pos);
    first_ladder_anchor(w, order.iter().copied(), Some("oLadder"), |target| {
        caller.intersects_mask(target)
    })
}

fn first_ladder_anchor(
    world: &World,
    receivers: impl IntoIterator<Item = Instance>,
    family: Option<&str>,
    overlaps: impl Fn(&CollisionMask) -> bool,
) -> Option<Vec2> {
    receivers
        .into_iter()
        .filter_map(|instance| active_receiver(world, instance, family))
        .find(|target| overlaps(&target.mask))
        .map(|target| Vec2::new(target.origin.x + 8.0, target.origin.y))
}

fn ladder_match(w: &World, pos: Vec2, include_top: bool) -> Option<Vec2> {
    let tx = (pos.x / 16.0).floor() as i32;
    let ty = (pos.y / 16.0).floor() as i32;
    let ladder = |name: &str| {
        crate::catalog::is_a(name, "oLadder")
            || (include_top && crate::catalog::is_a(name, "oLadderTop"))
    };
    if w.tile(tx, ty).is_some_and(|tile| ladder(&tile.object)) {
        return Some(Vec2::new(f64::from(tx) * 16.0 + 8.0, f64::from(ty) * 16.0));
    }
    w.entities
        .iter()
        .find(|entity| {
            entity.alive && ladder(&entity.object) && entity.sprite_bounds().contains(pos)
        })
        .map(|entity| Vec2::new(entity.pos.x + 8.0, entity.pos.y))
}

/// Animation End queries oLadder first, then oLadderTop. Preserve each
/// family's dispatcher order and its complete active instance point mask.
pub(super) fn duck_to_hang_ladder(game: &Game, point: Vec2) -> Option<Vec2> {
    ["oLadder", "oLadderTop"].into_iter().find_map(|family| {
        // This callback relies on the registered family list without rechecking ancestry.
        first_ladder_anchor(
            &game.world,
            descendant_instances(game, family),
            None,
            |mask| mask.contains(point, CollisionPrecision::BoundingBox),
        )
    })
}
