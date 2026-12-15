//! Classic's 30 Hz character controller.
//!
//! Constants and ordering follow `characterCreateEvent`, `characterStepEvent`,
//! `moveTo`, and `oPlayer1`'s Step event in the archived 1.1 source. In particular,
//! ordinary gravity is 1 (the separate stunned/dead controller starts at 0.6),
//! and fractional movement is scheduled against the global tick, not accumulated.
use crate::dispatcher::descendant_families;
use crate::model::*;
use crate::movement::at_rest;
#[cfg(test)]
use crate::movement::displacement;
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
pub(crate) use injury::{late_hurt_step, record_fall_time, script_player_blood};

use animation::animate;
use injury::{active_prelude, prepare_step, stunned_tick};
use ladders::{
    climbing_anchor, climbing_ladder_point, ladder_place, ladder_segment_at, source_ladder_at,
};
use motion::{PlayerMotion, apply_ball_tether};
use probes::{ControllerContacts, Side, below, edge, object_at, water};

#[cfg(test)]
use injury::{environmental_prelude, swimming_without_lava};
#[cfg(test)]
use ledges::arrow_ledge;
#[cfg(test)]
use probes::{
    collision_rect, collision_rect_precision, platform_below, precise_line, precise_rect,
    solid_point,
};

pub use platform_state::source_climbing;
pub(crate) use platform_state::{
    assign_platform, enter_dead, enter_stunned, revive, source_airborne, source_ducking,
    source_falling, source_grounded as source_platform_grounded, source_hanging,
};

const JUMP_TICKS: u32 = 10;
const ASSIST_TICKS: u32 = 3;
const CLIMBING_GLOVES: &[&str] = &["Climbing Gloves", "Gloves", "gloves"];

/// The character controller samples this before movement; item actions read
/// the same source variable later in oPlayer1's Step, without another query.
pub(crate) fn cached_col_top(player: &Player) -> bool {
    player.value("colTop") != 0.0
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
        p.value("source_platform_grounded") != 0.0
    } else {
        grounded_state(p.state) && p.value("duck_to_hang") == 0.0
    }
}
pub(crate) fn airborne(s: PlayerState) -> bool {
    matches!(s, PlayerState::Jumping | PlayerState::Falling)
}
fn remember_platform_traits(p: &mut Player) {
    let grounded = grounded_state(p.state) && p.value("duck_to_hang") == 0.0;
    let climbing = p.state == PlayerState::Climbing;
    platform_state::cache_traits(p, grounded, climbing);
}

fn gm_round(n: f64) -> f64 {
    // GameMaker rounds exact halves to the nearest even integer.
    n.round_ties_even()
}

/// Skipped controllers retain their cached keys. Opening a container can clear Attack later.
fn sample_actions(p: &mut Player, mut input: InputFrame, tunnelman: bool) -> InputFrame {
    p.set_value("source_k_attack", f64::from(input.attack));
    p.set_value("source_k_attack_released", f64::from(input.attack_released));
    p.set_value("source_k_item_pressed", f64::from(input.cycle_pressed));
    p.set_value("source_k_down", f64::from(input.down));
    for (key, active) in [
        ("source_k_attack_pressed", input.attack_pressed),
        ("source_k_up", input.up),
    ] {
        if active {
            p.set_value(key, 1.0);
        } else {
            p.data.remove(key);
        }
    }

    let cant_jump = p.value("cantJump");
    if cant_jump > 0.0 || (tunnelman && p.sprite == "sTunnelAttackL" && p.held.is_none()) {
        p.set_value("cantJump", cant_jump - 1.0);
        input.jump = false;
        input.jump_pressed = false;
        input.jump_released = false;
        p.buffered_jump_ticks = 0;
    }
    input
}

fn walk_acceleration(w: &World, p: &mut Player, input: &InputFrame, bounds: Rect) -> f64 {
    let mut held_steps = |key, held| {
        let ticks = if held { p.value(key) + 1.0 } else { 0.0 };
        p.set_value(key, ticks);
        ticks
    };
    let left_steps = held_steps("left_steps", input.left);
    let right_steps = held_steps("right_steps", input.right);
    if matches!(p.state, PlayerState::Climbing | PlayerState::Hanging) {
        return 0.0;
    }
    let nearly_stopped = at_rest(p.vel.x);
    let mut acceleration = if nearly_stopped {
        0.5 * (f64::from(input.right_released) - f64::from(input.left_released))
    } else {
        0.0
    };
    let block = |side| probes::touches(w, bounds, side, "oMoveableSolid");
    let (facing, pushing_block, past_delay) = match (input.left, input.right) {
        (true, false) => (-1, block(Side::Left), left_steps > 2.0),
        // Only a rightward step away from a block skips the two-tick delay.
        (false, true) => (
            1,
            block(Side::Right),
            right_steps > 2.0 || block(Side::Left),
        ),
        _ => return acceleration,
    };
    if pushing_block {
        if grounded_state(p.state) && p.state != PlayerState::Ducking {
            acceleration += f64::from(facing);
            p.set_value("push_timer", p.value("push_timer") + 10.0);
        }
    } else if past_delay && (p.facing.signum() == facing || nearly_stopped) {
        acceleration += f64::from(facing) * 3.0;
    }
    p.facing = facing;
    acceleration
}

fn clear_jump_assist(p: &mut Player) {
    p.coyote_ticks = 0;
    p.buffered_jump_ticks = 0;
}

fn start_jump(p: &mut Player, state: PlayerState) {
    p.state = state;
    p.jump_time = 0;
    p.set_value("jump_released", 0.0);
}

/// Run Player Step with held-edge inference for direct callers.
pub fn tick(game: &mut Game, input: &InputFrame) {
    let input = game.normalize_input_edges(input);
    tick_with_normalized_input(game, &input);
}

pub(crate) fn tick_with_normalized_input(game: &mut Game, input: &InputFrame) {
    let engine_time = game.engine_time();
    prepare_step(game);
    if game.state == RunState::Dead {
        enter_dead(game);
    }
    let damsel = game.flags.contains("character_damsel");
    let tunnelman = game.flags.contains("character_tunnelman");
    let p = &mut game.player;
    p.set_value("character_damsel", f64::from(damsel));
    p.set_value("character_tunnelman", f64::from(tunnelman));
    let active = p.controller_active();
    if active {
        active_prelude(game);
    }
    if game.player.state == PlayerState::Dead || game.player.is_stunned() {
        return stunned_tick(game, active, engine_time);
    }
    if active {
        character_step(game, input, tunnelman, engine_time);
    }
    look_step(game);
}

fn character_step(game: &mut Game, input: &InputFrame, tunnelman: bool, engine_time: u64) {
    let p = &mut game.player;
    // Ankh revival can resume control during the exit animation. Animation End still owns the exit.
    if p.is_exiting() {
        if p.state != PlayerState::Ducking && p.value("duck_to_hang") == 0.0 {
            p.state = PlayerState::Standing;
        }
        let ground = grounded_state(p.state) && p.value("duck_to_hang") == 0.0;
        platform_state::cache_traits(p, ground, false);
        return;
    }
    if p.value("duck_to_hang") > 0.0 {
        p.vel = Vec2::default();
        platform_state::cache_traits(p, false, false);
        return;
    }
    let [solids, arrows, ladders, webs] =
        descendant_families(game, ["oSolid", "oArrow", "oLadder", "oWeb"]);
    let canonical = platform_state::canonical(game);
    let p = &mut game.player;
    let input = &sample_actions(p, *input, tunnelman);
    p.set_value("bounced", 0.0);
    let w = &mut game.world;
    let mut sound = None;
    let contacts = ControllerContacts::sample(w, p);
    // A solid supports the player even inside a platform, which vetoes the vertical stop.
    let supported = contacts.solid_below || contacts.stops_vertical_motion;
    p.set_value("colTop", f64::from(contacts.ceiling));
    let mut fall = p.value("fall_timer");
    let mut gravity = p.value_or("gravity", 1.0);
    let mut ladder_timer = p.value("ladder_timer");
    let mut hang_count = p.value("hang_count");
    let mut cape = p.value("cape_open") > 0.0;
    let parachute = p.value("parachute_open") > 0.0;
    let mut fuel = p.value("jetpack_fuel");
    let mut jumped = p.value("jumped") > 0.0;
    let mut acceleration = Vec2::new(walk_acceleration(w, p, input, contacts.bounds), 0.0);
    let mut limit_x = p.value_or("velocity_limit_x", 16.0);
    let mut limit_y_acc = p.value_or("yAccLimit", 6.0);

    p.set_value("previous_left", f64::from(input.left));
    p.set_value("previous_right", f64::from(input.right));
    let run_key = input.run || (input.attack && p.attack_timer == 0);
    // Climbing and running both prioritize Left, even when walking acceleration cancels.
    let horizontal = if input.left {
        -1
    } else {
        i8::from(input.right)
    };
    let run_held = if !run_key || horizontal == 0 {
        0.0
    } else if input.run {
        100.0
    } else {
        p.value("run_held") + 1.0
    };

    if game.rules == RulesPreset::Assisted {
        if supported && p.vel.y >= 0.0 {
            p.coyote_ticks = ASSIST_TICKS;
        }
        if input.jump_pressed {
            p.buffered_jump_ticks = ASSIST_TICKS;
        }
    } else {
        clear_jump_assist(p);
    }
    let jump_pressed = input.jump_pressed || (p.buffered_jump_ticks > 0 && supported);
    let can_coyote =
        p.coyote_ticks > 0 && !matches!(p.state, PlayerState::Hanging | PlayerState::Climbing);

    if p.state == PlayerState::Climbing {
        cape = false;
        jumped = false;
        ladder_timer = 10.0;
        if let Some(ladder) = climbing_anchor(w, p.pos, canonical, &ladders) {
            p.pos.x = ladder.x;
        }
        if horizontal != 0 {
            p.facing = horizontal;
        }
        if input.up || input.down {
            let climbing_down = !input.up;
            let direction = if climbing_down { 1.0 } else { -1.0 };
            let next = Vec2::new(p.pos.x, p.pos.y + 8.0 * direction);
            if climbing_ladder_point(w, next, canonical) {
                acceleration.y += 0.6 * direction;
                if p.alarms[2] < 1 {
                    p.alarms[2] = 8;
                }
            } else if climbing_down {
                p.state = PlayerState::Falling;
            }
            if climbing_down && contacts.solid_below {
                p.state = PlayerState::Standing;
            }
        }
        if jump_pressed && p.attack_timer == 0 {
            clear_jump_assist(p);
            p.vel.x = f64::from(horizontal) * 4.0;
            acceleration.y -= 4.0;
            start_jump(p, PlayerState::Jumping);
            ladder_timer = 5.0;
        }
    } else {
        ladder_timer = (ladder_timer - 1.0).max(0.0);
    }
    if airborne(p.state) {
        if supported && p.vel.y >= 0.0 {
            p.vel.y = 0.0;
            acceleration.y = 0.0;
            p.state = PlayerState::Running;
        } else {
            acceleration.y += p.value_or("gravity_intensity", 1.0);
        }
    }
    if contacts.stops_vertical_motion {
        p.vel.y = 0.0;
    }
    if !supported && grounded_state(p.state) {
        p.state = PlayerState::Falling;
        acceleration.y += gravity;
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

    let can_use_flight = jumped && airborne(p.state);
    let normal_jump = jump_pressed && (can_coyote || (grounded_state(p.state) && fall == 0.0));
    // Web uses the origin after ladder alignment. Water uses the original bounds.
    let in_web = w.point_family_active(p.pos, "oWeb");
    p.set_value("in_web", f64::from(in_web));
    if jump_pressed && (in_web || probes::touches(w, contacts.bounds, Side::Top, "oWater")) {
        acceleration.y -= 4.0;
        p.vel.y -= 3.0;
        acceleration.x += p.vel.x / 2.0;
        start_jump(p, PlayerState::Jumping);
        gravity = 1.0;
        if in_web {
            probes::weaken_touching_web(w, p, &webs);
        }
    } else if can_use_flight && jump_pressed && has(p, &["Cape", "cape"]) {
        cape = !cape;
    } else if can_use_flight && input.jump && fuel > 0.0 && has(p, &["Jetpack", "jetpack"]) {
        acceleration.y -= 2.0;
        p.vel.y = -1.0;
        fuel -= 1.0;
        if p.alarms[10] < 1 {
            p.alarms[10] = 3;
        }
        gravity = 0.0;
        start_jump(p, PlayerState::Jumping);
    } else if normal_jump {
        if can_coyote && !grounded_state(p.state) {
            acceleration.y = 0.0;
        }
        acceleration.y -= 4.0;
        acceleration.x += if p.vel.x.abs() > 3.0 {
            p.vel.x * 2.0
        } else {
            p.vel.x / 2.0
        };
        if has(p, &["Jordans", "jordans"]) {
            acceleration.y *= 3.0;
            limit_y_acc = 12.0;
            gravity = 0.5;
        } else if has(p, &["Spring Shoes", "SpringShoes", "spring_shoes"]) {
            acceleration.y *= 1.5;
        } else {
            limit_y_acc = 6.0;
        }
        start_jump(p, PlayerState::Falling);
        clear_jump_assist(p);
        p.set_value("push_timer", 0.0);
        sound = Some("sndJump");
    }
    p.jump_time = (p.jump_time + 1).min(JUMP_TICKS);
    if !input.jump {
        p.set_value("jump_released", 1.0);
    }
    if p.value_or("jump_released", 1.0) > 0.0 {
        p.jump_time = JUMP_TICKS;
    }
    let intensity = f64::from(p.jump_time) / f64::from(JUMP_TICKS) * gravity;

    if input.up
        && grounded_state(p.state)
        && p.vel.x == 0.0
        && acceleration.x == 0.0
        && !crate::collision_queries::ladder_contact(w, contacts.bounds, None)
    {
        p.state = PlayerState::LookingUp;
    }
    if !input.up && p.state == PlayerState::LookingUp {
        p.state = PlayerState::Standing;
    }

    if ledges::grab_ledge(w, p, input, &contacts, hang_count, &arrows) {
        acceleration.y = 0.0;
        gravity = 0.0;
    }
    hang_count = (hang_count - 1.0).max(0.0);
    if p.state == PlayerState::Hanging {
        cape = false;
        jumped = false;
        if jump_pressed {
            clear_jump_assist(p);
            gravity = 1.0;
            let away = (p.facing > 0 && input.left) || (p.facing < 0 && input.right);
            if input.down || away {
                p.state = PlayerState::Falling;
                acceleration.y -= 1.0;
            } else {
                p.state = PlayerState::Jumping;
                acceleration.y -= 4.0;
                p.pos.x -= f64::from(p.facing) * 2.0;
            }
            hang_count = if !input.down {
                3.0
            } else if has(p, CLIMBING_GLOVES) {
                10.0
            } else {
                5.0
            };
        }
        let wall = if p.facing > 0 {
            Side::Right
        } else {
            Side::Left
        };
        if !edge(w, p, wall, 2.0) {
            gravity = 1.0;
            p.state = PlayerState::Falling;
            acceleration.y -= 1.0;
            hang_count = 4.0;
        }
    } else {
        gravity = 1.0;
        p.set_value("hanging_arrow", 0.0);
    }

    if input.down && grounded_state(p.state) && p.attack_timer == 0 {
        if contacts.solid_below {
            p.state = PlayerState::Ducking;
        } else if contacts.floor_below {
            // characterStepEvent550 clears the previous fall before either
            // attaching to the ladder below or beginning a platform drop.
            fall = 0.0;
            if let Some(ladder) = ladder_place(w, p, Vec2::new(p.pos.x, p.pos.y + 16.0), &ladders) {
                ladders::try_attach(p, ladder, &mut acceleration);
            } else {
                p.pos.y += 1.0;
                p.state = PlayerState::Falling;
                acceleration.y += gravity;
            }
        }
    }
    if !input.down && p.state == PlayerState::Ducking {
        p.state = PlayerState::Standing;
        p.vel.x = 0.0;
        acceleration.x = 0.0;
    }
    p.state = match p.state {
        PlayerState::Running if p.vel.x == 0.0 && acceleration.x == 0.0 => PlayerState::Standing,
        PlayerState::Standing if acceleration.x != 0.0 => PlayerState::Running,
        PlayerState::Falling if p.vel.y < 0.0 => PlayerState::Jumping,
        PlayerState::Jumping if p.vel.y > 0.0 => PlayerState::Falling,
        state => state,
    };
    // characterStepEvent600 samples velocity before acceleration and moveTo.
    let falling = p.vel.y > 0.0 && airborne(p.state);
    p.set_value("collision_half_width", 5.0);
    p.set_value("collision_top", if falling { -6.0 } else { -8.0 });
    let above = Vec2::new(p.pos.x, p.pos.y - 8.0);
    let can_climb_up = || {
        climbing_ladder_point(w, p.pos, canonical)
            || (airborne(p.state)
                && if canonical {
                    w.point_family_active(above, "oLadder")
                } else {
                    ladder_segment_at(w, above).is_some()
                })
    };
    let can_climb_down = || {
        grounded_state(p.state)
            && p.vel.x == 0.0
            && source_ladder_at(w, p.pos)
            && object_at(w, Vec2::new(p.pos.x, p.pos.y + 9.0), "oLadderTop")
    };
    if ladder_timer == 0.0
        && ((input.up && can_climb_up()) || (input.down && can_climb_down()))
        && let Some(ladder) = ladder_place(w, p, above, &ladders)
        && ladders::try_attach(p, ladder, &mut acceleration)
    {
        // The source repeats collision_point after snapping X.
        if !climbing_ladder_point(w, p.pos, canonical) {
            p.pos.y = ladder.y + 14.0;
        }
        p.previous_pos = p.pos;
    }
    let mut drag = Vec2::new(if airborne(p.state) { 0.8 } else { 0.6 }, 1.0);
    if p.state == PlayerState::Climbing {
        drag = Vec2::new(0.6, 0.6);
    } else {
        let slow_crawl = p.vel.x.abs() < 2.0;
        let down_run = p.state == PlayerState::Ducking && game.down_to_run && !slow_crawl;
        let running = run_key && grounded_state(p.state) && run_held >= 10.0;
        if horizontal != 0 && (running || down_run) {
            p.vel.x += f64::from(horizontal) * 0.1;
            limit_x = 6.0;
            drag.x = 0.98;
        } else if p.state == PlayerState::Ducking {
            if !slow_crawl {
                p.vel.x *= 0.8;
                if p.vel.x < 0.5 {
                    p.vel.x = 0.0;
                }
            }
            drag.x = 0.2;
            limit_x = 3.0;
            p.set_image_speed(0.8);
        }
        // characterStepEvent735–770 queries AFTER ladder snapping/attachment.
        // CLIMBING retains swimming; only the dry non-climbing branch clears it.
        if w.point_family_active(p.pos, "oWeb") {
            drag = Vec2::new(0.2, 0.2);
            fall = 0.0;
        } else if water(w, p.pos) {
            cape = false;
            drag.y = if p.state == PlayerState::Falling && p.vel.y > 0.0 {
                0.5
            } else if !water(w, Vec2::new(p.pos.x, p.pos.y - 9.0)) {
                1.0
            } else {
                0.9
            };
        } else {
            p.set_value("swimming", 0.0);
        }
    }
    if contacts.ice_below
        && p.state != PlayerState::Ducking
        && !has(p, &["Spike Shoes", "SpikeShoes", "spike_shoes"])
    {
        drag = Vec2::new(0.98, 1.0);
    }
    let pushing_wall = p.state == PlayerState::Running
        && ((input.left && contacts.left) || (input.right && contacts.right));
    let push = if pushing_wall {
        p.value("push_timer") + 1.0
    } else if grounded_state(p.state) {
        0.0
    } else {
        p.value("push_timer")
    };
    p.set_value("push_timer", push.min(100.0));
    if grounded_state(p.state) && !input.jump && !input.down && !run_key {
        limit_x = 3.0;
    }
    if ledges::can_duck_to_hang(w, p, input) {
        acceleration = Vec2::default();
        gravity = 0.0;
        ledges::begin_duck_to_hang(game);
        // Entry completes this motion tail. The next Step skips characterStepEvent.
    }
    let p = &mut game.player;
    let w = &mut game.world;
    if cape || parachute {
        drag.y = 0.5;
    }
    p.vel.x = (p.vel.x + acceleration.x.clamp(-9.0, 9.0)) * drag.x;
    p.vel.y = (p.vel.y + acceleration.y.clamp(-limit_y_acc, limit_y_acc)) * drag.y;
    apply_ball_tether(w, p, input, &mut fall);
    let capped_speed = |speed: f64, limit: f64| {
        let capped = speed.clamp(-limit, limit);
        if at_rest(capped) { 0.0 } else { capped }
    };
    p.vel = Vec2::new(capped_speed(p.vel.x, limit_x), capped_speed(p.vel.y, 10.0));
    PlayerMotion {
        tick: engine_time,
        down: input.down,
        solids: &solids,
    }
    .follow_slope(game, contacts.ceiling);
    let p = &mut game.player;
    let w = &game.world;
    p.grounded = p.vel.y >= 0.0
        && p.state != PlayerState::Climbing
        && p.value("duck_to_hang") == 0.0
        && below(w, p);
    if game.rules == RulesPreset::Assisted {
        if !supported {
            p.coyote_ticks = p.coyote_ticks.saturating_sub(1);
        }
        p.buffered_jump_ticks = p.buffered_jump_ticks.saturating_sub(1);
    }
    p.set_value("run_held", run_held);
    record_fall_time(p, fall);
    p.set_value("gravity", gravity);
    p.set_value("gravity_intensity", intensity);
    p.set_value("ladder_timer", ladder_timer);
    p.set_value("hang_count", hang_count);
    p.set_value("cape_open", f64::from(cape));
    p.set_value("parachute_open", f64::from(parachute));
    p.set_value("jetpack_fuel", fuel);
    p.set_value("jumped", f64::from(jumped));
    p.set_value("velocity_limit_x", limit_x);
    // yAccLimit is an instance field: a Jordans jump retains twelve through
    // climbing and water escape. Keep the unchanged default implicit in saves.
    if limit_y_acc != 6.0 || p.data.contains_key("yAccLimit") {
        p.set_value("yAccLimit", limit_y_acc);
    }
    remember_platform_traits(p);
    animate(p, input, w);
    if let Some(name) = sound {
        game.sound(name, game.player.pos);
    }
}

/// Inactive and exiting players still update the camera using their last sampled keys.
fn look_step(game: &mut Game) {
    if !game.is_level() {
        return;
    }
    let grounded = source_platform_grounded(game);
    let hanging = source_hanging(game);
    let p = &mut game.player;
    let eligible = (grounded || hanging)
        && p.value("previous_left") == 0.0
        && p.value("previous_right") == 0.0;
    let direction = if eligible && p.value("source_k_down") != 0.0 {
        1.0
    } else if eligible && p.value("source_k_up") != 0.0 {
        -1.0
    } else {
        p.data.remove("view_count");
        return;
    };
    let count = p.value("view_count");
    if count <= 30.0 {
        p.set_value("view_count", count + 1.0);
    } else {
        game.camera.y += direction * 4.0;
    }
}

/// Final oPlayer1 Step bookkeeping runs after its hurt/revival actions and
/// before the engine's automatic Collision phase. A fresh late collision keeps
/// its complete blink/invincibility duration until the following Player Step.
pub fn finish_step(game: &mut Game) {
    if !game.player_is_dead() {
        game.player.invincible = game.player.invincible.saturating_sub(1);
    }
    let p = &mut game.player;
    let blink = p.value("blink");
    if blink > 0.0 {
        let toggle = p.value_or("blink_toggle", -1.0);
        p.set_value("blink_toggle", -toggle);
        p.set_value("blink", blink - 1.0);
    } else {
        p.set_value("blink_toggle", -1.0);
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
