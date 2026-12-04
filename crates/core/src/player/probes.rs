//! Character-body collision queries, including the distinct moveTo edge probes.

use crate::dispatcher::{Instance, descendant_instances};
use crate::model::{CollisionPrecision, Game, InputFrame, Player, PlayerState, Rect, Vec2, World};

use super::ladders::cached_ladder_collision;
use super::{gm_round, set, value};

pub(super) struct StepReceivers {
    pub solids: Vec<Instance>,
    pub arrows: Vec<u64>,
    pub ladders: Vec<Instance>,
    pub webs: Vec<u64>,
}

impl StepReceivers {
    pub(super) fn capture(game: &Game, input: &InputFrame, source_ladder_queries: bool) -> Self {
        let solids = descendant_instances(game, "oSolid");
        let arrows = entity_receivers(game, "oArrow");
        // Attachment uses instance_place. SourceClassicV2 also uses the
        // registered family order for its climbing collision_point.
        let ladders = if (source_ladder_queries && game.player.state == PlayerState::Climbing)
            || input.up
            || input.down
        {
            descendant_instances(game, "oLadder")
        } else {
            Vec::new()
        };
        let webs = entity_receivers(game, "oWeb");
        Self {
            solids,
            arrows,
            ladders,
            webs,
        }
    }
}

fn entity_receivers(game: &Game, family: &str) -> Vec<u64> {
    descendant_instances(game, family)
        .into_iter()
        .filter_map(|instance| match instance {
            Instance::Entity(id) => Some(id),
            _ => None,
        })
        .collect()
}

/// Snapshot before the controller changes its collision mask or snaps to a ladder.
pub(super) struct ControllerContacts {
    pub solid_below: bool,
    pub supported: bool,
    pub platform_below: bool,
    pub overlapping_platform: bool,
    pub left: bool,
    pub right: bool,
    pub ceiling: bool,
    pub ladder: bool,
    pub moveable_left: bool,
    pub moveable_right: bool,
    pub water_above: bool,
    pub ice_below: bool,
}

impl ControllerContacts {
    pub(super) fn sample(world: &World, player: &mut Player) -> Self {
        let solid_below = edge(world, player, Side::Bottom, 1.0);
        let supported = solid_below || platform(world, player, player.pos, 1.0);
        let platform_below = precise_line(
            world,
            edge_rect(player, Side::Bottom, 1.0, false),
            "oPlatform",
        );
        let overlapping_platform = precise_rect(world, bounds_at(player, player.pos), "oPlatform");
        let left = edge(world, player, Side::Left, 1.0);
        let right = edge(world, player, Side::Right, 1.0);
        let ceiling = edge(world, player, Side::Top, 1.0);
        let ladder = cached_ladder_collision(world, player);
        set(player, "colTop", f64::from(ceiling));
        let moveable_left = precise_line(
            world,
            edge_rect(player, Side::Left, 1.0, false),
            "oMoveableSolid",
        );
        let moveable_right = precise_line(
            world,
            edge_rect(player, Side::Right, 1.0, false),
            "oMoveableSolid",
        );
        let water_above = precise_line(world, edge_rect(player, Side::Top, 1.0, false), "oWater");
        let ice_below = ledge_point(world, Vec2::new(player.pos.x, player.pos.y + 8.0), "oIce");
        Self {
            solid_below,
            supported,
            platform_below,
            overlapping_platform,
            left,
            right,
            ceiling,
            ladder,
            moveable_left,
            moveable_right,
            water_above,
            ice_below,
        }
    }
}

pub(super) fn bounds_at(p: &Player, pos: Vec2) -> Rect {
    let half = value(p, "collision_half_width", 5.0);
    let top = value(p, "collision_top", -8.0);
    Rect::new(pos.x - half, pos.y + top, half * 2.0, 8.0 - top)
}
#[cfg(test)]
pub(super) fn solid(w: &World, p: &Player, pos: Vec2) -> bool {
    let r = bounds_at(p, pos);
    collision_rect(w, r, "oSolid")
}

pub(super) fn collision_rect(w: &World, r: Rect, group: &str) -> bool {
    collision_rect_precision(w, r, group, CollisionPrecision::BoundingBox)
}

pub(super) fn precise_rect(w: &World, r: Rect, group: &str) -> bool {
    w.rectangle_family_except(
        Vec2::new(r.x, r.y),
        Vec2::new(r.x + r.w - 1.0, r.y + r.h - 1.0),
        group,
        None,
        CollisionPrecision::Precise,
    )
}

pub(super) fn precise_line(w: &World, r: Rect, group: &str) -> bool {
    let first = Vec2::new(r.x, r.y);
    let second = Vec2::new(r.x + r.w - 1.0, r.y + r.h - 1.0);
    w.tiles_line_active_precision(first, second, group, CollisionPrecision::Precise)
        || w.entities.iter().any(|e| {
            e.alive
                && e.engine_active
                && crate::catalog::is_a(&e.object, group)
                && e.collision_mask().intersects_axis_line(
                    first,
                    second,
                    CollisionPrecision::Precise,
                )
        })
}

pub(super) fn first_solid_line(
    w: &World,
    r: Rect,
    order: &[crate::dispatcher::Instance],
) -> Option<crate::dispatcher::Instance> {
    let first = Vec2::new(r.x, r.y);
    let second = Vec2::new(r.x + r.w - 1.0, r.y + r.h - 1.0);
    // A false broad-phase answer can avoid resolving every ordered mask.
    // Keep Entity(0) eligible even though this helper excludes ID zero.
    if !w.solid_line_except(first, second, 0)
        && !order.contains(&crate::dispatcher::Instance::Entity(0))
    {
        return None;
    }
    order.iter().copied().find(|instance| match *instance {
        crate::dispatcher::Instance::Player => false,
        crate::dispatcher::Instance::Terrain(index) => w.tiles.get(index).is_some_and(|tile| {
            tile.engine_active
                && w.tile_collision_mask((index % w.width) as i32, (index / w.width) as i32)
                    .intersects_axis_line(first, second, CollisionPrecision::Precise)
        }),
        crate::dispatcher::Instance::Entity(id) => w.entity(id).is_some_and(|entity| {
            entity.alive
                && entity.engine_active
                && entity.collision_mask().intersects_axis_line(
                    first,
                    second,
                    CollisionPrecision::Precise,
                )
        }),
    })
}

pub(super) fn collision_rect_precision(
    w: &World,
    r: Rect,
    group: &str,
    precision: CollisionPrecision,
) -> bool {
    // GameMaker has no implicit room-edge collider. In particular, the Ice
    // Caves abyss must let the player leave the room and trigger falling death.
    w.tiles_collide_active_precision(r, group, precision)
        || w.entities.iter().any(|e| {
            e.alive
                && e.engine_active
                && crate::catalog::is_a(&e.object, group)
                && e.mask_intersects(r, precision)
        })
}

#[derive(Clone, Copy)]
pub(super) enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

pub(super) fn edge_rect(p: &Player, side: Side, distance: f64, move_probe: bool) -> Rect {
    let r = bounds_at(p, p.pos);
    let left = gm_round(r.x);
    let right = gm_round(r.x + r.w - 1.0);
    let top = gm_round(r.y + if move_probe { 5.0 } else { 0.0 });
    let bottom = gm_round(r.y + r.h - 1.0);
    match side {
        Side::Left => Rect::new(gm_round(r.x - distance), top, 1.0, bottom - top + 1.0),
        Side::Right => Rect::new(
            gm_round(r.x + r.w + distance - 1.0),
            top,
            1.0,
            bottom - top + 1.0,
        ),
        Side::Top => Rect::new(left, gm_round(r.y - distance), right - left + 1.0, 1.0),
        Side::Bottom => Rect::new(
            left,
            gm_round(r.y + r.h + distance - 1.0),
            right - left + 1.0,
            1.0,
        ),
    }
}

pub(super) fn edge(w: &World, p: &Player, side: Side, distance: f64) -> bool {
    precise_line(w, edge_rect(p, side, distance, false), "oSolid")
}

pub(super) fn solid_point(w: &World, pos: Vec2) -> bool {
    // A literal collision_point has no area: a point just left of a wall must
    // stay outside, even when a tiny rectangle would overlap the wall. The
    // oSolid object argument selects family members, not every instance with
    // its GM solid flag; held family members remain query-visible.
    w.tiles_point_active(pos, "oSolid")
        || w.entities.iter().any(|e| {
            e.alive
                && e.engine_active
                && crate::catalog::is_a(&e.object, "oSolid")
                && e.mask_contains(pos, CollisionPrecision::BoundingBox)
        })
}
pub(super) fn object_at(w: &World, pos: Vec2, names: &[&str]) -> bool {
    w.tile((pos.x / 16.0).floor() as i32, (pos.y / 16.0).floor() as i32)
        .is_some_and(|t| t.engine_active && names.contains(&t.object.as_str()))
        || w.entities.iter().any(|e| {
            e.alive
                && e.engine_active
                && names.contains(&e.object.as_str())
                && e.sprite_bounds().contains(pos)
        })
}
/// Literal ledge collision_point(..., family, 0, 0): active instances,
/// source family membership, and each instance's cached bounding box.
pub(super) fn ledge_point(w: &World, point: Vec2, family: &str) -> bool {
    w.tiles.iter().enumerate().any(|(index, tile)| {
        tile.engine_active
            && crate::catalog::is_a(&tile.object, family)
            && w.tile_collision_mask((index % w.width) as i32, (index / w.width) as i32)
                .contains(point, CollisionPrecision::BoundingBox)
    }) || w.entities.iter().any(|entity| {
        entity.alive
            && entity.engine_active
            && crate::catalog::is_a(&entity.object, family)
            && entity.mask_contains(point, CollisionPrecision::BoundingBox)
    })
}

pub(super) fn water(w: &World, pos: Vec2) -> bool {
    // Source's finite -1 precise/notme arguments both convert to false.
    ledge_point(w, pos, "oWater")
}
pub(super) fn platform(w: &World, p: &Player, pos: Vec2, dy: f64) -> bool {
    if dy <= 0.0 {
        return false;
    }
    debug_assert_eq!(pos, p.pos);
    !precise_rect(w, bounds_at(p, pos), "oPlatform")
        && precise_line(w, edge_rect(p, Side::Bottom, dy, false), "oPlatform")
}
pub(super) fn below(w: &World, p: &Player) -> bool {
    edge(w, p, Side::Bottom, 1.0) || platform(w, p, p.pos, 1.0)
}
