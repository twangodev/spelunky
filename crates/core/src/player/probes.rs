//! Character-body collision queries, including the distinct moveTo edge probes.

use crate::collision_queries::RegisteredMask;
use crate::dispatcher::{Instance, descendant_families};
use crate::model::{CollisionPrecision, Game, Player, Rect, Vec2, World};

use super::ladders::cached_ladder_collision;
use super::{gm_round, set, value};

pub(super) struct StepReceivers {
    pub solids: Vec<Instance>,
    pub arrows: Vec<u64>,
    pub ladders: Vec<Instance>,
    pub webs: Vec<u64>,
}

impl StepReceivers {
    pub(super) fn capture(game: &Game) -> Self {
        let [solids, arrows, ladders, webs] =
            descendant_families(game, ["oSolid", "oArrow", "oLadder", "oWeb"]);
        Self {
            solids,
            arrows: entity_receivers(arrows),
            ladders,
            webs: entity_receivers(webs),
        }
    }
}

fn entity_receivers(instances: Vec<Instance>) -> Vec<u64> {
    instances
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
        let bounds = player.bounds();
        let touches = |side, group| precise_line(world, edge_rect(bounds, side, 1.0, false), group);
        let solid_below = touches(Side::Bottom, "oSolid");
        let platform_below = touches(Side::Bottom, "oPlatform");
        let overlapping_platform = precise_rect(world, bounds, "oPlatform");
        let left = touches(Side::Left, "oSolid");
        let right = touches(Side::Right, "oSolid");
        let ceiling = touches(Side::Top, "oSolid");
        let ladder = cached_ladder_collision(world, bounds);
        set(player, "colTop", f64::from(ceiling));
        Self {
            solid_below,
            supported: solid_below || (!overlapping_platform && platform_below),
            platform_below,
            overlapping_platform,
            left,
            right,
            ceiling,
            ladder,
            moveable_left: touches(Side::Left, "oMoveableSolid"),
            moveable_right: touches(Side::Right, "oMoveableSolid"),
            water_above: touches(Side::Top, "oWater"),
            ice_below: ledge_point(world, Vec2::new(player.pos.x, player.pos.y + 8.0), "oIce"),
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
    w.line_family_except(first, second, group, None)
}

/// Character probes require the first live slot itself to be active. A
/// different active slot with the same ID cannot supply that bit here.
pub(super) fn active_receiver(
    world: &World,
    instance: Instance,
    family: Option<&str>,
) -> Option<RegisteredMask> {
    let matches = |object: &str| family.is_none_or(|group| crate::catalog::is_a(object, group));
    let (origin, mask) = match instance {
        Instance::Terrain(index) => {
            let tile = world.tiles.get(index)?;
            if !tile.engine_active || !matches(&tile.object) {
                return None;
            }
            (world.tile_origin(index), world.tile_mask_at_index(index))
        }
        Instance::Entity(id) => {
            let entity = world.entity(id)?;
            if !entity.engine_active || !matches(&entity.object) {
                return None;
            }
            (entity.pos, entity.collision_mask())
        }
        Instance::Player => return None,
    };
    Some(RegisteredMask {
        instance,
        origin,
        mask,
    })
}

pub(super) fn first_solid_line(w: &World, r: Rect, order: &[Instance]) -> Option<Instance> {
    let first = Vec2::new(r.x, r.y);
    let second = Vec2::new(r.x + r.w - 1.0, r.y + r.h - 1.0);
    // A false broad-phase answer can avoid resolving every ordered mask.
    // Keep Entity(0) eligible even though this helper excludes ID zero.
    if !w.solid_line_except(first, second, 0) && !order.contains(&Instance::Entity(0)) {
        return None;
    }
    order
        .iter()
        .filter_map(|&receiver| active_receiver(w, receiver, None))
        .find(|target| {
            target
                .mask
                .intersects_axis_line(first, second, CollisionPrecision::Precise)
        })
        .map(|target| target.instance)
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
        || w.active_family_entities(group, None)
            .any(|e| e.mask_intersects(r, precision))
}

#[derive(Clone, Copy)]
pub(super) enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

pub(super) fn edge_rect(r: Rect, side: Side, distance: f64, move_probe: bool) -> Rect {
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
    precise_line(w, edge_rect(p.bounds(), side, distance, false), "oSolid")
}

pub(super) fn solid_point(w: &World, pos: Vec2) -> bool {
    w.point_family_active(pos, "oSolid")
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
    w.point_family_active(point, family)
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
    let bounds = bounds_at(p, pos);
    !precise_rect(w, bounds, "oPlatform")
        && precise_line(w, edge_rect(bounds, Side::Bottom, dy, false), "oPlatform")
}
pub(super) fn below(w: &World, p: &Player) -> bool {
    edge(w, p, Side::Bottom, 1.0) || platform(w, p, p.pos, 1.0)
}
