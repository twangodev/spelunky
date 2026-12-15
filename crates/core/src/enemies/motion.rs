//! Classic enemy body movement, contact probes, and stunned-body settlement.
use super::inherited;
pub(crate) use crate::movement::BodyContacts;
use crate::movement::{SolidLines, displacement};
use crate::{Entity, Game, Rect, Vec2, World};

pub(crate) fn center(e: &Entity) -> Vec2 {
    let b = e.bounds();
    Vec2::new(b.x + b.w / 2.0, b.y + b.h / 2.0)
}

/// Source isCollision*/getIdCollision* helpers explicitly request precise masks.
/// Direct collision_point(..., 0, ...) calls intentionally keep bbox queries.
/// isCollisionSolid: use the complete raw controller bounds, not a smooth
/// sprite rectangle. calculateCollisionBounds precedes the native query.
pub(crate) fn body_overlaps_solid(world: &World, e: &Entity) -> bool {
    let bounds = e.bounds();
    world.rectangle_family_except(
        Vec2::new(bounds.x, bounds.y),
        Vec2::new(bounds.x + bounds.w - 1.0, bounds.y + bounds.h - 1.0),
        "oSolid",
        Some(e.id),
        crate::CollisionPrecision::Precise,
    )
}

/// isCollisionLadder retains the reversed/equal cached inset arguments and
/// tests LadderTop before Ladder. The caller's whole sprite mask is not used.
pub(crate) fn body_overlaps_ladder(world: &World, e: &Entity) -> bool {
    let bounds = e.bounds();
    let first = Vec2::new(bounds.x + 8.0, bounds.y + 8.0);
    let second = Vec2::new(bounds.x + bounds.w - 8.0, bounds.y + bounds.h - 8.0);
    ["oLadderTop", "oLadder"].into_iter().any(|family| {
        world.rectangle_family_except(
            first,
            second,
            family,
            Some(e.id),
            crate::CollisionPrecision::Precise,
        )
    })
}

pub(crate) fn solid_mask(world: &World, r: Rect, excluded: u64) -> bool {
    // Every caller builds a one-pixel movement/contact probe corresponding to
    // isCollisionLeft/Right/Top/Bottom. Preserve the source's independent
    // endpoint rounding and hierarchy lookup; an engine `solid` flag and the
    // held state do not change membership in an explicit oSolid query.
    world.solid_line_except(
        Vec2::new(r.x.round_ties_even(), r.y.round_ties_even()),
        Vec2::new(
            (r.x + r.w - 1.0).round_ties_even(),
            (r.y + r.h - 1.0).round_ties_even(),
        ),
        excluded,
    )
}

pub(crate) struct BodyMotion {
    pub hit_wall: bool,
    pub grounded: bool,
}

enum VerticalContact {
    Stop,
    KeepVelocity,
}

/// Classic moveTo resolves X first. Enemy bodies can neither push moveable
/// solids nor land on platforms.
pub(crate) fn move_body(world: &World, e: &mut Entity, gravity: f64) -> BodyMotion {
    resolve_body_motion(world, e, gravity, VerticalContact::Stop)
}

/// Source moveTo resolves position before gravity, leaving velocity resets to callers.
pub(crate) fn move_body_preserving_velocity(
    world: &World,
    e: &mut Entity,
    gravity: f64,
) -> BodyMotion {
    resolve_body_motion(world, e, gravity, VerticalContact::KeepVelocity)
}

fn resolve_body_motion(
    world: &World,
    e: &mut Entity,
    gravity: f64,
    vertical_contact: VerticalContact,
) -> BodyMotion {
    let time = e.value("simulation_tick") as u64;
    let dx = displacement(e.vel.x, time);
    let dy = displacement(e.vel.y, time);
    let stop_on_contact = matches!(vertical_contact, VerticalContact::Stop);
    let mut hit_wall = false;
    for _ in 0..dx.unsigned_abs() {
        let b = e.bounds();
        let x = if dx < 0 { b.x - 1.0 } else { b.x + b.w };
        // The horizontal movement strip starts five pixels below the top;
        // full side contacts in body_contacts include those pixels.
        if solid_mask(
            world,
            Rect::new(x, b.y + 5.0, 1.0, (b.h - 5.0).max(1.0)),
            e.id,
        ) {
            hit_wall = true;
            break;
        }
        e.pos.x += f64::from(dx.signum());
    }
    let mut vertical_speed = e.vel.y;
    for _ in 0..dy.unsigned_abs() {
        let b = e.bounds();
        let y = if dy < 0 { b.y - 1.0 } else { b.y + b.h };
        if solid_mask(world, Rect::new(b.x, y, b.w, 1.0), e.id) {
            if stop_on_contact {
                vertical_speed = 0.0;
            }
            break;
        }
        e.pos.y += f64::from(dy.signum());
    }
    let b = e.bounds();
    let feet = Rect::new(b.x, b.y + b.h, b.w, 1.0);
    let grounded = solid_mask(world, feet, e.id);
    e.vel.y = if stop_on_contact && grounded && dy >= 0 {
        0.0
    } else {
        let gravity = if !stop_on_contact || gravity > 0.0 {
            inherited::gravity(e, gravity)
        } else {
            gravity
        };
        (vertical_speed + gravity).min(10.0)
    };
    BodyMotion { hit_wall, grounded }
}

pub(crate) fn steer_toward(e: &mut Entity, target: Vec2, speed: f64) {
    let origin = center(e);
    let distance = origin.distance(target);
    if distance > 0.0 {
        e.vel = Vec2::new(
            (target.x - origin.x) / distance * speed,
            (target.y - origin.y) / distance * speed,
        );
    } else {
        e.vel = Vec2::default();
    }
    e.facing = if target.x < origin.x { -1 } else { 1 };
}

pub(super) fn side_contact(world: &World, e: &Entity, facing: i8) -> bool {
    let b = e.bounds();
    let x = if facing < 0 { b.x - 1.0 } else { b.x + b.w };
    side_contact_at(world, e.id, b, x)
}

pub(super) fn side_contact_at(world: &World, id: u64, bounds: Rect, x: f64) -> bool {
    SolidLines::new(world, id).side_at(bounds, x)
}

/// Capture the source isCollision*(1) lines before AI and scrCheckCollisions
/// change the receiver's bounds. Query active oSolid descendants, including held ones.
pub(crate) fn body_contacts(world: &World, e: &Entity) -> BodyContacts {
    SolidLines::new(world, e.id).contacts(e.bounds())
}

/// scrCheckCollisions consumes the flags captured before narrowing the body.
pub(crate) fn settle_body(e: &mut Entity, contacts: BodyContacts, impact_y: f64) {
    let BodyContacts {
        left,
        right,
        top,
        bottom,
    } = contacts;
    // moveTo changes position only; keep the caller's post-gravity yVel
    // even when its displacement was blocked against a ceiling.
    e.vel.y = impact_y;
    e.set_movement_bounds([2.0, 6.0, 14.0, 16.0]);
    if left && !right {
        e.pos.x += 1.0;
    } else if right {
        e.pos.x -= 1.0;
    }
    if left || right {
        e.vel.x *= -0.5;
    }
    if top && !bottom {
        e.pos.y += 1.0;
    } else if bottom {
        e.vel.y = if impact_y > 1.0 {
            -impact_y * 0.5
        } else if impact_y.abs() < 1.0 {
            0.0
        } else {
            impact_y
        };
        e.vel.x = crate::movement::floor_friction(e.vel.x, 0.3);
    }
}

// Check for rest before friction. Credit waits for the next DEAD branch.
pub(super) fn settle_stunned(e: &mut Entity, contacts: BodyContacts, impact_y: f64) {
    settle_body(e, contacts, impact_y);
    if e.vel == Vec2::default() && e.health < 1 {
        e.state = 99;
    }
}

pub(super) fn apply_body_friction(e: &mut Entity) {
    e.vel.x = (e.vel.x.abs() - 0.1).max(0.0) * e.vel.x.signum();
    if e.vel.x.abs() < 0.5 {
        e.vel.x = 0.0;
    }
}

// Classic applies gravity after moving and checking contacts.
pub(super) fn move_walker(world: &World, e: &mut Entity, max_y: f64) -> (BodyMotion, BodyContacts) {
    let gravity = if e.held {
        0.0
    } else {
        inherited::gravity(e, 0.6)
    };
    let impact_y = (e.vel.y + gravity).min(max_y);
    let motion = move_body(world, e, gravity);
    let contacts = body_contacts(world, e);
    e.vel.y = impact_y;
    (motion, contacts)
}

pub(super) fn walker_crushed(world: &World, e: &Entity) -> bool {
    (e.state >= 98 || !e.held)
        && world.active_solid_at(e.pos.offset(8.0, if e.state >= 98 { 12.0 } else { 8.0 }))
}

pub(super) fn check_boss_crush(world: &World, e: &mut Entity) {
    let center = e.pos.offset(16.0, 16.0);
    if world.active_solid_at(center) {
        e.health = 0;
    }
}

pub(super) fn scatter_boss_debris(game: &mut Game, e: &Entity, blood_count: u32, bone_y: f64) {
    // Even the bloodless Tomb Lord rolls both coordinates. Each Bone Create
    // consumes its own RNG before the next origin is drawn.
    let blood_pos = Vec2::new(
        e.pos.x + 14.0 + f64::from(game.rng.range(5)),
        e.pos.y + 14.0 + f64::from(game.rng.range(5)),
    );
    super::create_blood(game, e, blood_pos, blood_count);
    for _ in 0..4 {
        let pos = Vec2::new(
            e.pos.x + 14.0 + f64::from(game.rng.range(5)),
            e.pos.y + bone_y + f64::from(game.rng.range(7)),
        );
        game.spawn("oBone", pos);
    }
}

// Classic 1.1 collision_point (0x55C044) compares both flags with 0.5.
// Patrols pass -1, -1 for active bounding boxes including the caller.
fn patrol_solid(world: &World, e: &Entity, direction: i8, y: f64) -> bool {
    let x = e.pos.x + if direction < 0 { -1.0 } else { 16.0 };
    world.active_solid_at(Vec2::new(x, y))
}

pub(super) fn floor_ahead(world: &World, e: &Entity, direction: i8) -> bool {
    patrol_solid(world, e, direction, e.pos.y + 16.0)
}

pub(super) fn wall_ahead(world: &World, e: &Entity, direction: i8) -> bool {
    patrol_solid(world, e, direction, e.pos.y)
}

pub(super) fn patrol_between_ledges(world: &World, e: &mut Entity) {
    let left_wall = wall_ahead(world, e, -1);
    let left_floor = floor_ahead(world, e, -1);
    let right_wall = wall_ahead(world, e, 1);
    let right_floor = floor_ahead(world, e, 1);
    if e.facing < 0 && !left_wall && !left_floor {
        e.facing = 1;
    } else if e.facing > 0 && !right_wall && !right_floor {
        e.facing = -1;
    }
    if (left_wall || !left_floor) && (right_wall || !right_floor) {
        e.facing = if left_wall { 1 } else { -1 };
        e.vel.x = 0.0;
    } else {
        e.vel.x = f64::from(e.facing);
    }
}

pub(super) fn idle_wall(world: &World, e: &Entity) -> bool {
    wall_ahead(world, e, -1) || wall_ahead(world, e, 1)
}

pub(super) fn idle_walker(game: &mut Game, e: &mut Entity, grounded: bool, ceiling: bool) {
    if grounded && idle_wall(&game.world, e) {
        e.vel = Vec2::new(f64::from(e.facing), -6.0);
        e.timer = e.timer.saturating_sub(10);
    }
    if e.vel.y < 0.0 && ceiling {
        e.vel.y = 0.0;
    }
    if grounded {
        e.timer = e.timer.saturating_sub(1);
    }
    if e.timer == 0 {
        e.facing = super::random_facing(game);
        e.state = 1;
    }
}

pub(super) enum StunPose {
    Stunned,
    Bounce,
    Fall,
    HitMoving,
    HitStill,
}

pub(super) fn stun_pose(e: &Entity, bounced: bool) -> StunPose {
    match (e.vel.x == 0.0 && e.health > 0, bounced) {
        (true, _) => StunPose::Stunned,
        (_, true) if e.vel.y < 0.0 => StunPose::Bounce,
        (_, true) => StunPose::Fall,
        _ if e.vel.x.abs() > 0.0 => StunPose::HitMoving,
        _ => StunPose::HitStill,
    }
}

pub(super) fn stun_landing(game: &mut Game, e: &mut Entity, grounded: bool) {
    if grounded && e.value("bounced") == 0.0 {
        e.data.insert("bounced".into(), 1.0);
        super::create_blood(game, e, e.pos.offset(8.0, 8.0), 1);
    }
}

pub(super) fn stun_expired(e: &mut Entity, grounded: bool) -> bool {
    if !grounded && !e.held {
        return false;
    }
    if e.timer == 0 {
        return true;
    }
    e.timer -= 1;
    false
}

// These wakeups release the player even if their held ID has changed.
pub(super) fn wake_when_supported(game: &mut Game, e: &mut Entity, grounded: bool) -> bool {
    if !stun_expired(e, grounded) || e.health <= 0 {
        return false;
    }
    e.state = 0;
    if e.held {
        e.held = false;
        game.player.held = None;
        game.player.pickup_item_type.clear();
    }
    true
}

pub(super) fn apply_walking_friction(e: &mut Entity) {
    if e.vel.x > 0.0 {
        e.vel.x -= 0.1;
    } else if e.vel.x < 0.0 {
        e.vel.x += 0.1;
    }
    if e.vel.x.abs() < 0.5 {
        e.vel.x = 0.0;
    }
}

pub(super) fn solid_below(world: &World, e: &Entity) -> bool {
    let b = e.bounds();
    solid_mask(world, Rect::new(b.x, b.y + b.h, b.w, 1.0), e.id)
}

pub(super) fn solid_above(world: &World, e: &Entity) -> bool {
    let b = e.bounds();
    solid_mask(world, Rect::new(b.x, b.y - 1.0, b.w, 1.0), e.id)
}
