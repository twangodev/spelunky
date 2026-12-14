use super::{
    App, CustomLevelSources, MenuAction, MenuRow, Screen, SettingsOrigin, SourceHostControl,
    UiFrame, custom_level_source, source_host_control, truncate,
};
use crate::input::{InputState, SourceScreenActionEdges, UiButton};
use spelunky_core::{Game, InputFrame, RunStats};
use std::collections::BTreeMap;
use winit::keyboard::KeyCode;

#[derive(Default)]
pub(super) struct PauseInput {
    start_requested: bool,
    host_keys: Vec<KeyCode>,
    port_actions: Vec<PausePortAction>,
    resumed_input: Option<InputFrame>,
    pub(super) controller: SourceControllerStep,
}

impl PauseInput {
    pub(super) fn clear_pending(&mut self) {
        self.start_requested = false;
        self.host_keys.clear();
        self.port_actions.clear();
        self.resumed_input = None;
    }

    pub(super) fn clear_start(&mut self) {
        self.start_requested = false;
    }

    pub(super) fn request_start(&mut self, requested: bool) {
        self.start_requested |= requested;
    }

    pub(super) fn screen_changing(&mut self, previous: Screen, next: Screen) {
        if previous == Screen::Pause && next != Screen::Pause {
            self.host_keys.clear();
            self.port_actions.clear();
        }
        if (previous, next) != (Screen::Pause, Screen::Playing) {
            self.resumed_input = None;
        }
    }

    pub(super) fn queue_host_key(&mut self, screen: Screen, key: KeyCode) -> bool {
        if screen != Screen::Pause || !matches!(key, KeyCode::F1 | KeyCode::F10) {
            return false;
        }
        self.host_keys.push(key);
        true
    }

    pub(super) fn queue_cheats(&mut self, screen: Screen) -> bool {
        if screen != Screen::Pause {
            return false;
        }
        self.port_actions.push(PausePortAction::Cheats);
        true
    }

    pub(super) fn queue_menu_key(&mut self, screen: Screen, key: KeyCode) -> bool {
        if screen != Screen::Pause || !matches!(key, KeyCode::Enter | KeyCode::Escape) {
            return false;
        }
        self.port_actions.push(PausePortAction::MenuKey(key));
        true
    }

    fn source_control_pending(&self, input: &InputState) -> bool {
        self.controller.pause_pending(input, self.start_requested)
    }

    pub(super) fn suppress_menu_edges(&self, input: &InputState, buttons: &mut Vec<UiButton>) {
        if self.source_control_pending(input) {
            buttons.retain(|button| !matches!(button, UiButton::Confirm | UiButton::Cancel));
        }
    }

    pub(super) fn take_ready_host_keys(&mut self, input: &InputState) -> Vec<KeyCode> {
        if self.source_control_pending(input) {
            return Vec::new();
        }
        std::mem::take(&mut self.host_keys)
    }

    pub(super) fn take_ready_port_actions(&mut self, input: &InputState) -> Vec<PausePortAction> {
        if self.source_control_pending(input) {
            return Vec::new();
        }
        std::mem::take(&mut self.port_actions)
    }

    pub(super) fn resume_with(&mut self, input: InputFrame) {
        self.resumed_input = Some(input);
    }

    pub(super) fn playing_tick(&mut self, input: &mut InputState) -> (InputFrame, bool) {
        // Pause already advanced the controller latch for this Begin Step.
        if let Some(frame) = self.resumed_input.take() {
            return (frame, false);
        }
        let (player, controls) = self.sample_tick(input);
        (player, pause_requested(controls))
    }

    fn sample_tick(&mut self, input: &mut InputState) -> (InputFrame, SourceScreenActionEdges) {
        let (player, keyboard, sampled) = input.take_source_tick_phased();
        let controller = self.controller.advance(sampled);
        let start = std::mem::take(&mut self.start_requested);
        (player, screen_controls(keyboard, controller, start))
    }
}

pub(super) fn reset_gameplay_input(input: &mut InputState, game: &mut Game, preserve_levels: bool) {
    if preserve_levels {
        input.clear_gameplay_preserving_levels();
    } else {
        input.clear_gameplay();
    }
    game.clear_direction_input_history();
}

pub(super) fn screen_transition_preserves_gameplay_levels(previous: Screen, next: Screen) -> bool {
    matches!(
        (previous, next),
        (Screen::Playing, Screen::Pause)
            | (Screen::Pause, Screen::Playing)
            | (Screen::Playing, Screen::Donation)
    )
}

#[derive(Default)]
pub(super) struct SourceControllerStep {
    pub(super) previous: SourceScreenActionEdges,
}

impl SourceControllerStep {
    fn pause_pending(&self, input: &InputState, keyboard_start: bool) -> bool {
        let mut keyboard = input.pending_keyboard_source_edges();
        keyboard.start_pressed = keyboard_start;
        let sampled = input.pending_source_tick_controller_edges();
        [keyboard, self.previous, sampled]
            .into_iter()
            .any(|edge| edge.bomb_pressed || edge.rope_pressed || edge.start_pressed)
    }

    /// Return the gamepad state visible to this source Begin Step, then retain
    /// the just-sampled edges for the next fixed source tick.
    pub(super) fn advance(&mut self, sampled: SourceScreenActionEdges) -> SourceScreenActionEdges {
        std::mem::replace(&mut self.previous, sampled)
    }

    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }
}

pub(super) fn screen_controls(
    keyboard: SourceScreenActionEdges,
    controller: SourceScreenActionEdges,
    keyboard_start: bool,
) -> SourceScreenActionEdges {
    SourceScreenActionEdges {
        bomb_pressed: keyboard.bomb_pressed || controller.bomb_pressed,
        rope_pressed: keyboard.rope_pressed || controller.rope_pressed,
        start_pressed: keyboard_start || controller.start_pressed,
    }
}

pub(super) fn reactivate_instances_after_pause(previous: Screen, next: Screen, game: &mut Game) {
    if previous == Screen::Pause && next == Screen::Playing {
        spelunky_core::dispatcher::activate_all(game);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PausePortAction {
    Cheats,
    MenuKey(KeyCode),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SourcePausedControl {
    Blocked,
    Suicide,
    Quit,
    Resume,
}

pub(super) fn pause_menu(editor_play: bool) -> &'static [MenuRow] {
    const RESUME: MenuRow = ("RESUME", MenuAction::Open(Screen::Playing));
    const SETTINGS: MenuRow = (
        "SETTINGS",
        MenuAction::Open(Screen::Settings(SettingsOrigin::Pause)),
    );
    const EDITOR: MenuRow = ("RETURN TO EDITOR", MenuAction::Open(Screen::Editor));
    const TITLE: MenuRow = ("TITLE", MenuAction::Open(Screen::Title));
    const END_RUN: MenuRow = ("TITLE", MenuAction::EndRun);
    const CHEATS: MenuRow = ("CHEATS", MenuAction::Cheats);
    if editor_play {
        &[RESUME, SETTINGS, EDITOR, TITLE, CHEATS]
    } else {
        &[RESUME, SETTINGS, END_RUN, CHEATS]
    }
}

pub(super) fn configured_pause_key(bindings: &BTreeMap<String, String>, key: KeyCode) -> bool {
    key == KeyCode::Escape
        || bindings.get("pause").is_some_and(|keys| {
            let key = format!("{key:?}");
            keys.split(',').any(|name| name.trim() == key)
        })
}

#[cfg(test)]
pub(super) fn source_pause_control_precedes_hardcoded_key(
    screen: Screen,
    input: &InputState,
    bindings: &BTreeMap<String, String>,
    controller_step: &SourceControllerStep,
    keyboard_start_pending: bool,
    key: KeyCode,
) -> bool {
    if screen != Screen::Pause || !matches!(key, KeyCode::F1 | KeyCode::F10) {
        return false;
    }

    // Classic resolves Bomb, Rope, and Start in oScreen Begin Step before its
    // F1/F10 key-press events. Let that source-order resolve remapped keys.
    input.action_key("bomb", key)
        || input.action_key("rope", key)
        || configured_pause_key(bindings, key)
        || controller_step.pause_pending(input, keyboard_start_pending)
}

pub(super) fn source_keyboard_pause_requested(
    game: &Game,
    key: KeyCode,
    bindings: &BTreeMap<String, String>,
) -> bool {
    configured_pause_key(bindings, key)
        && spelunky_core::opening::source_pause_allowed(game.opening.as_ref())
}

pub(super) fn pause_requested(controls: SourceScreenActionEdges) -> bool {
    controls.start_pressed && !controls.bomb_pressed && !controls.rope_pressed
}

pub(super) fn source_controller_pause_requested(game: &Game, button: UiButton) -> bool {
    button == UiButton::Pause && spelunky_core::opening::source_pause_allowed(game.opening.as_ref())
}

pub(super) fn source_paused_control(
    game: &Game,
    controls: SourceScreenActionEdges,
) -> Option<SourcePausedControl> {
    use SourcePausedControl::{Blocked, Quit, Resume, Suicide};
    match (
        controls.bomb_pressed,
        controls.rope_pressed,
        controls.start_pressed,
    ) {
        (true, ..) if can_source_suicide(game) => Some(Suicide),
        (true, ..) => Some(Blocked),
        (_, true, _) => Some(Quit),
        (_, _, true) => Some(Resume),
        _ => None,
    }
}
pub(super) fn source_pause_summary<'a>(
    game: &Game,
    controller_enabled: bool,
    custom_levels: impl Into<CustomLevelSources<'a>>,
) -> Vec<String> {
    let mut lines = Vec::new();
    let in_level = game.is_level();
    if in_level {
        let custom = game.flags.contains("custom") || game.flags.contains("custom_level");
        if game.flags.contains("tutorial") {
            lines.push("TUTORIAL CAVE".into());
        } else if custom {
            let author = game.custom_level_author.clone().or_else(|| {
                custom_level_source(custom_levels, &game.world.name)
                    .and_then(|source| spelunky_core::level::Level::parse(source).ok())
                    .map(|level| level.author)
            });
            lines.push(truncate(&format!("LEVEL: {}", game.world.name), 22));
            if let Some(author) = author {
                lines.push(truncate(&format!("BY {author}"), 22));
            }
        } else {
            lines.push(format!("LEVEL {}", game.world.level));
        }
        let depth = 174.8 * (f64::from(game.world.level) - 1.0) + (game.player.pos.y + 8.0) * 0.34;
        lines.push(format!("DEPTH: {depth:.2} FEET"));
        let stats = RunStats::capture(game);
        lines.push(format!("MONEY: {}", stats.money));
        lines.push(format!("KILLS: {}", stats.kills));
        lines.push(format!(
            "TIME:  {} / {}",
            source_pause_clock(game.value("xtime")),
            source_pause_clock(game.value("time"))
        ));
        lines.push(format!("SAVES: {}", stats.saves));
    }
    let controls = match (controller_enabled, in_level) {
        (true, true) => "START-RETURN  BOMB-DIE  ROPE-QUIT",
        (true, false) => "START-RETURN  ROPE-QUIT",
        (false, true) => "ESC-RETURN  F1-DIE  F10-QUIT",
        (false, false) => "ESC-RETURN  F10-QUIT",
    };
    lines.push(controls.into());
    lines
}
fn source_pause_clock(milliseconds: f64) -> String {
    let seconds = (milliseconds.max(0.0) / 1000.0).floor() as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
pub(super) fn apply_source_pause_suicide(game: &mut Game) -> bool {
    set_suicide_health_and_velocity(game);
    let stop_music = !game.player.equipment.contains("Ankh");
    if stop_music {
        game.flags.insert("source_music_stopped".into());
    }
    stop_music
}
pub(super) fn apply_source_suicide(game: &mut Game) {
    set_suicide_health_and_velocity(game);
    game.flags.insert("source_music_stopped".into());
}

pub(super) fn can_source_suicide(game: &Game) -> bool {
    game.player.health > 0.0 && game.is_level()
}

fn set_suicide_health_and_velocity(game: &mut Game) {
    game.player.vel = spelunky_core::Vec2::new(if game.player.facing < 0 { -3. } else { 3. }, -6.);
    game.player.health = -99.0;
}

impl App {
    pub(super) fn pause_key(&self, key: KeyCode) -> bool {
        configured_pause_key(&self.store.data.settings.bindings, key)
    }

    pub(super) fn paused_keyboard_event(&mut self, key: KeyCode) {
        self.pause_input.start_requested |= self.pause_key(key);
        // Source BeginStep resolves all queued independent edges together.
        // A rebound menu key must not also select a modern pause item.
        if self.pause_input.start_requested
            || self.input.action_key("bomb", key)
            || self.input.action_key("rope", key)
        {
            return;
        }
        self.pause_menu_key(key);
    }

    pub(super) fn pause_menu_key(&mut self, key: KeyCode) {
        if !self.pause_input.queue_menu_key(self.screen, key) {
            self.menu_key(key);
        }
    }

    pub(super) fn paused_tick(&mut self) -> UiFrame {
        let (player, controls) = self.pause_input.sample_tick(&mut self.input);
        if let Some(control) = source_paused_control(&self.game, controls) {
            // Even a blocked Bomb consumes the parallel menu edge.
            self.pause_input.port_actions.clear();
            match control {
                SourcePausedControl::Blocked => {}
                SourcePausedControl::Quit => {
                    self.request_app_exit();
                    return UiFrame::ExitUpdate;
                }
                SourcePausedControl::Suicide | SourcePausedControl::Resume => {
                    // The player Step resumes with this same Begin Step's input.
                    self.pause_input.resume_with(player);
                    let stop_music = control == SourcePausedControl::Suicide
                        && apply_source_pause_suicide(&mut self.game);
                    self.screen(Screen::Playing);
                    if stop_music {
                        self.audio.stop_all_music();
                    }
                    return UiFrame::ResumeSourceTick;
                }
            }
        }

        // Classic's Begin Step precedes F1/F10, which precede port menu actions.
        for key in self.pause_input.take_ready_host_keys(&self.input) {
            self.flush_source_music();
            if let Some(control) = source_host_control(self.screen, &self.game, key) {
                let resumes_source_tick = control == SourceHostControl::Suicide;
                if resumes_source_tick {
                    self.pause_input.resume_with(player);
                }
                self.dispatch_source_host_control(control);
                if resumes_source_tick {
                    return UiFrame::ResumeSourceTick;
                }
            }
            if self.screen != Screen::Pause || self.exit_requested {
                return UiFrame::ContinueUpdate;
            }
        }

        for action in self.pause_input.take_ready_port_actions(&self.input) {
            match action {
                PausePortAction::Cheats => self.open_cheats(),
                PausePortAction::MenuKey(key) => self.menu_key(key),
            }
            if self.screen != Screen::Pause || self.exit_requested {
                break;
            }
        }
        UiFrame::ContinueUpdate
    }
}
