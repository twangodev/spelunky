//! Ledge grabs and the duck-to-hang animation transition.

use crate::dispatcher::Instance;
use crate::model::{Entity, Game, InputFrame, Player, PlayerState, Vec2, World};

use super::animation::play_duck_to_hang;
use super::injury::record_fall_time;
use super::ladders::duck_to_hang_ladder;
use super::probes::{ControllerContacts, solid_point};
use super::{
    CLIMBING_GLOVES, gm_round, grounded_state, has, platform_state, remember_platform_traits,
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
        p.set_value("duck_to_hang", 0.0);
    }
    // Animation End writes the platform state without clearing the independent
    // stunned flag. Preserve a zero-timer automatic throw before replacing its enum.
    let stunned = p.is_stunned();
    p.vel = Vec2::default();
    p.set_value("xAcc", 0.0);
    p.set_value("yAcc", 0.0);
    p.set_value("source_stunned", f64::from(stunned));
    p.pos.y = y;
    let state = if let Some(ladder) = ladder {
        p.pos.x = ladder.x;
        PlayerState::Climbing
    } else {
        p.pos.x += if p.facing < 0 { -5.0 } else { 6.0 };
        p.facing = -p.facing;
        PlayerState::Hanging
    };
    platform_state::assign(p, state, canonical);
    p.previous_pos = p.pos;
    if p.state == state {
        remember_platform_traits(p);
    }
    // The source callback changes movement state, leaving sprite/index/speed
    // untouched until characterSprite runs during the following Step.
    p.set_value("duck_to_hang", 0.0);
    p.set_value("gravity", 0.0);
    record_fall_time(p, 0.0);
}

fn handhold(w: &World, x: f64, y: f64, family: &str) -> bool {
    [5.0, 6.0]
        .into_iter()
        .any(|dy| w.point_family_active(Vec2::new(x, y - dy), family))
}

fn open_ledge(w: &World, center: Vec2, grip_x: f64, family: &str) -> bool {
    handhold(w, grip_x, center.y, family)
        && !w.point_family_active(Vec2::new(grip_x, center.y - 9.0), family)
        && !w.point_family_active(Vec2::new(center.x, center.y + 9.0), family)
}

pub(super) fn arrow_ledge(w: &World, point: Vec2, arrow_order: &[Instance]) -> bool {
    if !open_ledge(w, point, point.x, "oArrow") {
        return false;
    }
    let upper = Vec2::new(point.x, point.y - 5.0);
    // The point queries gate the attempt; nearest searches ALL active Arrows.
    // Strict comparison retains the source parent-array order for equal ties.
    let squared_distance = |entity: &Entity| {
        let dx = entity.pos.x - upper.x;
        let dy = entity.pos.y - upper.y;
        dx * dx + dy * dy
    };
    arrow_order
        .iter()
        .filter_map(|arrow| arrow.live_entity(w))
        .filter(|entity| entity.is_active_member_of("oArrow"))
        .reduce(|nearest, candidate| {
            if squared_distance(candidate) < squared_distance(nearest) {
                candidate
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
    arrows: &[Instance],
) -> bool {
    let can_reach =
        !contacts.ceiling && cooldown == 0.0 && p.pos.y > 16.0 && !grounded_state(p.state);
    if !can_reach {
        return false;
    }
    let mut grips = [
        (input.right && contacts.right, p.pos.x + 9.0),
        (input.left && contacts.left, p.pos.x - 9.0),
    ]
    .into_iter()
    .filter_map(|(pushing_wall, x)| pushing_wall.then_some(x));
    // Classic tries both tree sides before either ordinary ledge.
    let grab = if has(p, CLIMBING_GLOVES) && p.vel.y > 0.0 {
        grips.any(|x| handhold(w, x, p.pos.y, "oSolid"))
    } else {
        grips.clone().any(|x| handhold(w, x, p.pos.y, "oTree"))
            || grips.any(|x| open_ledge(w, p.pos, x, "oSolid"))
    };
    if grab {
        p.place_at(Vec2::new(gm_round(p.pos.x), gm_round(p.pos.y / 8.0) * 8.0));
    } else if p.state == PlayerState::Falling && arrow_ledge(w, p.pos, arrows) {
        p.set_value("hanging_arrow", 1.0);
    } else {
        return false;
    }
    p.state = PlayerState::Hanging;
    p.vel.y = 0.0;
    true
}

pub(super) fn can_duck_to_hang(w: &World, p: &Player, input: &InputFrame) -> bool {
    let steps_toward_ledge = (p.facing < 0 && input.left) || (p.facing > 0 && input.right);
    let floor_y = p.pos.y + 9.0;
    p.state == PlayerState::Ducking
        && p.vel.x.abs() < 3.0
        && steps_toward_ledge
        && solid_point(w, Vec2::new(p.pos.x, floor_y))
        && !solid_point(
            w,
            Vec2::new(p.pos.x + f64::from(p.facing.signum()), floor_y),
        )
}

pub(super) fn begin_duck_to_hang(game: &mut Game) {
    let p = &mut game.player;
    p.set_value("duck_to_hang", 1.0);
    p.vel = Vec2::default();
    play_duck_to_hang(p);
    platform_state::cache_traits(p, false, false);
    let launch = Vec2::new(f64::from(p.facing), -4.0);
    if let Some(id) = p.held {
        // Gold Idols and Crystal Skulls move up before the drop script.
        if let Some(held) = game.world.entity_mut(id)
            && crate::catalog::is_a(&held.object, "oGoldIdol")
        {
            held.pos.y -= 8.0;
        }
        crate::items::drop_held_with_velocity(game, launch);
    }
    // `with oMonkey` affects every active GRAB instance, including actors
    // outside their own Step viewport guard. It consumes no random draws.
    for monkey in game.world.active_family_entities_mut("oMonkey") {
        if monkey.state == 7 {
            monkey.vel = launch;
            monkey.state = 1;
            monkey.set_value("vine_counter", 20.0);
            monkey.set_value("grab_counter", 60.0);
        }
    }
}
