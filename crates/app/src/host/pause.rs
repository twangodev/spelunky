use super::{
    App, Screen, SourceHostControl,
    clock::{HostFrame, ui_tick_clock_running},
    custom_level_source, source_host_control, truncate,
};
use crate::input::{InputState, SourceScreenActionEdges, UiButton};
use spelunky_core::{Game, InputFrame};
use winit::keyboard::KeyCode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PauseFrame {
    ContinueUpdate,
    ResumeSourceTick,
    ExitUpdate,
}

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
        queue_paused_host_key(screen, key, &mut self.host_keys)
    }

    pub(super) fn queue_cheats(&mut self, screen: Screen) -> bool {
        queue_paused_cheats_key(screen, &mut self.port_actions)
    }

    pub(super) fn queue_menu_key(&mut self, screen: Screen, key: KeyCode) -> bool {
        queue_paused_menu_key(screen, key, &mut self.port_actions)
    }

    pub(super) fn suppress_menu_edges(&self, input: &InputState, buttons: &mut Vec<UiButton>) {
        suppress_pause_menu_screen_transition_edges(
            buttons,
            input,
            &self.controller,
            self.start_requested,
        );
    }

    pub(super) fn playing_tick(&mut self, input: &mut InputState) -> (InputFrame, bool) {
        let (input, keyboard_edges, controller, resumed) =
            take_playing_source_tick(input, &mut self.controller, &mut self.resumed_input);
        if resumed {
            return (input, false);
        }
        let source_input = source_screen_control_input(keyboard_edges, controller);
        let mut start =
            source_screen_start_pressed(std::mem::take(&mut self.start_requested), controller);
        (input, take_playing_pause_request(&source_input, &mut start))
    }
}

pub(super) fn reset_gameplay_input(
    input: &mut InputState,
    game: Option<&mut Game>,
    preserve_levels: bool,
) {
    if preserve_levels {
        input.clear_gameplay_preserving_levels();
    } else {
        input.clear_gameplay();
    }
    if let Some(game) = game {
        game.clear_direction_input_history();
    }
}

pub(super) fn screen_transition_preserves_gameplay_levels(previous: Screen, next: Screen) -> bool {
    matches!(
        (previous, next),
        (Screen::Playing, Screen::Pause)
            | (Screen::Pause, Screen::Playing)
            | (Screen::Playing, Screen::Donation)
    )
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SourceControllerBeginStep {
    pub(super) bomb_pressed: bool,
    pub(super) rope_pressed: bool,
    pub(super) start_pressed: bool,
}

#[derive(Default)]
pub(super) struct SourceControllerStep {
    pub(super) previous: SourceControllerBeginStep,
}

impl SourceControllerStep {
    fn has_pending_pause_action(&self) -> bool {
        self.previous.bomb_pressed || self.previous.rope_pressed || self.previous.start_pressed
    }

    /// Return the gamepad state visible to this source Begin Step, then retain
    /// the just-sampled edges for the next fixed source tick.
    pub(super) fn advance(
        &mut self,
        sampled: SourceScreenActionEdges,
    ) -> SourceControllerBeginStep {
        let next = SourceControllerBeginStep {
            bomb_pressed: sampled.bomb_pressed,
            rope_pressed: sampled.rope_pressed,
            start_pressed: sampled.start_pressed,
        };
        std::mem::replace(&mut self.previous, next)
    }

    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }
}

pub(super) fn source_screen_control_input(
    keyboard: SourceScreenActionEdges,
    controller: SourceControllerBeginStep,
) -> spelunky_core::InputFrame {
    spelunky_core::InputFrame {
        bomb_pressed: keyboard.bomb_pressed || controller.bomb_pressed,
        rope_pressed: keyboard.rope_pressed || controller.rope_pressed,
        ..Default::default()
    }
}

pub(super) fn source_screen_start_pressed(
    keyboard: bool,
    controller: SourceControllerBeginStep,
) -> bool {
    keyboard || controller.start_pressed
}

pub(super) fn take_playing_source_tick(
    input: &mut InputState,
    source_controller_step: &mut SourceControllerStep,
    resume_input: &mut Option<InputFrame>,
) -> (
    InputFrame,
    SourceScreenActionEdges,
    SourceControllerBeginStep,
    bool,
) {
    if let Some(input) = resume_input.take() {
        // Pause's Begin Step already advanced controller edges for this source
        // tick. Reuse its exact Player input and do not advance the latch twice.
        return (
            input,
            SourceScreenActionEdges::default(),
            SourceControllerBeginStep::default(),
            true,
        );
    }
    let (input, keyboard_edges, controller_edges) = input.take_source_tick_phased();
    let controller = source_controller_step.advance(controller_edges);
    (input, keyboard_edges, controller, false)
}

pub(super) fn reactivate_instances_after_pause(
    previous: Screen,
    next: Screen,
    game: Option<&mut Game>,
) {
    if previous == Screen::Pause && next == Screen::Playing {
        if let Some(game) = game {
            spelunky_core::dispatcher::activate_all(game);
        }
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PauseMenuAction {
    Resume,
    Settings,
    Editor,
    Title,
    Cheats,
}

impl PauseMenuAction {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Resume => "RESUME",
            Self::Settings => "SETTINGS",
            Self::Editor => "RETURN TO EDITOR",
            Self::Title => "TITLE",
            Self::Cheats => "CHEATS",
        }
    }
}

pub(super) fn pause_menu_actions(editor_play: bool) -> &'static [PauseMenuAction] {
    use PauseMenuAction::*;
    if editor_play {
        &[Resume, Settings, Editor, Title, Cheats]
    } else {
        &[Resume, Settings, Title, Cheats]
    }
}

pub(super) fn cheats_return_screen(from: Screen) -> Screen {
    match from {
        Screen::Playing | Screen::Pause => from,
        _ => Screen::Pause,
    }
}

pub(super) fn pause_menu_action(
    selection: usize,
    editor_play: bool,
    game: Option<&mut Game>,
) -> PauseMenuAction {
    let action = pause_menu_actions(editor_play)
        .get(selection)
        .copied()
        .unwrap_or(PauseMenuAction::Cheats);
    if action == PauseMenuAction::Title
        && !editor_play
        && let Some(game) = game
    {
        game.flags.insert("reset_run_on_hub".into());
    }
    action
}

pub(super) fn configured_pause_key(
    bindings: &std::collections::BTreeMap<String, String>,
    key: KeyCode,
) -> bool {
    key == KeyCode::Escape
        || bindings.get("pause").is_some_and(|keys| {
            keys.split(',')
                .any(|name| name.trim() == format!("{key:?}"))
        })
}

pub(super) fn queue_paused_host_key(
    screen: Screen,
    key: KeyCode,
    pending: &mut Vec<KeyCode>,
) -> bool {
    if screen == Screen::Pause && matches!(key, KeyCode::F1 | KeyCode::F10) {
        pending.push(key);
        true
    } else {
        false
    }
}

pub(super) fn queue_paused_cheats_key(screen: Screen, pending: &mut Vec<PausePortAction>) -> bool {
    if screen == Screen::Pause {
        pending.push(PausePortAction::Cheats);
        true
    } else {
        false
    }
}

fn pause_menu_transition_key(key: KeyCode) -> bool {
    matches!(key, KeyCode::Enter | KeyCode::Escape)
}

pub(super) fn queue_paused_menu_key(
    screen: Screen,
    key: KeyCode,
    pending: &mut Vec<PausePortAction>,
) -> bool {
    if screen == Screen::Pause && pause_menu_transition_key(key) {
        pending.push(PausePortAction::MenuKey(key));
        true
    } else {
        false
    }
}

fn pause_source_control_pending(
    input: &InputState,
    controller_step: &SourceControllerStep,
    keyboard_start_pending: bool,
) -> bool {
    let keyboard_edges = input.pending_keyboard_source_edges();
    let controller_edges = input.pending_source_tick_controller_edges();
    controller_step.has_pending_pause_action()
        || keyboard_start_pending
        || keyboard_edges.bomb_pressed
        || keyboard_edges.rope_pressed
        || controller_edges.bomb_pressed
        || controller_edges.rope_pressed
        || controller_edges.start_pressed
}

pub(super) fn take_ready_pause_actions<T>(
    screen: Screen,
    input: &InputState,
    controller_step: &SourceControllerStep,
    keyboard_start_pending: bool,
    pending: &mut Vec<T>,
) -> Vec<T> {
    if screen != Screen::Pause {
        pending.clear();
        return Vec::new();
    }
    if pause_source_control_pending(input, controller_step, keyboard_start_pending) {
        return Vec::new();
    }
    std::mem::take(pending)
}

#[cfg(test)]
pub(super) fn source_pause_control_precedes_hardcoded_key(
    screen: Screen,
    input: &InputState,
    bindings: &std::collections::BTreeMap<String, String>,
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
        || pause_source_control_pending(input, controller_step, keyboard_start_pending)
}

pub(super) fn suppress_pause_menu_screen_transition_edges(
    buttons: &mut Vec<UiButton>,
    input: &InputState,
    controller_step: &SourceControllerStep,
    keyboard_start_pending: bool,
) {
    if pause_source_control_pending(input, controller_step, keyboard_start_pending) {
        // Classic resolves its pause Begin Step actions before the host's
        // additional menu. Confirm/Cancel can leave Pause and clear the source
        // edge, so defer those edges until the source control gets its tick.
        buttons.retain(|button| !matches!(button, UiButton::Confirm | UiButton::Cancel));
    }
}

pub(super) fn source_keyboard_pause_requested(
    game: Option<&Game>,
    key: KeyCode,
    bindings: &std::collections::BTreeMap<String, String>,
) -> bool {
    configured_pause_key(bindings, key)
        && game
            .is_none_or(|game| spelunky_core::opening::source_pause_allowed(game.opening.as_ref()))
}

pub(super) fn take_playing_pause_request(
    input: &spelunky_core::InputFrame,
    pending: &mut bool,
) -> bool {
    let start = std::mem::take(pending);
    start && !input.bomb_pressed && !input.rope_pressed
}

pub(super) fn source_controller_pause_requested(game: Option<&Game>, button: UiButton) -> bool {
    button == UiButton::Pause
        && game
            .is_none_or(|game| spelunky_core::opening::source_pause_allowed(game.opening.as_ref()))
}

pub(super) fn source_paused_control(
    game: Option<&Game>,
    input: &spelunky_core::InputFrame,
    start: bool,
) -> Option<SourcePausedControl> {
    if input.bomb_pressed {
        Some(if game.is_some_and(can_source_suicide) {
            SourcePausedControl::Suicide
        } else {
            SourcePausedControl::Blocked
        })
    } else if input.rope_pressed {
        Some(SourcePausedControl::Quit)
    } else if start {
        Some(SourcePausedControl::Resume)
    } else {
        None
    }
}
pub(super) fn source_pause_summary(
    game: &Game,
    controller_enabled: bool,
    custom_levels: &std::collections::BTreeMap<String, String>,
) -> Vec<String> {
    let mut lines = Vec::new();
    if game.is_level() {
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
        lines.push(format!("MONEY: {}", game.player.money));
        lines.push(format!(
            "KILLS: {}",
            game.data.get("kills").copied().unwrap_or(0.0) as u32
        ));
        let level_time = game.data.get("xtime").copied().unwrap_or(0.0);
        let run_time = game.data.get("time").copied().unwrap_or(0.0);
        lines.push(format!(
            "TIME:  {} / {}",
            source_pause_clock(level_time),
            source_pause_clock(run_time)
        ));
        lines.push(format!(
            "SAVES: {}",
            game.data.get("damsels").copied().unwrap_or(0.0) as u32
        ));
    }
    lines.push(if controller_enabled {
        if game.is_level() {
            "START-RETURN  BOMB-DIE  ROPE-QUIT".into()
        } else {
            "START-RETURN  ROPE-QUIT".into()
        }
    } else if game.is_level() {
        "ESC-RETURN  F1-DIE  F10-QUIT".into()
    } else {
        "ESC-RETURN  F10-QUIT".into()
    });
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
        if queue_paused_menu_key(self.screen, key, &mut self.pause_input.port_actions) {
            return;
        }
        self.menu_key(key, None, self.control);
    }

    pub(super) fn advance_paused_frame(&mut self, host_frame: HostFrame) -> PauseFrame {
        if self.screen != Screen::Pause
            || !ui_tick_clock_running(self.screen, self.focused, self.occluded)
        {
            return PauseFrame::ContinueUpdate;
        }

        let frame = self
            .timing
            .advance_with_presentation_cap(host_frame, self.store.data.settings.frame_cap);
        for _ in 0..frame.ticks {
            let (tick_input, keyboard_edges, controller_edges) =
                self.input.take_source_tick_phased();
            let controller = self.pause_input.controller.advance(controller_edges);
            let source_input = source_screen_control_input(keyboard_edges, controller);
            let start = source_screen_start_pressed(
                std::mem::take(&mut self.pause_input.start_requested),
                controller,
            );
            if let Some(control) = source_paused_control(self.game.as_ref(), &source_input, start) {
                // Any source pause-control branch consumes the parallel
                // port-menu edge, including Bomb when its suicide guard
                // blocks the actual action.
                self.pause_input.port_actions.clear();
                // Bomb's branch consumes Rope/Start even if its room/life guard fails.
                match control {
                    SourcePausedControl::Blocked => {}
                    SourcePausedControl::Suicide => {
                        self.pause_input.resumed_input = Some(tick_input);
                        let stop_music = self.game.as_mut().is_some_and(apply_source_pause_suicide);
                        self.screen(Screen::Playing);
                        if stop_music {
                            self.audio.stop_all_music();
                        }
                        return PauseFrame::ResumeSourceTick;
                    }
                    SourcePausedControl::Quit => {
                        self.request_app_exit();
                        return PauseFrame::ExitUpdate;
                    }
                    SourcePausedControl::Resume => {
                        // Classic resumes in oScreen Begin Step, then the
                        // later player Step still sees this frame's action
                        // edges, including newly sampled gamepad edges.
                        self.pause_input.resumed_input = Some(tick_input);
                        self.screen(Screen::Playing);
                        return PauseFrame::ResumeSourceTick;
                    }
                }
                if self.screen != Screen::Pause {
                    break;
                }
            }

            // Classic's Begin Step resolves Bomb, Rope, and Start before
            // the object's F1/F10 key events. Keep the host shortcuts
            // queued across the controller's one-tick source latch, then
            // dispatch them in their original keydown order.
            let ready_host_keys = take_ready_pause_actions(
                self.screen,
                &self.input,
                &self.pause_input.controller,
                self.pause_input.start_requested,
                &mut self.pause_input.host_keys,
            );
            for key in ready_host_keys {
                if self.screen != Screen::Pause || self.exit_requested {
                    break;
                }
                self.flush_source_music();
                if let Some(control) = source_host_control(self.screen, self.game.as_ref(), key) {
                    let resumes_source_tick = control == SourceHostControl::Suicide;
                    if resumes_source_tick {
                        self.pause_input.resumed_input = Some(tick_input);
                    }
                    self.dispatch_source_host_control(control);
                    if resumes_source_tick {
                        return PauseFrame::ResumeSourceTick;
                    }
                }
            }
            if self.screen != Screen::Pause || self.exit_requested {
                break;
            }

            let ready_port_actions = take_ready_pause_actions(
                self.screen,
                &self.input,
                &self.pause_input.controller,
                self.pause_input.start_requested,
                &mut self.pause_input.port_actions,
            );
            for action in ready_port_actions {
                if self.screen != Screen::Pause || self.exit_requested {
                    break;
                }
                match action {
                    PausePortAction::Cheats => self.open_cheats(),
                    PausePortAction::MenuKey(key) => self.menu_key(key, None, false),
                }
            }
            if self.screen != Screen::Pause || self.exit_requested {
                break;
            }
        }
        PauseFrame::ContinueUpdate
    }
}
