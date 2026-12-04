//! Ledge grabs and the duck-to-hang animation transition.

use crate::model::{Entity, Game, InputFrame, Player, PlayerState, Vec2, World};

use super::animation::character_sprite;
use super::injury::record_fall_time;
use super::ladders::duck_to_hang_ladder;
use super::probes::{ControllerContacts, ledge_point, solid_point};
use super::{
    CLIMBING_GLOVES, gm_round, grounded_state, has, platform_state, remember_platform_traits, set,
};

pub(super) fn duck_to_hang_end(game: &mut Game) {
    // Source move_snap(1, 8) snaps X before the ladder query and ledge offset.
    game.player.pos.x = gm_round(game.player.pos.x);
    let y = gm_round((game.player.pos.y + 16.0) / 8.0) * 8.0;
    let point = Vec2::new(game.player.pos.x + f64::from(game.player.facing) * 8.0, y);
    let ladder = duck_to_hang_ladder(game, point);
    let canonical = platform_state::canonical(game);
    let p = &mut game.player;
    if canonical {
        set(p, "duck_to_hang", 0.0);
    }
    // Animation End writes the platform state without clearing the independent
    // stunned flag. Preserve a zero-timer automatic throw before replacing its enum.
    let stunned = p.is_stunned();
    p.vel = Vec2::default();
    set(p, "xAcc", 0.0);
    set(p, "yAcc", 0.0);
    set(p, "source_stunned", f64::from(stunned));
    p.pos.y = y;
    if let Some(ladder) = ladder {
        p.pos.x = ladder.x;
        platform_state::assign(p, platform_state::State::Climbing, canonical);
    } else {
        p.pos.x += if p.facing < 0 { -5.0 } else { 6.0 };
        p.facing = -p.facing;
        platform_state::assign(p, platform_state::State::Hanging, canonical);
    }
    p.previous_pos = p.pos;
    if canonical && matches!(p.state, PlayerState::Stunned | PlayerState::Dead) {
        platform_state::capture(p, true);
    } else {
        remember_platform_traits(p);
    }
    // The source callback changes movement state, leaving sprite/index/speed
    // untouched until characterSprite runs during the following Step.
    set(p, "duck_to_hang", 0.0);
    set(p, "gravity", 0.0);
    record_fall_time(p, 0.0);
}

pub(super) fn arrow_ledge(w: &World, point: Vec2, arrow_order: &[u64]) -> bool {
    let upper = Vec2::new(point.x, point.y - 5.0);
    if !(ledge_point(w, upper, "oArrow")
        || ledge_point(w, Vec2::new(point.x, point.y - 6.0), "oArrow"))
        || ledge_point(w, Vec2::new(point.x, point.y - 9.0), "oArrow")
        || ledge_point(w, Vec2::new(point.x, point.y + 9.0), "oArrow")
    {
        return false;
    }
    // The point queries gate the attempt; nearest searches ALL active Arrows.
    // Strict comparison retains the source parent-array order for equal ties.
    let squared_distance = |entity: &Entity| {
        let dx = entity.pos.x - upper.x;
        let dy = entity.pos.y - upper.y;
        dx * dx + dy * dy
    };
    arrow_order
        .iter()
        .filter_map(|id| w.entity(*id))
        .filter(|entity| {
            entity.alive && entity.engine_active && crate::catalog::is_a(&entity.object, "oArrow")
        })
        .fold(None, |nearest: Option<&Entity>, entity| {
            if nearest.is_none_or(|current| squared_distance(entity) < squared_distance(current)) {
                Some(entity)
            } else {
                nearest
            }
        })
        // GML's numeric truth test uses the source-real 0.5 threshold.
        .is_some_and(|entity| entity.value("stuck") >= 0.5)
}

pub(super) fn grab_ledge(
    w: &World,
    p: &mut Player,
    input: &InputFrame,
    contacts: &ControllerContacts,
    cooldown: f64,
    arrows: &[u64],
) -> bool {
    let can_reach =
        !contacts.ceiling && cooldown == 0.0 && p.pos.y > 16.0 && !grounded_state(p.state);
    if !can_reach {
        return false;
    }
    let side_point =
        |direction: f64, offset: f64| Vec2::new(p.pos.x + direction * 9.0, p.pos.y + offset);
    let touches = |direction: f64, family: &str| {
        ledge_point(w, side_point(direction, -5.0), family)
            || ledge_point(w, side_point(direction, -6.0), family)
    };
    let ordinary = |direction: f64| {
        touches(direction, "oSolid")
            && !ledge_point(w, side_point(direction, -9.0), "oSolid")
            && !ledge_point(w, Vec2::new(p.pos.x, p.pos.y + 9.0), "oSolid")
    };
    // Preserve the source's complete predicate order, including its outer
    // Gloves branch. A failed right candidate must still try the left.
    let grab = if has(p, CLIMBING_GLOVES) && p.vel.y > 0.0 {
        (input.right && contacts.right && touches(1.0, "oSolid"))
            || (input.left && contacts.left && touches(-1.0, "oSolid"))
    } else {
        (input.right && contacts.right && touches(1.0, "oTree"))
            || (input.left && contacts.left && touches(-1.0, "oTree"))
            || (input.right && contacts.right && ordinary(1.0))
            || (input.left && contacts.left && ordinary(-1.0))
    };
    if grab {
        p.state = PlayerState::Hanging;
        p.pos.x = gm_round(p.pos.x);
        p.pos.y = gm_round(p.pos.y / 8.0) * 8.0;
        p.previous_pos = p.pos;
        p.vel.y = 0.0;
        return true;
    }
    if p.state == PlayerState::Falling && arrow_ledge(w, p.pos, arrows) {
        p.state = PlayerState::Hanging;
        p.vel.y = 0.0;
        set(p, "hanging_arrow", 1.0);
        return true;
    }
    false
}

pub(super) fn can_duck_to_hang(w: &World, p: &Player, input: &InputFrame) -> bool {
    p.state == PlayerState::Ducking
        && p.vel.x.abs() < 3.0
        && solid_point(w, Vec2::new(p.pos.x, p.pos.y + 9.0))
        && ((p.facing < 0
            && input.left
            && !solid_point(w, Vec2::new(p.pos.x - 1.0, p.pos.y + 9.0)))
            || (p.facing > 0
                && input.right
                && !solid_point(w, Vec2::new(p.pos.x + 1.0, p.pos.y + 9.0))))
}

pub(super) fn begin_duck_to_hang(game: &mut Game) {
    let p = &mut game.player;
    set(p, "duck_to_hang", 1.0);
    p.vel = Vec2::default();
    let sprite = character_sprite(p, "sDuckToHangL");
    p.set_sprite(sprite);
    p.animation = 0.0;
    p.set_image_speed(0.8);
    set(p, "source_platform_grounded", 0.0);
    set(p, "source_platform_climbing", 0.0);
    let direction = f64::from(p.facing);
    if let Some(id) = p.held {
        if let Some(held) = game.world.entity_mut(id) {
            // The ledge script adjusts the existing held origin before
            // scrDropItem; Crystal Skull inherits the Gold Idol type.
            if crate::catalog::is_a(&held.object, "oGoldIdol") {
                held.pos.y -= 8.0;
            }
        }
        crate::items::drop_held_with_velocity(game, Vec2::new(direction, -4.0));
    }
    // `with oMonkey` affects every active GRAB instance, including actors
    // outside their own Step viewport guard. It consumes no random draws.
    for monkey in &mut game.world.entities {
        if monkey.alive
            && monkey.engine_active
            && crate::catalog::is_a(&monkey.object, "oMonkey")
            && monkey.state == 7
        {
            monkey.vel = Vec2::new(direction, -4.0);
            monkey.state = 1;
            monkey.data.insert("vine_counter".into(), 20.0);
            monkey.data.insert("grab_counter".into(), 60.0);
        }
    }
}
