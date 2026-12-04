//! Classic's 30 Hz character controller.
//!
//! Constants and ordering follow `characterCreateEvent`, `characterStepEvent`,
//! `moveTo`, and `oPlayer1`'s Step event in the archived 1.1 source. In particular,
//! ordinary gravity is 1 (the separate stunned/dead controller starts at 0.6),
//! and fractional movement is scheduled against the global tick, not accumulated.
use crate::model::*;
mod alarms;
mod animation;
mod injury;
mod ladders;
mod ledges;
mod motion;
mod platform_state;
mod probes;

pub use alarms::alarm;
pub(crate) use alarms::initialize_level_alarms;
pub use animation::animation_end;
pub(crate) use animation::{draw_event, end_step};
pub use injury::collision;
pub(crate) use injury::{late_hurt_step, script_player_blood};

use animation::animate;
use injury::{active_prelude, prepare_step, record_fall_time, stunned_tick};
use ladders::{
    climbing_ladder_point, ladder_place, ladder_segment_at, ordered_ladder_segment_at,
    source_ladder_at,
};
use motion::{apply_ball_tether, slope_move};
use probes::{ControllerContacts, Side, StepReceivers, below, edge, ledge_point, object_at, water};

#[cfg(test)]
use injury::{environmental_prelude, swimming_without_lava};
#[cfg(test)]
use ledges::arrow_ledge;
#[cfg(test)]
use motion::{displacement, move_by};
#[cfg(test)]
use probes::{
    bounds_at, collision_rect, collision_rect_precision, platform, precise_line, precise_rect,
    solid, solid_point,
};

pub use platform_state::source_climbing;
pub(crate) use platform_state::{
    assign_platform, enter_dead, enter_stunned, revive, source_airborne, source_ducking,
    source_falling, source_grounded as source_platform_grounded, source_hanging,
};

const JUMP_TICKS: u32 = 10;
const ASSIST_TICKS: u32 = 3;
const CLIMBING_GLOVES: &[&str] = &["Climbing Gloves", "Gloves", "gloves"];

fn value(p: &Player, key: &str, default: f64) -> f64 {
    p.data.get(key).copied().unwrap_or(default)
}
fn set(p: &mut Player, key: &str, n: f64) {
    p.data.insert(key.into(), n);
}
/// The character controller samples this before movement; item actions read
/// the same source variable later in oPlayer1's Step, without another query.
pub(crate) fn cached_col_top(player: &Player) -> bool {
    value(player, "colTop", 0.0) != 0.0
}

fn has(p: &Player, names: &[&str]) -> bool {
    names.iter().any(|name| p.has(name))
}
fn grounded_state(s: PlayerState) -> bool {
    matches!(
        s,
        PlayerState::Standing
            | PlayerState::Running
            | PlayerState::Ducking
            | PlayerState::LookingUp
    )
}
/// Source ON_GROUND is a platform state, independently of geometric support.
pub(crate) fn source_grounded(p: &Player) -> bool {
    if matches!(p.state, PlayerState::Stunned | PlayerState::Dead) {
        value(p, "source_platform_grounded", 0.0) != 0.0
    } else {
        grounded_state(p.state) && value(p, "duck_to_hang", 0.0) == 0.0
    }
}
fn airborne(s: PlayerState) -> bool {
    matches!(s, PlayerState::Jumping | PlayerState::Falling)
}
fn remember_platform_traits(p: &mut Player) {
    set(
        p,
        "source_platform_grounded",
        f64::from(grounded_state(p.state) && value(p, "duck_to_hang", 0.0) == 0.0),
    );
    set(
        p,
        "source_platform_climbing",
        f64::from(p.state == PlayerState::Climbing),
    );
}

fn gm_round(n: f64) -> f64 {
    // GameMaker rounds exact halves to the nearest even integer.
    n.round_ties_even()
}

/// Advance exactly one authoritative Classic tick. Presentation interpolation
/// belongs to the host; this function never accepts a frame delta.
pub fn tick(game: &mut Game, input: &InputFrame) {
    // Direct controller callers retain held-transition inference. Game::step
    // already normalized this actual frame before all dispatcher/state guards.
    let frame = game.normalize_direction_releases(input);
    let frame = game.normalize_action_edges(&frame);
    let input = &frame;
    let engine_time = game.engine_time();
    prepare_step(game);
    if game.state == RunState::Dead {
        enter_dead(game);
    }
    let damsel = game.flags.contains("character_damsel");
    let tunnelman = game.flags.contains("character_tunnelman");
    let p = &mut game.player;
    set(p, "character_damsel", f64::from(damsel));
    set(p, "character_tunnelman", f64::from(tunnelman));
    let active = value(p, "active", 1.0) != 0.0;
    if active {
        active_prelude(game);
    }
    // HistoricalV1 retains its earlier tile-first climbing point adapter.
    let source_ladder_queries =
        game.generation_revision == crate::GenerationRevision::SourceClassicV2;
    let receivers = StepReceivers::capture(game, input, source_ladder_queries);
    let p = &mut game.player;
    if p.state == PlayerState::Dead || p.is_stunned() {
        // Source keeps its platform state separate from dead/stunned. The
        // skipped active controller forces STANDING only after the fall
        // prelude, so retain the preceding tick's trait for first-hit onset.
        if active {
            if source_ladder_queries {
                let state = platform_state::read(p, true);
                if !matches!(
                    state,
                    Some(platform_state::State::Ducking | platform_state::State::DuckToHang)
                ) {
                    platform_state::assign(p, platform_state::State::Standing, true);
                }
            } else {
                let standing = value(p, "duck_to_hang", 0.0) == 0.0;
                set(p, "source_platform_grounded", f64::from(standing));
                set(p, "source_platform_climbing", 0.0);
            }
        }
        crate::items::release_held_before_stunned_motion(game);
        let retain_ducking = source_ladder_queries && source_ducking(game);
        stunned_tick(
            &mut game.world,
            &mut game.player,
            engine_time,
            source_ladder_queries,
            retain_ducking,
            &receivers.solids,
            &mut game.events,
        );
        return;
    }
    // oPlayer1 Step gates characterStepEvent on active, independently of
    // environmental damage and the dead/stunned controller above.
    if !active {
        look_step(game);
        return;
    }
    // Ankh revival can reactivate a player during the existing exit animation.
    // oPlayer1 Step 331-337 still excludes that sprite from characterStepEvent;
    // its Animation End retains ownership of the pending room transition.
    if p.is_exiting() {
        if p.state != PlayerState::Ducking && value(p, "duck_to_hang", 0.0) == 0.0 {
            p.state = PlayerState::Standing;
        }
        let ground = grounded_state(p.state) && value(p, "duck_to_hang", 0.0) == 0.0;
        set(p, "source_platform_grounded", f64::from(ground));
        set(p, "source_platform_climbing", 0.0);
        look_step(game);
        return;
    }
    // Classic keeps its platform state STANDING while the separate `stunned`
    // flag owns movement (oPlayer1 Step 331-337). Our explicit Stunned state
    // must leave that controller when its timer expires; otherwise it is
    // neither ON_GROUND nor IN_AIR and can never jump or select normal art.
    if p.state == PlayerState::Stunned {
        p.state = PlayerState::Standing;
    }
    if value(p, "duck_to_hang", 0.0) > 0.0 {
        p.vel = Vec2::default();
        set(p, "source_platform_grounded", 0.0);
        set(p, "source_platform_climbing", 0.0);
        look_step(game);
        return;
    }
    // characterStepEvent alone samples these action keys. Skipped controllers
    // retain them; a successful container opening separately clears Attack.
    set(p, "source_k_attack", f64::from(input.attack));
    if input.attack_pressed {
        set(p, "source_k_attack_pressed", 1.0);
    } else {
        p.data.remove("source_k_attack_pressed");
    }
    set(
        p,
        "source_k_attack_released",
        f64::from(input.attack_released),
    );
    set(p, "source_k_item_pressed", f64::from(input.cycle_pressed));
    set(p, "source_k_down", f64::from(input.down));
    if input.up {
        set(p, "source_k_up", 1.0);
    } else {
        p.data.remove("source_k_up");
    }
    set(p, "bounced", 0.0);
    let mut effective = *input;
    let cant_jump = value(p, "cantJump", 0.0);
    if cant_jump > 0.0 || (tunnelman && p.sprite == "sTunnelAttackL" && p.held.is_none()) {
        set(p, "cantJump", cant_jump - 1.0);
        effective.jump = false;
        effective.jump_pressed = false;
        effective.jump_released = false;
        p.buffered_jump_ticks = 0;
    }
    let input = &effective;
    let w = &mut game.world;
    let mut sound = None;
    let contacts = ControllerContacts::sample(w, p);
    let mut fall = value(p, "fall_timer", 0.0);
    let mut gravity = value(p, "gravity", 1.0);
    let mut intensity = value(p, "gravity_intensity", 1.0);
    let mut ladder_timer = value(p, "ladder_timer", 0.0);
    let mut hang_count = value(p, "hang_count", 0.0);
    let mut cape = value(p, "cape_open", 0.0) > 0.0;
    let parachute = value(p, "parachute_open", 0.0) > 0.0;
    let mut fuel = value(p, "jetpack_fuel", 0.0);
    let mut jumped = value(p, "jumped", 0.0) > 0.0;
    let mut ax: f64 = 0.0;
    let mut ay: f64 = 0.0;
    let mut limit_x = value(p, "velocity_limit_x", 16.0);
    let mut limit_y_acc = value(p, "yAccLimit", 6.0);

    // Classic intentionally waits two ticks before horizontal acceleration.
    let left_steps = if input.left {
        value(p, "left_steps", 0.0) + 1.0
    } else {
        0.0
    };
    let right_steps = if input.right {
        value(p, "right_steps", 0.0) + 1.0
    } else {
        0.0
    };
    if !matches!(p.state, PlayerState::Climbing | PlayerState::Hanging) {
        if input.left_released && p.vel.x.abs() < 0.1 {
            ax -= 0.5;
        }
        if input.right_released && p.vel.x.abs() < 0.1 {
            ax += 0.5;
        }
        if input.left && !input.right {
            if contacts.moveable_left {
                if grounded_state(p.state) && p.state != PlayerState::Ducking {
                    ax -= 1.0;
                    let push = value(p, "push_timer", 0.0);
                    set(p, "push_timer", push + 10.0);
                }
            } else if left_steps > 2.0 && (p.facing < 0 || p.vel.x.abs() < 0.1) {
                ax -= 3.0;
            }
            p.facing = -1;
        } else if input.right && !input.left {
            if contacts.moveable_right {
                if grounded_state(p.state) && p.state != PlayerState::Ducking {
                    ax += 1.0;
                    let push = value(p, "push_timer", 0.0);
                    set(p, "push_timer", push + 10.0);
                }
            } else if (right_steps > 2.0 || contacts.moveable_left)
                && (p.facing > 0 || p.vel.x.abs() < 0.1)
            {
                ax += 3.0;
            }
            p.facing = 1;
        }
    }
    set(p, "previous_left", f64::from(input.left));
    set(p, "previous_right", f64::from(input.right));
    let run_key = input.run || (input.attack && p.attack_timer == 0);
    let run_held = if !run_key || (!input.left && !input.right) {
        0.0
    } else if input.run {
        100.0
    } else {
        value(p, "run_held", 0.0) + 1.0
    };

    if game.rules == RulesPreset::Assisted {
        if contacts.supported && p.vel.y >= 0.0 {
            p.coyote_ticks = ASSIST_TICKS;
        }
        if input.jump_pressed {
            p.buffered_jump_ticks = ASSIST_TICKS;
        }
    } else {
        p.coyote_ticks = 0;
        p.buffered_jump_ticks = 0;
    }
    let jump_pressed = input.jump_pressed
        || (game.rules == RulesPreset::Assisted && p.buffered_jump_ticks > 0 && contacts.supported);
    let can_coyote = game.rules == RulesPreset::Assisted
        && p.coyote_ticks > 0
        && !matches!(
            p.state,
            PlayerState::Hanging | PlayerState::Climbing | PlayerState::Stunned | PlayerState::Dead
        );

    if p.state == PlayerState::Climbing {
        cape = false;
        jumped = false;
        ladder_timer = 10.0;
        let ladder = if source_ladder_queries {
            ordered_ladder_segment_at(w, p.pos, &receivers.ladders)
        } else {
            ladder_segment_at(w, p.pos)
        };
        if let Some(ladder) = ladder {
            p.pos.x = ladder.x;
        }
        if input.left {
            p.facing = -1;
        } else if input.right {
            p.facing = 1;
        }
        if input.up {
            let above = Vec2::new(p.pos.x, p.pos.y - 8.0);
            if climbing_ladder_point(w, above, source_ladder_queries) {
                ay -= 0.6;
                if p.alarms[2] < 1 {
                    p.alarms[2] = 8;
                }
            }
        } else if input.down {
            let below = Vec2::new(p.pos.x, p.pos.y + 8.0);
            if climbing_ladder_point(w, below, source_ladder_queries) {
                ay += 0.6;
                if p.alarms[2] < 1 {
                    p.alarms[2] = 8;
                }
            } else {
                p.state = PlayerState::Falling;
            }
            if contacts.solid_below {
                p.state = PlayerState::Standing;
            }
        }
        if jump_pressed && p.attack_timer == 0 {
            p.buffered_jump_ticks = 0;
            p.coyote_ticks = 0;
            p.vel.x = if input.left {
                -4.0
            } else if input.right {
                4.0
            } else {
                0.0
            };
            ay -= 4.0;
            p.state = PlayerState::Jumping;
            p.jump_time = 0;
            set(p, "jump_released", 0.0);
            ladder_timer = 5.0;
        }
    } else {
        ladder_timer = (ladder_timer - 1.0).max(0.0);
    }
    if airborne(p.state) {
        ay += intensity;
    }
    if contacts.supported && airborne(p.state) && p.vel.y >= 0.0 {
        p.vel.y = 0.0;
        ay = 0.0;
        p.state = PlayerState::Running;
    }
    // characterStepEvent256: overlapping a Platform excludes this stop even
    // when a Solid also supports the body. Keep the pre-controller snapshot.
    if contacts.supported && !contacts.overlapping_platform {
        p.vel.y = 0.0;
    }
    if !contacts.supported && grounded_state(p.state) {
        p.state = PlayerState::Falling;
        ay += gravity;
        jumped = true;
        if has(p, CLIMBING_GLOVES) {
            hang_count = 5.0;
        }
    }
    if contacts.ceiling && p.state == PlayerState::Jumping {
        p.vel.y = (p.vel.y * 0.3).abs();
    }
    if (contacts.left && p.facing < 0) || (contacts.right && p.facing > 0) {
        p.vel.x = 0.0;
    }

    if input.jump_released && airborne(p.state) {
        jumped = true;
    } else if grounded_state(p.state) {
        cape = false;
        jumped = false;
    }

    let normal_jump =
        jump_pressed && (grounded_state(p.state) || can_coyote) && (fall == 0.0 || can_coyote);
    // characterStepEvent295 samples the current origin after Climbing snaps.
    // colWaterTop remains the earlier source collision snapshot.
    let in_web = ledge_point(w, p.pos, "oWeb");
    set(p, "in_web", f64::from(in_web));
    if jump_pressed && (in_web || contacts.water_above) {
        ay -= 4.0;
        p.vel.y -= 3.0;
        ax += p.vel.x / 2.0;
        p.state = PlayerState::Jumping;
        p.jump_time = 0;
        gravity = 1.0;
        set(p, "jump_released", 0.0);
        if in_web {
            // The origin point only gates escape. instance_place separately
            // selects the first registered Web overlapping the current masks.
            let player_mask = p.collision_mask();
            let selected = receivers.webs.iter().copied().find(|id| {
                w.entity(*id).is_some_and(|web| {
                    web.alive
                        && web.engine_active
                        && crate::catalog::is_a(&web.object, "oWeb")
                        && player_mask.intersects_mask(&web.collision_mask())
                })
            });
            if let Some(web) = selected.and_then(|id| w.entity_mut(id)) {
                let life = web.data.entry("life".into()).or_insert(12.0);
                *life -= 1.0;
                // oWeb's Step owns alpha, natural decay, and destruction at
                // life <= 1. Jumping consumes the same lifetime counter.
            }
        }
    } else if has(p, &["Cape", "cape"]) && jump_pressed && jumped && airborne(p.state) {
        cape = !cape;
    } else if has(p, &["Jetpack", "jetpack"])
        && input.jump
        && jumped
        && airborne(p.state)
        && fuel > 0.0
    {
        ay -= 2.0;
        p.vel.y = -1.0;
        fuel -= 1.0;
        if p.alarms[10] < 1 {
            p.alarms[10] = 3;
        }
        gravity = 0.0;
        p.state = PlayerState::Jumping;
        p.jump_time = 0;
        set(p, "jump_released", 0.0);
    } else if normal_jump {
        if can_coyote && !grounded_state(p.state) {
            ay = 0.0;
        }
        ay -= 4.0;
        ax += if p.vel.x.abs() > 3.0 {
            p.vel.x * 2.0
        } else {
            p.vel.x / 2.0
        };
        if has(p, &["Jordans", "jordans"]) {
            ay *= 3.0;
            limit_y_acc = 12.0;
            gravity = 0.5;
        } else if has(p, &["Spring Shoes", "SpringShoes", "spring_shoes"]) {
            ay *= 1.5;
        } else {
            limit_y_acc = 6.0;
        }
        p.state = PlayerState::Falling;
        p.jump_time = 0;
        p.coyote_ticks = 0;
        p.buffered_jump_ticks = 0;
        set(p, "push_timer", 0.0);
        set(p, "jump_released", 0.0);
        sound = Some("sndJump");
    }
    p.jump_time = (p.jump_time + 1).min(JUMP_TICKS);
    if !input.jump {
        set(p, "jump_released", 1.0);
    }
    if value(p, "jump_released", 1.0) > 0.0 {
        p.jump_time = JUMP_TICKS;
    }
    intensity = f64::from(p.jump_time) / f64::from(JUMP_TICKS) * gravity;

    if input.up && grounded_state(p.state) && !contacts.ladder && p.vel.x == 0.0 && ax == 0.0 {
        p.state = PlayerState::LookingUp;
    }
    if !input.up && p.state == PlayerState::LookingUp {
        p.state = PlayerState::Standing;
    }

    if ledges::grab_ledge(w, p, input, &contacts, hang_count, &receivers.arrows) {
        ay = 0.0;
        gravity = 0.0;
    }
    hang_count = (hang_count - 1.0).max(0.0);
    if p.state == PlayerState::Hanging {
        cape = false;
        jumped = false;
        if jump_pressed {
            p.buffered_jump_ticks = 0;
            p.coyote_ticks = 0;
            gravity = 1.0;
            if input.down {
                p.state = PlayerState::Falling;
                ay -= 1.0;
                hang_count = if has(p, CLIMBING_GLOVES) { 10.0 } else { 5.0 };
            } else {
                if (p.facing > 0 && input.left) || (p.facing < 0 && input.right) {
                    p.state = PlayerState::Falling;
                    ay -= 1.0;
                } else {
                    p.state = PlayerState::Jumping;
                    ay -= 4.0;
                    p.pos.x -= f64::from(p.facing) * 2.0;
                }
                hang_count = 3.0;
            }
        }
        if !edge(
            w,
            p,
            if p.facing > 0 {
                Side::Right
            } else {
                Side::Left
            },
            2.0,
        ) {
            gravity = 1.0;
            p.state = PlayerState::Falling;
            ay -= 1.0;
            hang_count = 4.0;
        }
    } else {
        gravity = 1.0;
        set(p, "hanging_arrow", 0.0);
    }

    if input.down && grounded_state(p.state) && p.attack_timer == 0 {
        if contacts.solid_below {
            p.state = PlayerState::Ducking;
        } else if contacts.platform_below {
            // characterStepEvent550 clears the previous fall before either
            // attaching to the ladder below or beginning a platform drop.
            fall = 0.0;
            if let Some(ladder) =
                ladder_place(w, p, Vec2::new(p.pos.x, p.pos.y + 16.0), &receivers.ladders)
            {
                if (p.pos.x - ladder.x).abs() < 4.0 {
                    p.pos.x = ladder.x;
                    p.vel = Vec2::default();
                    ax = 0.0;
                    ay = 0.0;
                    p.state = PlayerState::Climbing;
                }
            } else {
                p.pos.y += 1.0;
                p.state = PlayerState::Falling;
                ay += gravity;
            }
        }
    }
    if !input.down && p.state == PlayerState::Ducking {
        p.state = PlayerState::Standing;
        p.vel.x = 0.0;
        ax = 0.0;
    }
    if p.vel.x == 0.0 && ax == 0.0 && p.state == PlayerState::Running {
        p.state = PlayerState::Standing;
    }
    if ax != 0.0 && p.state == PlayerState::Standing {
        p.state = PlayerState::Running;
    }
    if airborne(p.state) {
        if p.vel.y < 0.0 {
            p.state = PlayerState::Jumping;
        } else if p.vel.y > 0.0 {
            p.state = PlayerState::Falling;
        }
    }
    set(p, "collision_half_width", 5.0);
    set(
        p,
        "collision_top",
        // characterStepEvent600: incoming yVel, before acceleration/moveTo.
        if p.vel.y > 0.0 && airborne(p.state) {
            -6.0
        } else {
            -8.0
        },
    );
    // characterStepEvent608 snapshots the origin point before attachment.
    let col_point_ladder = climbing_ladder_point(w, p.pos, source_ladder_queries);
    let airborne_ladder_above = airborne(p.state)
        && if source_ladder_queries {
            ledge_point(w, Vec2::new(p.pos.x, p.pos.y - 8.0), "oLadder")
        } else {
            ladder_segment_at(w, Vec2::new(p.pos.x, p.pos.y - 8.0)).is_some()
        };
    if ladder_timer == 0.0
        && ((input.up && (col_point_ladder || airborne_ladder_above))
            || (input.down
                // characterStepEvent608/612 requires the CURRENT origin point
                // on a Ladder or LadderTop, independently of the mask below.
                && source_ladder_at(w, p.pos)
                && grounded_state(p.state)
                && p.vel.x == 0.0
                && object_at(
                    w,
                    Vec2::new(p.pos.x, p.pos.y + 9.0),
                    &["oLadderTop"],
                )))
    {
        if let Some(ladder) =
            ladder_place(w, p, Vec2::new(p.pos.x, p.pos.y - 8.0), &receivers.ladders)
        {
            if (p.pos.x - ladder.x).abs() < 4.0 {
                p.pos.x = ladder.x;
                // The source repeats collision_point after snapping X.
                let on_ladder = climbing_ladder_point(w, p.pos, source_ladder_queries);
                if !on_ladder {
                    p.pos.y = ladder.y + 14.0;
                }
                p.vel = Vec2::default();
                ax = 0.0;
                ay = 0.0;
                p.state = PlayerState::Climbing;
                p.previous_pos = p.pos;
            }
        }
    }
    let mut xf = if airborne(p.state) { 0.8 } else { 0.6 };
    let mut yf = 1.0;
    if p.state == PlayerState::Climbing {
        xf = 0.6;
        yf = 0.6;
    } else {
        if run_key && grounded_state(p.state) && run_held >= 10.0 && (input.left || input.right) {
            p.vel.x += if input.left { -0.1 } else { 0.1 };
            limit_x = 6.0;
            xf = 0.98;
        } else if p.state == PlayerState::Ducking {
            // Classic's default downToRun applies only outside the strict
            // (-2, 2) slow-crawl range. Left wins when both keys are held.
            if p.vel.x > -2.0 && p.vel.x < 2.0 {
                xf = 0.2;
                limit_x = 3.0;
                p.set_image_speed(0.8);
            } else if input.left && game.down_to_run {
                p.vel.x -= 0.1;
                limit_x = 6.0;
                xf = 0.98;
            } else if input.right && game.down_to_run {
                p.vel.x += 0.1;
                limit_x = 6.0;
                xf = 0.98;
            } else {
                p.vel.x *= 0.8;
                if p.vel.x < 0.5 {
                    p.vel.x = 0.0;
                }
                xf = 0.2;
                limit_x = 3.0;
                p.set_image_speed(0.8);
            }
        }
        // characterStepEvent735–770 queries AFTER ladder snapping/attachment.
        // CLIMBING retains swimming; only the dry non-climbing branch clears it.
        if ledge_point(w, p.pos, "oWeb") {
            xf = 0.2;
            yf = 0.2;
            fall = 0.0;
        } else if water(w, p.pos) {
            cape = false;
            yf = if p.state == PlayerState::Falling && p.vel.y > 0.0 {
                0.5
            } else if !water(w, Vec2::new(p.pos.x, p.pos.y - 9.0)) {
                1.0
            } else {
                0.9
            };
        } else {
            set(p, "swimming", 0.0);
        }
    }
    if contacts.ice_below
        && p.state != PlayerState::Ducking
        && !has(p, &["Spike Shoes", "SpikeShoes", "spike_shoes"])
    {
        xf = 0.98;
        yf = 1.0;
    }
    if grounded_state(p.state) {
        if p.state == PlayerState::Running
            && ((input.left && contacts.left) || (input.right && contacts.right))
        {
            let push = value(p, "push_timer", 0.0);
            set(p, "push_timer", push + 1.0);
        } else {
            set(p, "push_timer", 0.0);
        }
    }
    let push = value(p, "push_timer", 0.0);
    set(p, "push_timer", push.min(100.0));
    if grounded_state(p.state) && !input.jump && !input.down && !run_key {
        limit_x = 3.0;
    }
    if ledges::can_duck_to_hang(w, p, input) {
        ax = 0.0;
        ay = 0.0;
        gravity = 0.0;
        ledges::begin_duck_to_hang(game);
        // Entry completes this motion tail. The next Step skips characterStepEvent.
    }
    let p = &mut game.player;
    let w = &mut game.world;
    if cape || parachute {
        yf = 0.5;
    }
    p.vel.x = (p.vel.x + ax.clamp(-9.0, 9.0)) * xf;
    p.vel.y = (p.vel.y + ay.clamp(-limit_y_acc, limit_y_acc)) * yf;
    apply_ball_tether(w, p, input, &mut fall);
    p.vel.x = p.vel.x.clamp(-limit_x, limit_x);
    p.vel.y = p.vel.y.clamp(-10.0, 10.0);
    if p.vel.x.abs() < 0.1 {
        p.vel.x = 0.0;
    }
    if p.vel.y.abs() < 0.1 {
        p.vel.y = 0.0;
    }
    slope_move(
        w,
        p,
        engine_time,
        input.down,
        contacts.ceiling,
        &receivers.solids,
        &mut game.events,
    );
    p.grounded = below(w, p)
        && p.vel.y >= 0.0
        && p.state != PlayerState::Climbing
        && value(p, "duck_to_hang", 0.0) == 0.0;
    if game.rules == RulesPreset::Assisted {
        if !contacts.supported {
            p.coyote_ticks = p.coyote_ticks.saturating_sub(1);
        }
        p.buffered_jump_ticks = p.buffered_jump_ticks.saturating_sub(1);
    }
    set(p, "left_steps", left_steps);
    set(p, "right_steps", right_steps);
    set(p, "run_held", run_held);
    record_fall_time(p, fall);
    set(p, "gravity", gravity);
    set(p, "gravity_intensity", intensity);
    set(p, "ladder_timer", ladder_timer);
    set(p, "hang_count", hang_count);
    set(p, "cape_open", f64::from(cape));
    set(p, "parachute_open", f64::from(parachute));
    set(p, "jetpack_fuel", fuel);
    set(p, "jumped", f64::from(jumped));
    set(p, "velocity_limit_x", limit_x);
    // yAccLimit is an instance field: a Jordans jump retains twelve through
    // climbing and water escape. Keep the unchanged default implicit in saves.
    if limit_y_acc != 6.0 || p.data.contains_key("yAccLimit") {
        set(p, "yAccLimit", limit_y_acc);
    }
    remember_platform_traits(p);
    animate(p, input, w);
    if let Some(name) = sound {
        game.sound(name, game.player.pos);
    }
    look_step(game);
}

/// oPlayer1 Step399-412: the live branch follows its physical controller,
/// including skipped inactive/exit controllers with their cached keys. The
/// dead/stunned movement branch never reaches this helper in the same Step.
fn look_step(game: &mut Game) {
    if !game.is_level() {
        return;
    }
    let grounded = source_platform_grounded(game);
    let hanging = source_hanging(game);
    let p = &mut game.player;
    let eligible = (grounded || hanging)
        && value(p, "previous_left", 0.0) == 0.0
        && value(p, "previous_right", 0.0) == 0.0;
    let direction = if eligible && value(p, "source_k_down", 0.0) != 0.0 {
        1.0
    } else if eligible && value(p, "source_k_up", 0.0) != 0.0 {
        -1.0
    } else {
        p.data.remove("view_count");
        return;
    };
    let count = value(p, "view_count", 0.0);
    if count <= 30.0 {
        set(p, "view_count", count + 1.0);
    } else {
        game.camera.y += direction * 4.0;
    }
}

/// Final oPlayer1 Step bookkeeping runs after its hurt/revival actions and
/// before the engine's automatic Collision phase. A fresh late collision keeps
/// its complete blink/invincibility duration until the following Player Step.
pub fn finish_step(game: &mut Game) {
    let p = &mut game.player;
    if p.state != PlayerState::Dead && game.state != RunState::Dead {
        p.invincible = p.invincible.saturating_sub(1);
    }
    let blink = value(p, "blink", 0.0);
    if blink > 0.0 {
        let toggle = value(p, "blink_toggle", -1.0);
        set(p, "blink_toggle", -toggle);
        set(p, "blink", blink - 1.0);
    } else {
        set(p, "blink_toggle", -1.0);
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "player/ledge_tests.rs"]
mod ledge_tests;

#[cfg(test)]
#[path = "player/movement_top_tests.rs"]
mod movement_top_tests;

#[cfg(test)]
mod native_ball_tether_boundary_tests {
    use super::*;
    #[test]
    fn player_tether_uses_previous_draw_mirror_before_motion() {
        for (scale, x, expected) in [
            (1., 114., 3.),
            (1., 115., 0.),
            (-1., 115., 3.),
            (-1., 116., 0.),
        ] {
            let mut g = Game::shell(29, crate::RulesPreset::Classic);
            g.world.spawn("oBall", Vec2::new(80., 104.));
            g.player.pos = Vec2::new(x, 104.);
            g.player.set_sprite("sRunLeft");
            g.player.data.insert("image_xscale".into(), scale);
            g.player.vel.x = 3.;
            let mut fall = 0.;
            apply_ball_tether(&g.world, &mut g.player, &InputFrame::default(), &mut fall);
            assert_eq!(
                g.player.vel.x, expected,
                "SOURCE_INCLUSIVE_GAP24 scale={scale} x={x}"
            );
        }
    }
    #[test]
    fn jumping_tether_uses_ball_sprite_top_not_movement_top() {
        for (y, expected) in [(70., -3.), (68., 0.), (69., 0.)] {
            let mut g = Game::shell(29, crate::RulesPreset::Classic);
            g.world.spawn("oBall", Vec2::new(80., 104.));
            g.player.pos = Vec2::new(80., y);
            g.player.set_sprite("sStandLeft");
            g.player.vel.y = -3.;
            let mut fall = 0.;
            apply_ball_tether(&g.world, &mut g.player, &InputFrame::default(), &mut fall);
            assert_eq!(
                g.player.vel.y,
                expected,
                "SOURCE_BALL_SPRITE_TOP100 PLAYER_BOTTOM={} y={y}",
                y + 7.
            );
        }
    }
}

#[cfg(test)]
#[path = "player/source_animation_callback_tests.rs"]
mod source_animation_callback_tests;

#[cfg(test)]
#[path = "player/held_arrow_callback_tests.rs"]
mod held_arrow_callback_tests;

#[cfg(test)]
#[path = "player/swimming_raw_point_tests.rs"]
mod swimming_raw_point_tests;

#[cfg(test)]
#[path = "player/explicit_query_boundary_tests.rs"]
mod explicit_query_boundary_tests;
