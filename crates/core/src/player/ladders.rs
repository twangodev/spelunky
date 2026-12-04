//! Ladder point and placement queries in source receiver order.

use crate::catalog::CollisionMask;
use crate::dispatcher::{Instance, descendant_instances};
use crate::model::{CollisionPrecision, Game, Player, Vec2, World};

use super::probes::{bounds_at, ledge_point};

/// isCollisionLadder samples the cached controller bounds, before movement
/// and the later falling-body update. Its precise rectangle allows reversed
/// corners and equal endpoints; scan its rounded inclusive rows, retaining
/// the source raw cached-bbox rejection before selected-mask rasterization.
pub(super) fn cached_ladder_collision(w: &World, p: &Player) -> bool {
    let bounds = bounds_at(p, p.pos);
    let first = Vec2::new(bounds.x + 8.0, bounds.y + 8.0);
    let last = Vec2::new(bounds.x + bounds.w - 8.0, bounds.y + bounds.h - 8.0);
    ["oLadderTop", "oLadder"].into_iter().any(|family| {
        w.rectangle_family_except(first, last, family, None, CollisionPrecision::Precise)
    })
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
    let matches_family =
        |object: &str| family.is_none_or(|family| crate::catalog::is_a(object, family));
    receivers.into_iter().find_map(|receiver| {
        let (mask, origin) = match receiver {
            Instance::Terrain(index) => {
                let tile = world.tiles.get(index)?;
                if !tile.engine_active || !matches_family(&tile.object) {
                    return None;
                }
                let x = (index % world.width) as i32;
                let y = (index / world.width) as i32;
                (
                    world.tile_collision_mask(x, y),
                    Vec2::new(f64::from(x) * 16.0, f64::from(y) * 16.0),
                )
            }
            Instance::Entity(id) => {
                let entity = world.entity(id)?;
                if !entity.alive || !entity.engine_active || !matches_family(&entity.object) {
                    return None;
                }
                (entity.collision_mask(), entity.pos)
            }
            Instance::Player => return None,
        };
        overlaps(&mask).then_some(Vec2::new(origin.x + 8.0, origin.y))
    })
}

fn ladder_match(w: &World, pos: Vec2, include_top: bool) -> Option<Vec2> {
    let tx = (pos.x / 16.0).floor() as i32;
    let ty = (pos.y / 16.0).floor() as i32;
    if w.tile(tx, ty).is_some_and(|t| {
        crate::catalog::is_a(&t.object, "oLadder")
            || (include_top && crate::catalog::is_a(&t.object, "oLadderTop"))
    }) {
        return Some(Vec2::new(f64::from(tx) * 16.0 + 8.0, f64::from(ty) * 16.0));
    }
    w.entities
        .iter()
        .find(|e| {
            e.alive
                && (crate::catalog::is_a(&e.object, "oLadder")
                    || (include_top && crate::catalog::is_a(&e.object, "oLadderTop")))
                && e.sprite_bounds().contains(pos)
        })
        .map(|e| Vec2::new(e.pos.x + 8.0, e.pos.y))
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
