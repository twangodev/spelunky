//! Character-body collision queries, including the distinct moveTo edge probes.

use crate::collision_queries::active_receiver;
use crate::dispatcher::Instance;
use crate::model::{CollisionPrecision, Player, Rect, Vec2, World};

use super::gm_round;

pub(super) fn weaken_touching_web(world: &mut World, player: &Player, webs: &[Instance]) {
    let mask = player.collision_mask();
    let touching = webs.iter().find(|instance| {
        instance.live_entity(world).is_some_and(|web| {
            web.is_active_member_of("oWeb") && mask.intersects_mask(&web.collision_mask())
        })
    });
    if let Some(web) = touching.and_then(|instance| instance.live_entity_mut(world)) {
        *web.data.entry("life".into()).or_insert(12.0) -= 1.0;
    }
}

/// Snapshot before the controller changes its collision mask or snaps to a ladder.
pub(super) struct ControllerContacts {
    pub bounds: Rect,
    pub solid_below: bool,
    pub floor_below: bool,
    pub stops_vertical_motion: bool,
    pub left: bool,
    pub right: bool,
    pub ceiling: bool,
    pub ice_below: bool,
}

impl ControllerContacts {
    pub(super) fn sample(world: &World, player: &Player) -> Self {
        let bounds = player.bounds();
        let solid_below = touches(world, bounds, Side::Bottom, "oSolid");
        let floor_below = solid_below || touches(world, bounds, Side::Bottom, "oPlatform");
        Self {
            bounds,
            solid_below,
            floor_below,
            stops_vertical_motion: floor_below && !precise_rect(world, bounds, "oPlatform"),
            left: touches(world, bounds, Side::Left, "oSolid"),
            right: touches(world, bounds, Side::Right, "oSolid"),
            ceiling: touches(world, bounds, Side::Top, "oSolid"),
            ice_below: world
                .point_family_active(Vec2::new(player.pos.x, player.pos.y + 8.0), "oIce"),
        }
    }
}

pub(super) fn touches(w: &World, bounds: Rect, side: Side, group: &str) -> bool {
    precise_line(w, edge_rect(bounds, side, 1.0, false), group)
}

pub(super) fn collision_rect(w: &World, r: Rect, group: &str) -> bool {
    collision_rect_precision(w, r, group, CollisionPrecision::BoundingBox)
}

fn inclusive_corners(r: Rect) -> (Vec2, Vec2) {
    (
        Vec2::new(r.x, r.y),
        Vec2::new(r.x + r.w - 1.0, r.y + r.h - 1.0),
    )
}

pub(super) fn precise_rect(w: &World, r: Rect, group: &str) -> bool {
    let (first, second) = inclusive_corners(r);
    w.rectangle_family_except(first, second, group, None, CollisionPrecision::Precise)
}

pub(super) fn precise_line(w: &World, r: Rect, group: &str) -> bool {
    let (first, second) = inclusive_corners(r);
    w.line_family_except(first, second, group, None)
}

pub(super) fn first_solid_line(w: &World, r: Rect, order: &[Instance]) -> Option<Instance> {
    let (first, second) = inclusive_corners(r);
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
    let row = |y| {
        let left = gm_round(r.x);
        let right = gm_round(r.x + r.w - 1.0);
        Rect::new(left, gm_round(y), right - left + 1.0, 1.0)
    };
    let column = |x| {
        let top = gm_round(r.y + if move_probe { 5.0 } else { 0.0 });
        let bottom = gm_round(r.y + r.h - 1.0);
        Rect::new(gm_round(x), top, 1.0, bottom - top + 1.0)
    };
    match side {
        Side::Left => column(r.x - distance),
        Side::Right => column(r.x + r.w + distance - 1.0),
        Side::Top => row(r.y - distance),
        Side::Bottom => row(r.y + r.h + distance - 1.0),
    }
}

pub(super) fn edge(w: &World, p: &Player, side: Side, distance: f64) -> bool {
    precise_line(w, edge_rect(p.bounds(), side, distance, false), "oSolid")
}

pub(super) fn solid_point(w: &World, pos: Vec2) -> bool {
    w.point_family_active(pos, "oSolid")
}
pub(super) fn object_at(w: &World, pos: Vec2, name: &str) -> bool {
    w.tile((pos.x / 16.0).floor() as i32, (pos.y / 16.0).floor() as i32)
        .is_some_and(|tile| tile.engine_active && tile.object == name)
        || w.active_named(name)
            .any(|e| e.sprite_bounds().contains(pos))
}

pub(super) fn water(w: &World, pos: Vec2) -> bool {
    // Source's finite -1 precise/notme arguments both convert to false.
    w.point_family_active(pos, "oWater")
}
pub(super) fn platform_below(w: &World, bounds: Rect) -> bool {
    touches(w, bounds, Side::Bottom, "oPlatform") && !precise_rect(w, bounds, "oPlatform")
}

pub(super) fn below(w: &World, p: &Player) -> bool {
    let bounds = p.bounds();
    touches(w, bounds, Side::Bottom, "oSolid") || platform_below(w, bounds)
}
