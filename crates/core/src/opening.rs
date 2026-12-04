//! Original narrated introduction and first title entrance, at source 30 Hz.
use crate::{Game, InputFrame, Vec2, characters, items};
use serde::{Deserialize, Serialize};

mod intro;
mod passive;
#[cfg(test)]
mod tests;
mod title;

pub use intro::begin_intro;
pub use title::begin_title;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OpeningKind {
    Intro,
    Title,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpeningState {
    pub kind: OpeningKind,
    pub stage: u8,
    pub draw_status: i8,
    pub fade_level: f64,
    #[serde(default = "opaque")]
    pub previous_fade_level: f64,
    pub fade_in: bool,
    pub fade_out: bool,
    pub darkness: f64,
    #[serde(default = "opaque")]
    pub previous_darkness: f64,
    pub can_pause: bool,
    pub player_present: bool,
    pub lines: [String; 3],
    alarms: [i32; 12],
    dummy: Option<u64>,
    dummy_status: u8,
    dummy_alarms: [i32; 3],
    climb_sound_toggle: bool,
    need_dark: bool,
}
fn opaque() -> f64 {
    1.
}

/// Mirrors oScreen's `canPause` and `instance_exists(oPlayer1)` checks while
/// an opening controller stands in for the source's authored room objects.
pub fn source_pause_allowed(state: Option<&OpeningState>) -> bool {
    state.is_none_or(|opening| opening.can_pause && opening.player_present)
}

impl OpeningState {
    fn new(kind: OpeningKind) -> Self {
        Self {
            kind,
            stage: 0,
            draw_status: 0,
            fade_level: 1.,
            previous_fade_level: 1.,
            fade_in: false,
            fade_out: false,
            darkness: 1.,
            previous_darkness: 1.,
            can_pause: false,
            player_present: false,
            lines: Default::default(),
            alarms: [-1; 12],
            dummy: None,
            dummy_status: 0,
            dummy_alarms: [-1; 3],
            climb_sound_toggle: false,
            need_dark: true,
        }
    }
}

fn hide_player(game: &mut Game) {
    game.player.data.insert("hidden".into(), 1.);
    game.player.data.insert("active".into(), 0.);
    // There is no source player instance. Keep the mandatory Rust record away
    // from inherited item/contact queries until the real source Create point.
    game.player.pos = Vec2::new(-10000., -10000.);
    game.player.previous_pos = game.player.pos;
    game.player.vel = Vec2::default();
}

fn take_due_alarm(alarm: &mut i32) -> bool {
    if *alarm <= 0 {
        return false;
    }
    *alarm -= 1;
    if *alarm != 0 {
        return false;
    }
    *alarm = -1;
    true
}

fn spawn_dummy(game: &mut Game, state: &mut OpeningState, object: &str, pos: Vec2) {
    let id = game.spawn(object, pos);
    let e = game.world.entity_mut(id).unwrap();
    e.set_sprite("sRunLeft");
    e.data.insert("animation_speed".into(), 0.6);
    e.facing = if object == "oPDummy3" { 1 } else { -1 };
    state.dummy = Some(id);
}
fn climb_sound(game: &mut Game, state: &mut OpeningState) {
    let pos = state
        .dummy
        .and_then(|id| game.world.entity(id))
        .map(|e| e.pos)
        .unwrap_or_default();
    game.sound(
        if state.climb_sound_toggle {
            "sndClimb1"
        } else {
            "sndClimb2"
        },
        pos,
    );
    state.climb_sound_toggle = !state.climb_sound_toggle;
}
fn alarms(game: &mut Game, state: &mut OpeningState) {
    let actor_due = state.dummy_alarms.each_mut().map(take_due_alarm);
    // GameMaker visits live alarm slots in ascending index order. A callback
    // that sets a later slot therefore loses one tick before that later slot
    // is visited; a callback that sets an earlier slot waits until next tick.
    for alarm in 0..state.alarms.len() {
        if !take_due_alarm(&mut state.alarms[alarm]) {
            continue;
        }
        match (state.kind, alarm) {
            (OpeningKind::Intro, 11 | 10 | 9) if !state.fade_in => {
                if state.draw_status >= 0 {
                    state.draw_status = (12 - alarm) as i8;
                }
                state.alarms[alarm - 1] = 80;
            }
            (OpeningKind::Intro, 8) if !state.fade_in => {
                state.draw_status = -1;
                state.fade_in = true;
            }
            (OpeningKind::Title, index) => title::alarm(game, state, index),
            _ => {}
        }
    }
    for (alarm, due) in actor_due.into_iter().enumerate() {
        if !due {
            continue;
        }
        if alarm == 2 {
            climb_sound(game, state);
        } else if alarm == 0 && state.kind == OpeningKind::Intro {
            if let Some(pos) = state
                .dummy
                .and_then(|id| game.world.entity(id))
                .map(|e| e.pos)
            {
                let id = game.spawn("oRopeThrow", Vec2::new(pos.x + 16., pos.y));
                let e = game.world.entity_mut(id).unwrap();
                items::init_entity(e);
                e.data.insert("falling".into(), 1.);
                e.data.insert("armed".into(), 1.);
                state.dummy_alarms[1] = 50;
                state.dummy_status = 3;
                game.sound("sndThrow", pos);
            }
        }
    }
}

fn actor_step(game: &mut Game, state: &mut OpeningState) {
    let Some(id) = state.dummy else {
        return;
    };
    let Some(e) = game.world.entity_mut(id) else {
        return;
    };
    e.pos.y += e.vel.y;
    match state.kind {
        OpeningKind::Title => {
            if let Some(pos) = title::step_dummy(state, e) {
                let character = characters::selected(game);
                title::land_player(&mut game.player, pos, character);
            }
        }
        OpeningKind::Intro => intro::step_dummy(state, e),
    }
}

/// Exclusive authored-room controller while there is no source player instance.
pub fn tick(game: &mut Game, input: &InputFrame) {
    let Some(mut state) = game.opening.take() else {
        return;
    };
    state.previous_fade_level = state.fade_level;
    state.previous_darkness = state.darkness;
    game.events.clear();
    game.previous_camera = game.camera;
    game.player.previous_pos = game.player.pos;
    for e in &mut game.world.entities {
        e.previous_pos = e.pos;
        e.age = e.age.saturating_add(1);
        items::init_entity(e);
    }
    game.tick += 1;
    game.level_tick += 1;
    passive::initialize(game);
    passive::alarms(game);
    alarms(game, &mut state);
    if input.music_pressed {
        crate::music::key_pressed(game);
    }
    let skip = input.attack_pressed || input.start_pressed;
    let changed_room = match state.kind {
        OpeningKind::Title => title::try_skip_entrance(game, &state, skip),
        OpeningKind::Intro => intro::step_narration(game, &mut state, skip),
    };
    if changed_room {
        return;
    }
    // Passive objects precede the later source dummy resource. The absent
    // player's Step and contacts are never dispatched.
    passive::step(game);
    actor_step(game, &mut state);
    match state.kind {
        OpeningKind::Title => title::update_darkness(game, &mut state),
        OpeningKind::Intro => intro::follow_dummy(game, &state),
    }
    game.world.entities.retain(|e| e.alive);
    let player_present = state.player_present;
    // Source Draw observes the completed Step and view calculations, before
    // automatic image advancement or Animation End callbacks.
    game.opening = Some(state);
    game.capture_draw_view();
    crate::dispatcher::animate_entities(game);
    if player_present {
        game.opening = None;
    }
}
