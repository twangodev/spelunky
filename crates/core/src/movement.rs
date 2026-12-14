//! Pixel steps scheduled by Classic's `moveTo`.
use crate::{CollisionPrecision, Entity, Rect, Vec2, World};

// Classic takes a fractional pixel on reciprocal/modulo ticks. It does not
// accumulate the remainder. For example, 0.3 moves every third tick.
fn fractional_pixel_due(magnitude: f64, tick: u64) -> bool {
    let fraction = magnitude.fract();
    fraction > 0.0 && tick.is_multiple_of((1.0 / fraction).round_ties_even() as u64)
}

pub(crate) fn displacement(velocity: f64, tick: u64) -> i32 {
    let magnitude = velocity.abs();
    let pixels = magnitude.floor() as i32 + i32::from(fractional_pixel_due(magnitude, tick));
    pixels * if velocity < 0.0 { -1 } else { 1 }
}

pub(crate) fn at_rest(speed: f64) -> bool {
    speed.abs() < 0.1
}

pub(crate) fn floor_friction(speed: f64, friction: f64) -> f64 {
    if at_rest(speed) {
        0.0
    } else {
        speed * friction
    }
}

pub(crate) fn nudge_from_walls(pos: &mut Vec2, left: bool, right: bool) {
    match (left, right) {
        (true, false) => pos.x += 1.0,
        (false, true) => pos.x -= 1.0,
        _ => {}
    }
}

// Moving solids keep the scheduled distance in f64, including signed zero.
pub(crate) fn scheduled_delta(speed: f64, tick: u64) -> f64 {
    let magnitude = speed.abs();
    let extra = f64::from(fractional_pixel_due(magnitude, tick));
    (magnitude.floor() + extra) * speed.signum()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct BodyContacts {
    pub left: bool,
    pub right: bool,
    pub top: bool,
    pub bottom: bool,
}

#[derive(Default)]
pub(crate) struct BlockedAxes {
    pub x: bool,
    pub y: bool,
}

pub(crate) struct SolidLines<'a> {
    world: &'a World,
    excluded: u64,
    active_solids: Option<Vec<&'a Entity>>,
}

impl<'a> SolidLines<'a> {
    pub(crate) fn new(world: &'a World, excluded: u64) -> Self {
        Self {
            world,
            excluded,
            active_solids: None,
        }
    }

    pub(crate) fn indexed(world: &'a World, excluded: u64) -> Self {
        let solids = world.active_family_entities("oSolid", Some(excluded));
        Self {
            active_solids: Some(solids.collect()),
            ..Self::new(world, excluded)
        }
    }

    pub(crate) fn line(&self, first: Vec2, second: Vec2) -> bool {
        let Some(solids) = &self.active_solids else {
            return self.world.solid_line_except(first, second, self.excluded);
        };
        self.world
            .tiles_line_active_precision(first, second, "oSolid", CollisionPrecision::Precise)
            || solids.iter().any(|entity| {
                entity.collision_mask().intersects_axis_line(
                    first,
                    second,
                    CollisionPrecision::Precise,
                )
            })
    }

    fn column(&self, x: f64, top: f64, bottom: f64) -> bool {
        let x = x.round_ties_even();
        self.line(
            Vec2::new(x, top.round_ties_even()),
            Vec2::new(x, bottom.round_ties_even()),
        )
    }

    pub(crate) fn row(&self, bounds: Rect, y: f64) -> bool {
        let y = y.round_ties_even();
        self.line(
            Vec2::new(bounds.x.round_ties_even(), y),
            Vec2::new((bounds.x + bounds.w - 1.0).round_ties_even(), y),
        )
    }

    pub(crate) fn side_at(&self, bounds: Rect, x: f64) -> bool {
        self.column(x, bounds.y, bounds.y + bounds.h - 1.0)
    }

    pub(crate) fn left(&self, bounds: Rect) -> bool {
        self.side_at(bounds, bounds.x - 1.0)
    }

    pub(crate) fn right(&self, bounds: Rect) -> bool {
        self.side_at(bounds, bounds.x + bounds.w)
    }

    pub(crate) fn top(&self, bounds: Rect) -> bool {
        self.row(bounds, bounds.y - 1.0)
    }

    pub(crate) fn bottom(&self, bounds: Rect) -> bool {
        self.row(bounds, bounds.y + bounds.h)
    }

    pub(crate) fn contacts(&self, bounds: Rect) -> BodyContacts {
        BodyContacts {
            left: self.left(bounds),
            right: self.right(bounds),
            top: self.top(bounds),
            bottom: self.bottom(bounds),
        }
    }

    pub(crate) fn move_by(
        &self,
        entity: &mut Entity,
        dx: i32,
        dy: i32,
        bounds: impl Fn(&Entity) -> Rect,
    ) -> BlockedAxes {
        // Horizontal movement skips the top five pixels. Side contacts use the full height.
        let column = |b: Rect, x| self.column(x, b.y + 5.0, b.y + b.h - 1.0);
        move_pixels(entity, dx, dy, bounds, column, |b, y| self.row(b, y))
    }
}

pub(crate) fn move_pixels(
    entity: &mut Entity,
    dx: i32,
    dy: i32,
    bounds: impl Fn(&Entity) -> Rect,
    column: impl Fn(Rect, f64) -> bool,
    row: impl Fn(Rect, f64) -> bool,
) -> BlockedAxes {
    let mut blocked = BlockedAxes::default();
    for _ in 0..dx.unsigned_abs() {
        let b = bounds(entity);
        let x = if dx < 0 { b.x - 1.0 } else { b.x + b.w };
        if column(b, x) {
            blocked.x = true;
            break;
        }
        entity.pos.x += f64::from(dx.signum());
    }
    for _ in 0..dy.unsigned_abs() {
        let b = bounds(entity);
        let y = if dy < 0 { b.y - 1.0 } else { b.y + b.h };
        if row(b, y) {
            blocked.y = true;
            break;
        }
        entity.pos.y += f64::from(dy.signum());
    }
    blocked
}
