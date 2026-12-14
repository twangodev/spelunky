//! Character sprites and the Player's animation, Draw and End Step callbacks.

use crate::model::{Game, InputFrame, Player, PlayerState, Vec2, World};

use super::ledges::duck_to_hang_end;
use super::probes::{ledge_point, solid_point};
use super::{grounded_state, has, platform_state, set, value};

/// Dispatch oPlayer1's Animation End after the engine has advanced and wrapped
/// image_index. The controller never advances animation during Step.
pub fn animation_end(game: &mut Game) {
    match game.player.sprite.as_str() {
        "sAttackLeft" | "sDamselAttackL" | "sTunnelAttackL" => {
            game.player.attack_timer = 0;
            game.player.data.remove("whip_elapsed");
            if let Some(held) = game.player.held.and_then(|id| game.world.entity_mut(id)) {
                held.data.insert("visible".into(), 1.0);
                held.data.insert("hidden".into(), 0.0);
            }
            crate::characters::animation_end(game);
        }
        "sDuckToHangL" | "sDamselDtHL" | "sTunnelDtHL" => {
            duck_to_hang_end(game);
        }
        _ if game.player.is_exiting() => {
            crate::ending::player_animation_end(game);
        }
        _ => {}
    }
}

/// characterDrawEvent writes image_xscale in the authoritative Draw phase,
/// after automatic Collision. Physical presentation frames only read it.
pub(crate) fn draw_event(game: &mut Game) {
    let scale = if game.player.facing > 0 { -1.0 } else { 1.0 };
    set(&mut game.player, "image_xscale", scale);
}

/// oPlayer1's separate End Step event runs after automatic Collision. It
/// restores held-item drawing depth and repairs an interrupted ledge animation.
pub(crate) fn end_step(game: &mut Game) {
    let canonical = platform_state::canonical(game);
    let p = &game.player;
    let climbing = platform_state::prelude_climbing(p, canonical);
    let depth = if climbing && has(p, &["Cape", "cape", "Jetpack", "jetpack", "Jet Pack"]) {
        51.0
    } else {
        0.0
    };
    if let Some(held) = p.held.and_then(|id| game.world.entity_mut(id)) {
        held.data.insert("depth".into(), depth);
    }
    let p = &mut game.player;
    if value(p, "duck_to_hang", 0.0) > 0.0
        && !matches!(
            p.sprite.as_str(),
            "sDuckToHangL" | "sDamselDtHL" | "sTunnelDtHL"
        )
    {
        set(p, "duck_to_hang", 0.0);
        // Classic's state=STANDING leaves its independent dead/stunned flags
        // intact. Keep the port's enum representation of those flags as well,
        // including enemy throws whose stun timer is zero.
        if canonical {
            platform_state::assign(p, platform_state::State::Standing, true);
        } else if !matches!(p.state, PlayerState::Stunned | PlayerState::Dead) {
            p.state = PlayerState::Standing;
        }
        platform_state::cache_traits(p, true, false);
    }
}

pub(super) fn play_duck_to_hang(p: &mut Player) {
    p.set_sprite(character_sprite(p, "sDuckToHangL"));
    p.animation = 0.0;
    p.set_image_speed(0.8);
}

pub(super) fn animate(p: &mut Player, input: &InputFrame, w: &World) {
    // The -6 falling mask belongs to movement only. Even a whipping character
    // restores its full mask and records controller history while retaining its sprite.
    let fast = p.vel.x.abs() >= 4.0;
    let half_width = if fast && grounded_state(p.state) {
        8.0
    } else {
        5.0
    };
    set(p, "collision_top", -8.0);
    set(p, "collision_half_width", half_width);
    if value(p, "duck_to_hang", 0.0) > 0.0 {
        play_duck_to_hang(p);
    } else if p.attack_timer > 0 {
        // Starting an attack later in this Step overrides the first frame to 0.6.
        p.set_image_speed(1.0);
    } else {
        movement_sprite(p, input, w, fast);
    }
    remember_controller_history(p);
}

fn movement_sprite(p: &mut Player, input: &InputFrame, w: &World, fast: bool) {
    let mut speed = p.image_speed();
    let name = match p.state {
        PlayerState::Standing => {
            if solid_point(w, Vec2::new(p.pos.x - 2.0, p.pos.y + 9.0)) {
                "sStandLeft"
            } else {
                speed = 0.6;
                "sWhoaLeft"
            }
        }
        PlayerState::Running => {
            speed = p.vel.x.abs() * 0.1 + 0.1;
            if input.up { "sLookRunL" } else { "sRunLeft" }
        }
        PlayerState::Ducking => {
            if p.vel.x == 0.0 {
                "sDuckLeft"
            } else if p.vel.x.abs() < 3.0 {
                "sCrawlLeft"
            } else {
                "sRunLeft"
            }
        }
        PlayerState::LookingUp => {
            speed = p.vel.x.abs() * 0.1 + 0.1;
            if p.vel.x == 0.0 {
                "sLookLeft"
            } else if value(p, "character_tunnelman", 0.0) > 0.0 {
                // Tunnel Man's LOOKING_UP branch differs from RUNNING with Up.
                "sRunLeft"
            } else {
                "sLookRunL"
            }
        }
        PlayerState::Jumping => "sJumpLeft",
        PlayerState::Falling => {
            if value(p, "fall_state_ticks", 2.0) >= 2.0 {
                "sFallLeft"
            } else {
                crate::catalog::sprite_key(&p.sprite).unwrap_or("sJumpLeft")
            }
        }
        PlayerState::Hanging => "sHangLeft",
        PlayerState::Climbing => {
            speed = p.vel.x.hypot(p.vel.y) * 0.4;
            // characterSprite186 queries the active oRope family only.
            if ledge_point(w, p.pos, "oRope") {
                if input.down { "sClimbUp3" } else { "sClimbUp2" }
            } else {
                "sClimbUp"
            }
        }
        PlayerState::Stunned => {
            speed = 0.4;
            "sStunL"
        }
        PlayerState::Dead => "sDieL",
    };
    let pushing = value(p, "push_timer", 0.0) > 20.0 && p.state != PlayerState::Climbing;
    p.set_sprite(character_sprite(
        p,
        if pushing { "sPushLeft" } else { name },
    ));
    p.set_image_speed(if fast { 1.0 } else { speed.min(1.0) });
}

/// Equivalent to the source's statePrev/statePrevPrev for its three-FALLING
/// sprite gate. Only completed character controllers record this history;
/// dead, stunned, inactive, exiting and already-DUCKTOHANG Steps leave it alone.
/// A fresh character initializes both previous states to FALLING, hence two
/// completed FALLING states when the cache is absent after Create/reset.
fn remember_controller_history(p: &mut Player) {
    let fall_count = if p.state == PlayerState::Falling {
        value(p, "fall_state_ticks", 2.0) + 1.0
    } else {
        0.0
    };
    set(p, "fall_state_ticks", fall_count);
}

pub(super) fn character_sprite(p: &Player, name: &'static str) -> &'static str {
    let (damsel, tunnelman) = match name {
        "sStandLeft" => ("sDamselLeft", "sTunnelLeft"),
        "sWhoaLeft" => ("sDamselWhoaL", "sTunnelWhoaL"),
        "sRunLeft" => ("sDamselRunL", "sTunnelRunL"),
        "sLookRunL" => ("sDamselRunL", "sTunnelLookRunL"),
        "sDuckLeft" => ("sDamselDuckL", "sTunnelDuckL"),
        "sCrawlLeft" => ("sDamselCrawlL", "sTunnelCrawlL"),
        "sLookLeft" => ("sDamselLookL", "sTunnelLookL"),
        "sJumpLeft" => ("sDamselDieLR", "sTunnelJumpL"),
        "sFallLeft" | "sDieLFall" => ("sDamselFallL", "sTunnelFallL"),
        "sHangLeft" => ("sDamselHangL", "sTunnelHangL"),
        "sPushLeft" => ("sDamselPushL", "sTunnelPushL"),
        "sDuckToHangL" => ("sDamselDtHL", "sTunnelDtHL"),
        "sClimbUp" => ("sDamselClimb", "sTunnelClimb"),
        "sClimbUp2" => ("sDamselClimb2", "sTunnelClimb2"),
        "sClimbUp3" => ("sDamselClimb3", "sTunnelClimb3"),
        "sDieL" => ("sDamselDieL", "sTunnelDieL"),
        "sStunL" => ("sDamselStunL", "sTunnelStunL"),
        "sDieLBounce" => ("sDamselBounceL", "sTunnelLBounce"),
        "sDieLL" => ("sDamselDieLL", "sTunnelDieLL"),
        "sDieLR" => ("sDamselDieLR", "sTunnelDieLR"),
        _ => return name,
    };
    if value(p, "character_tunnelman", 0.0) > 0.0 {
        tunnelman
    } else if value(p, "character_damsel", 0.0) > 0.0 {
        damsel
    } else {
        name
    }
}
