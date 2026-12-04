//! Character sprites and the Player's animation, Draw and End Step callbacks.

use crate::model::{Game, InputFrame, Player, PlayerState, Vec2, World};

use super::ledges::duck_to_hang_end;
use super::probes::{ledge_point, solid_point};
use super::{grounded_state, has, platform_state, set, source_climbing, value};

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
        "sPExit" | "sDamselExit" | "sTunnelExit" => {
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
    let climbing = if canonical {
        source_climbing(game)
    } else {
        p.state == PlayerState::Climbing
            || (matches!(p.state, PlayerState::Stunned | PlayerState::Dead)
                && value(p, "source_platform_climbing", 0.0) != 0.0)
    };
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
        set(p, "source_platform_grounded", 1.0);
        set(p, "source_platform_climbing", 0.0);
    }
}
pub(super) fn animate(p: &mut Player, input: &InputFrame, w: &World) {
    // The engine restores its collision mask even while characterSprite skips
    // a whipping character. Attack animation ownership must not skip this.
    set(p, "collision_top", -8.0);
    set(
        p,
        "collision_half_width",
        if p.vel.x.abs() >= 4.0 && grounded_state(p.state) {
            8.0
        } else {
            5.0
        },
    );
    if value(p, "duck_to_hang", 0.0) > 0.0 {
        p.set_sprite(character_sprite(p, "sDuckToHangL"));
        p.animation = 0.0;
        p.set_image_speed(0.8);
        remember_controller_history(p);
        return;
    }
    if p.attack_timer > 0 {
        // characterStepEvent restores this on every whipping Step. The attack
        // start later in that Step overrides it to 0.6 for its first frame.
        p.set_image_speed(1.0);
        // characterSprite skips whipping, but characterStepEvent1008-1009
        // still records the platform state before the following controller.
        remember_controller_history(p);
        return;
    }
    let mut speed = p.image_speed();
    let name = match p.state {
        PlayerState::Standing => {
            if !solid_point(w, Vec2::new(p.pos.x - 2.0, p.pos.y + 9.0)) {
                speed = 0.6;
                "sWhoaLeft"
            } else {
                "sStandLeft"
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
            let count = value(p, "fall_state_ticks", 2.0);
            if count >= 2.0 {
                "sFallLeft"
            } else if crate::catalog::sprite_def(&p.sprite).is_none() {
                "sJumpLeft"
            } else {
                p.sprite.as_str()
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
    }
    .to_owned();
    if p.vel.x.abs() >= 4.0 {
        speed = 1.0;
        if grounded_state(p.state) {
            set(p, "collision_half_width", 8.0);
        }
    }
    // characterStepEvent resets the falling upper bound after moving; its -6
    // bound is specifically a movement-phase mask, not the next tick's mask.
    set(p, "collision_top", -8.0);
    let name = character_sprite(
        p,
        if value(p, "push_timer", 0.0) > 20.0 && p.state != PlayerState::Climbing {
            "sPushLeft"
        } else {
            &name
        },
    )
    .to_owned();
    p.set_sprite(&name);
    p.set_image_speed(speed.min(1.0));
    remember_controller_history(p);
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

pub(super) fn character_sprite<'a>(p: &Player, name: &'a str) -> &'a str {
    if value(p, "character_tunnelman", 0.0) > 0.0 {
        match name {
            "sStandLeft" => "sTunnelLeft",
            "sWhoaLeft" => "sTunnelWhoaL",
            "sRunLeft" => "sTunnelRunL",
            "sLookRunL" => "sTunnelLookRunL",
            "sDuckLeft" => "sTunnelDuckL",
            "sCrawlLeft" => "sTunnelCrawlL",
            "sLookLeft" => "sTunnelLookL",
            "sJumpLeft" => "sTunnelJumpL",
            "sFallLeft" | "sDieLFall" => "sTunnelFallL",
            "sHangLeft" => "sTunnelHangL",
            "sPushLeft" => "sTunnelPushL",
            "sDuckToHangL" => "sTunnelDtHL",
            "sClimbUp" => "sTunnelClimb",
            "sClimbUp2" => "sTunnelClimb2",
            "sClimbUp3" => "sTunnelClimb3",
            "sDieL" => "sTunnelDieL",
            "sStunL" => "sTunnelStunL",
            "sDieLBounce" => "sTunnelLBounce",
            "sDieLL" => "sTunnelDieLL",
            "sDieLR" => "sTunnelDieLR",
            _ => name,
        }
    } else if value(p, "character_damsel", 0.0) > 0.0 {
        match name {
            "sStandLeft" => "sDamselLeft",
            "sWhoaLeft" => "sDamselWhoaL",
            "sRunLeft" | "sLookRunL" => "sDamselRunL",
            "sDuckLeft" => "sDamselDuckL",
            "sCrawlLeft" => "sDamselCrawlL",
            "sLookLeft" => "sDamselLookL",
            "sJumpLeft" | "sDieLR" => "sDamselDieLR",
            "sFallLeft" | "sDieLFall" => "sDamselFallL",
            "sHangLeft" => "sDamselHangL",
            "sPushLeft" => "sDamselPushL",
            "sDuckToHangL" => "sDamselDtHL",
            "sClimbUp" => "sDamselClimb",
            "sClimbUp2" => "sDamselClimb2",
            "sClimbUp3" => "sDamselClimb3",
            "sDieL" => "sDamselDieL",
            "sStunL" => "sDamselStunL",
            "sDieLBounce" => "sDamselBounceL",
            "sDieLL" => "sDamselDieLL",
            _ => name,
        }
    } else {
        name
    }
}
