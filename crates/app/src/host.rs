//! Window lifecycle, menus, platform services, and fixed-step game integration.
use crate::{
    atlas::Atlas,
    audio::Audio,
    cheat_ui::CheatUi,
    donation_ui::{self, TransitionDonation},
    editor_ui::{EditorCommand, EditorUi},
    input::{InputState, SourceScreenActionEdges, UiButton, classic_keyboard_key},
    performance::{FrameSample, Profiler, Stamp},
    renderer::{DrawQuad, Renderer},
    scene::{self, rect, text},
    settings_ui::{SettingsAudioAction, SettingsCommand, SettingsUi},
    storage::{Record, Store},
    timing::FixedClock,
    viewport::Viewport,
};
#[cfg(test)]
use spelunky_core::Area;
use spelunky_core::{Game, GameEvent, InputFrame, RunState, SourceMusicCommand, SourceMusicState};
use std::sync::Arc;
use winit::{
    application::ApplicationHandler,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{KeyCode, PhysicalKey},
    window::{Fullscreen, Window, WindowId},
};

mod level_selector;

use level_selector::LevelSelector;

const WHITE: [f32; 4] = [1.0, 0.95, 0.85, 1.0];
const GOLD: [f32; 4] = [1.0, 0.78, 0.30, 1.0];
const ABOUT_CONTROL_HINT: &str = "C CYCLE, A BOMB, S ROPE, F FLARE";
const TITLE_MENU_ITEMS: [&str; 11] = [
    "START ADVENTURE",
    "TUTORIAL",
    "PLAY ORIGINAL HUB",
    "CUSTOM LEVELS",
    "LEVEL EDITOR",
    "SHORTCUTS",
    "SETTINGS / CONTROLS",
    "HIGH SCORES",
    "EXTENDED STATS",
    "ABOUT / LICENSE",
    "FULLSCREEN",
];
#[cfg(target_arch = "wasm32")]
const PAUSE_MENU_STATE_EVENT: &str = "spelunky-pause-menu-state";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screen {
    Title,
    Playing,
    Pause,
    Settings,
    Cheats,
    Editor,
    Custom,
    Shortcuts,
    Records,
    Stats,
    About,
    Finished,
    Donation,
}

fn source_cursor_visible(screen: Screen, editor: &EditorUi) -> bool {
    screen == Screen::Custom || (screen == Screen::Editor && editor.is_source_edit_mode())
}

enum UserEvent {
    Ready(Result<(Renderer, Atlas), String>),
    #[cfg(target_arch = "wasm32")]
    BrowserFullscreenChanged(bool),
    #[cfg(target_arch = "wasm32")]
    BrowserWindowFocusChanged(bool),
    #[cfg(target_arch = "wasm32")]
    Imported(String, String),
    #[cfg(target_arch = "wasm32")]
    ImportedDirectory(Vec<(String, String)>),
    #[cfg(target_arch = "wasm32")]
    ImportError(String),
    #[cfg(target_arch = "wasm32")]
    StatsImported(String),
    #[cfg(target_arch = "wasm32")]
    StatsImportError(String),
}

fn lifetime_stats_summary_lines(stats: &spelunky_core::statistics::LifetimeStats) -> Vec<String> {
    let sum = |values: &[u64]| {
        values
            .iter()
            .fold(0_u64, |total, value| total.saturating_add(*value))
    };
    vec![
        format!(
            "CRATES OPENED: {}   CHESTS OPENED: {}",
            stats.total_crates, stats.total_chests
        ),
        format!(
            "IDOLS GRABBED: {}   IDOLS CONVERTED: {}",
            stats.idols_grabbed, stats.idols_converted
        ),
        format!("DAMSELS GRABBED: {}", stats.damsels_grabbed),
        format!("KISSES BOUGHT: {}", stats.kisses_bought),
        format!("DAMSELS BOUGHT: {}", stats.damsels_bought),
        format!("DAMSELS SAVED: {}", stats.damsels_saved_total),
        format!("DAMSELS KILLED: {}", stats.damsels_killed_total),
        format!(
            "ITEMS BOUGHT: {}   ITEMS STOLEN: {}",
            stats.items_bought, stats.items_stolen
        ),
        format!("DICE GAMES PLAYED: {}", stats.dice_games_played),
        format!(
            "DICE GAMES WON: {}   DICE GAMES LOST: {}",
            stats.dice_games_won, stats.dice_games_lost
        ),
        format!(
            "LEVEL DEATHS: {}   ENEMY DEATHS: {}",
            sum(&stats.level_deaths),
            sum(&stats.enemy_deaths)
        ),
        format!(
            "MISC DEATHS: {}   ENEMY KILLS: {}",
            sum(&stats.misc_deaths),
            stats.total_enemy_kills()
        ),
    ]
}

/// Presentation history becomes usable only after a tick in the current room.
/// A frame sampled before a menu action must not advance a newly resumed game.
struct HostTiming {
    clock: FixedClock,
    last_frame: f64,
    generation: u64,
    alpha: f64,
    alpha_sample: Option<f64>,
    history_ready: bool,
}
impl Default for HostTiming {
    fn default() -> Self {
        Self {
            clock: FixedClock::new(),
            last_frame: 0.,
            generation: 0,
            alpha: 0.,
            alpha_sample: None,
            history_ready: false,
        }
    }
}
#[derive(Clone, Copy)]
struct HostFrame {
    sampled_at: f64,
    elapsed: f64,
    generation: u64,
}
impl HostTiming {
    fn reset(&mut self, now: f64) {
        self.clock.reset();
        self.last_frame = now;
        self.generation = self.generation.wrapping_add(1);
        self.history_ready = false;
        self.alpha_sample = None;
    }
    fn reset_for_suspension(
        &mut self,
        now: f64,
        input: &mut InputState,
        source_controller_step: &mut SourceControllerStep,
    ) {
        self.reset(now);
        input.clear_for_suspension();
        source_controller_step.clear();
    }
    fn begin_frame(&mut self, now: f64) -> HostFrame {
        let frame = HostFrame {
            sampled_at: now,
            elapsed: (now - self.last_frame).max(0.),
            generation: self.generation,
        };
        self.last_frame = now;
        frame
    }
    #[cfg(test)]
    fn advance(&mut self, frame: HostFrame) -> crate::timing::FrameStep {
        self.advance_with_presentation_cap(frame, None)
    }
    fn advance_with_presentation_cap(
        &mut self,
        frame: HostFrame,
        cap: Option<u32>,
    ) -> crate::timing::FrameStep {
        let elapsed = if frame.generation == self.generation {
            frame.elapsed
        } else {
            0.
        };
        let step = self.clock.advance_with_presentation_cap(elapsed, cap);
        self.alpha = step.alpha;
        self.alpha_sample = (frame.generation == self.generation && frame.sampled_at.is_finite())
            .then_some(frame.sampled_at);
        step
    }
    fn advance_source_resume_tick(
        &mut self,
        sampled_at: f64,
        cap: Option<u32>,
    ) -> crate::timing::FrameStep {
        // Classic resolves Start/F1 in oScreen's Begin Step, then continues
        // into oGame's Step on that same logical source tick. screen() has
        // already reset the clock generation, so give only that admitted
        // source tick to the resumed game; never reuse the stale HostFrame's
        // elapsed time from before the transition.
        let frame = HostFrame {
            sampled_at,
            elapsed: 1. / f64::from(spelunky_core::TICK_RATE),
            generation: self.generation,
        };
        self.advance_with_presentation_cap(frame, cap)
    }
    fn alpha(&self) -> f64 {
        if self.history_ready { self.alpha } else { 1. }
    }
    /// Account for update work without consuming it from the fixed clock.
    /// The next advance still receives the complete elapsed frame interval.
    fn render_alpha(&self, now: f64, running: bool) -> f64 {
        let alpha = self.alpha();
        if !running || !self.history_ready {
            return alpha;
        }
        let Some(sampled_at) = self.alpha_sample else {
            return alpha;
        };
        if !now.is_finite() || now < sampled_at {
            return alpha;
        }
        (alpha + (now - sampled_at) * f64::from(spelunky_core::TICK_RATE)).clamp(0., 1.)
    }
}

fn render_clock_running(
    screen: Screen,
    focused: bool,
    occluded: bool,
    game: Option<&Game>,
) -> bool {
    focused
        && !occluded
        && (screen == Screen::Playing
            || (screen == Screen::Finished
                && game.is_some_and(|game| game.state == RunState::Dead)))
}

fn simulation_clock_running(
    screen: Screen,
    focused: bool,
    occluded: bool,
    game: Option<&Game>,
    sfx_preload_ready: bool,
) -> bool {
    sfx_preload_ready && render_clock_running(screen, focused, occluded, game)
}

/// Keep simulation activation aligned with the currently rendered world view.
/// Classic still advances at its fixed source tick rate; this only controls
/// which actors are in the viewport's active region on each admitted tick.
fn configure_simulation_view(game: &mut Game, screen: Screen, viewport: Viewport) {
    let expanded_world_is_ticking =
        screen == Screen::Playing || (screen == Screen::Finished && game.state == RunState::Dead);
    let (width, height) = if expanded_world_is_ticking {
        (f64::from(viewport.width), f64::from(viewport.height))
    } else {
        (spelunky_core::VIEW_WIDTH, spelunky_core::VIEW_HEIGHT)
    };
    game.set_simulation_view_extent(width, height)
        .expect("simulation view is a valid source-logical extent");
}

fn ui_tick_clock_running(screen: Screen, focused: bool, occluded: bool) -> bool {
    focused
        && !occluded
        && matches!(
            screen,
            Screen::Pause | Screen::Settings | Screen::Editor | Screen::Donation
        )
}

fn apply_sfx_startup_gate(
    screen: Screen,
    sfx_preload_ready: bool,
    preload_was_ready: &mut bool,
    now: f64,
    timing: &mut HostTiming,
    input: &mut InputState,
    source_controller_step: &mut SourceControllerStep,
) {
    let gameplay_screen = matches!(screen, Screen::Playing | Screen::Finished);
    if !sfx_preload_ready {
        // The intro is already a live Game when App::new returns. Discard
        // gameplay edges and elapsed time while its SFX warm-up completes.
        if gameplay_screen {
            input.clear_gameplay();
            source_controller_step.clear();
            timing.reset(now);
        }
        *preload_was_ready = false;
    } else {
        if gameplay_screen && !*preload_was_ready {
            // The HostFrame was sampled before readiness was checked. Retire
            // it so time spent waiting for the final decode cannot become a
            // gameplay tick on the ready edge.
            timing.reset(now);
        }
        *preload_was_ready = true;
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn native_window_is_presentable(focused: bool, occluded: bool, width: u32, height: u32) -> bool {
    focused && !occluded && width > 0 && height > 0
}

#[cfg(any(target_arch = "wasm32", test))]
fn browser_resume_focus(document_focused: bool, active_element_is_canvas: bool) -> bool {
    document_focused && active_element_is_canvas
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AudioPolicy {
    pause_all: bool,
    mute_music: bool,
}

fn audio_policy(
    screen: Screen,
    settings_return: Screen,
    focused: bool,
    occluded: bool,
) -> AudioPolicy {
    AudioPolicy {
        pause_all: !focused || occluded,
        mute_music: matches!(screen, Screen::Pause | Screen::Cheats)
            || (screen == Screen::Settings && settings_return == Screen::Pause),
    }
}

/// Classic's playSound is keyed by a global resource, not an object position.
/// Only an explicit SS_SetSoundPan call changes its per-resource stereo pan.
fn source_sound_pan(_position: spelunky_core::Vec2) -> f32 {
    0.0
}

pub fn run() -> Result<(), String> {
    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .build()
        .map_err(|e| e.to_string())?;
    let app = App::new(event_loop.create_proxy());
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut app = app;
        for path in std::env::args()
            .skip(1)
            .filter(|path| is_level_argument(path))
        {
            match crate::editor_io::read_native_level_contents(std::path::Path::new(&path)) {
                Ok(text) => app.import_level(path, text),
                Err(error) => app.message = format!("IMPORT FAILED: {error}"),
            }
        }
        event_loop.run_app(&mut app).map_err(|e| e.to_string())
    }
    #[cfg(target_arch = "wasm32")]
    {
        use winit::platform::web::EventLoopExtWebSys;
        event_loop.spawn_app(app);
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn is_level_argument(path: &str) -> bool {
    let basename = path.rsplit(['/', '\\']).next().unwrap_or(path);
    basename.len() > 4 && basename.to_ascii_lowercase().ends_with(".lvl")
}

struct App {
    proxy: Option<EventLoopProxy<UserEvent>>,
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    atlas: Option<Atlas>,
    input: InputState,
    audio: Audio,
    #[cfg(target_arch = "wasm32")]
    audio_activation_prompt: bool,
    source_music: SourceMusicState,
    store: Store,
    custom_level_catalog: std::collections::BTreeMap<String, String>,
    #[cfg(not(target_arch = "wasm32"))]
    native_custom_level_paths: std::collections::BTreeMap<String, std::path::PathBuf>,
    unreadable_custom_levels: std::collections::BTreeSet<String>,
    timing: HostTiming,
    sfx_preload_was_ready: bool,
    scene_buffers: scene::SceneBuffers,
    profiler: Profiler,
    game: Option<Game>,
    screen: Screen,
    pause_summary: Vec<String>,
    settings_return: Screen,
    cheats_return: Screen,
    selection: usize,
    level_selector: LevelSelector,
    settings_ui: SettingsUi,
    cheat_ui: CheatUi,
    editor: EditorUi,
    editor_play: bool,
    /// Classic's global.prevCustomLevel survives a test return to rLevelEditor.
    /// Keep its editor-test value for retests, then clear it when the session ends.
    editor_test_previous_level: String,
    donation: Option<TransitionDonation>,
    donation_cancel_requested: bool,
    recorded: bool,
    cinematic_action: bool,
    credits_keyboard_skip: bool,
    pause_start_requested: bool,
    pending_pause_host_keys: Vec<KeyCode>,
    pending_pause_port_actions: Vec<PausePortAction>,
    source_controller_step: SourceControllerStep,
    resume_gameplay_input: Option<InputFrame>,
    exit_requested: bool,
    browser_ended: bool,
    focused: bool,
    occluded: bool,
    #[cfg(target_arch = "wasm32")]
    browser_render_sequence: u64,
    #[cfg(target_arch = "wasm32")]
    test_source_step: Option<js_sys::Function>,
    #[cfg(not(target_arch = "wasm32"))]
    next_frame: f64,
    #[cfg(not(target_arch = "wasm32"))]
    next_frame_cap: Option<u32>,
    #[cfg(target_arch = "wasm32")]
    presentation_cadence: crate::timing::PresentationCadence,
    system_cursor_visible: bool,
    cursor: [f32; 2],
    cursor_physical: Option<[f64; 2]>,
    mouse_left: bool,
    mouse_right: bool,
    control: bool,
    #[cfg(target_arch = "wasm32")]
    browser_shortcuts: Option<crate::browser_shortcuts::BrowserShortcutModifiers>,
    #[cfg(target_arch = "wasm32")]
    browser_fullscreen_listener: Option<wasm_bindgen::closure::Closure<dyn FnMut(web_sys::Event)>>,
    #[cfg(target_arch = "wasm32")]
    browser_focus_listener: Option<wasm_bindgen::closure::Closure<dyn FnMut(web_sys::Event)>>,
    message: String,
    message_until: f64,
    message_simulated: bool,
    source_message: Option<spelunky_core::SourceMessage>,
    drawn_source_message: Option<spelunky_core::SourceMessage>,
    #[cfg(not(target_arch = "wasm32"))]
    epoch: std::time::Instant,
}
/// A source assignment replaces both global strings and their lifetime. Retire
/// the modern wall-clock toast permanently instead of revealing it on expiry.
fn replace_source_dialogue(
    bare: &mut String,
    until: &mut f64,
    simulated: &mut bool,
    logical: &mut Option<spelunky_core::SourceMessage>,
    message: &spelunky_core::SourceMessage,
) {
    bare.clear();
    *until = 0.0;
    *simulated = true;
    *logical = Some(message.clone());
}

/// Screen Begin's text predates this tick's producers in BOTH brightness modes.
/// Retaining this immutable choice also freezes it during a manual pause.
fn begin_source_message(
    game: &Game,
    previous: Option<&spelunky_core::SourceMessage>,
) -> Option<spelunky_core::SourceMessage> {
    game.presentation()
        .data
        .get("source_message_begin_timer")
        .is_some_and(|timer| *timer > 0.0)
        .then(|| previous.cloned())
        .flatten()
}

fn clear_source_dialogue_on_transition(
    source_message: &mut Option<spelunky_core::SourceMessage>,
    drawn_source_message: &mut Option<spelunky_core::SourceMessage>,
) {
    *source_message = None;
    *drawn_source_message = None;
}

/// A modern notice does not assign or clear either source global string.
fn replace_host_toast(
    bare: &mut String,
    until: &mut f64,
    simulated: &mut bool,
    message: &str,
    expiry: f64,
) {
    *bare = message.into();
    *until = expiry;
    *simulated = false;
}

/// Reset gameplay input without advancing the simulation.
fn reset_gameplay_input(input: &mut InputState, game: Option<&mut Game>, preserve_levels: bool) {
    if preserve_levels {
        input.clear_gameplay_preserving_levels();
    } else {
        input.clear_gameplay();
    }
    if let Some(game) = game {
        game.clear_direction_input_history();
    }
}

fn screen_transition_preserves_gameplay_levels(previous: Screen, next: Screen) -> bool {
    matches!(
        (previous, next),
        (Screen::Playing, Screen::Pause)
            | (Screen::Pause, Screen::Playing)
            | (Screen::Playing, Screen::Donation)
    )
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
struct SourceControllerBeginStep {
    bomb_pressed: bool,
    rope_pressed: bool,
    start_pressed: bool,
}

#[derive(Default)]
struct SourceControllerStep {
    previous: SourceControllerBeginStep,
}

impl SourceControllerStep {
    fn has_pending_pause_action(&self) -> bool {
        self.previous.bomb_pressed || self.previous.rope_pressed || self.previous.start_pressed
    }

    /// Return the gamepad state visible to this source Begin Step, then retain
    /// the just-sampled edges for the next fixed source tick.
    fn advance(&mut self, sampled: SourceScreenActionEdges) -> SourceControllerBeginStep {
        let next = SourceControllerBeginStep {
            bomb_pressed: sampled.bomb_pressed,
            rope_pressed: sampled.rope_pressed,
            start_pressed: sampled.start_pressed,
        };
        std::mem::replace(&mut self.previous, next)
    }

    fn clear(&mut self) {
        *self = Self::default();
    }
}

fn source_screen_control_input(
    keyboard: SourceScreenActionEdges,
    controller: SourceControllerBeginStep,
) -> spelunky_core::InputFrame {
    spelunky_core::InputFrame {
        bomb_pressed: keyboard.bomb_pressed || controller.bomb_pressed,
        rope_pressed: keyboard.rope_pressed || controller.rope_pressed,
        ..Default::default()
    }
}

fn source_screen_start_pressed(keyboard: bool, controller: SourceControllerBeginStep) -> bool {
    keyboard || controller.start_pressed
}

fn take_playing_source_tick(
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

fn reactivate_instances_after_pause(previous: Screen, next: Screen, game: Option<&mut Game>) {
    if previous == Screen::Pause && next == Screen::Playing {
        if let Some(game) = game {
            spelunky_core::dispatcher::activate_all(game);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TitleMenuAction {
    OpenTitleHub,
    ConfirmSelection(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TitleMenuConfirm {
    StartAdventure,
    Tutorial,
    OpenHub(spelunky_core::hub::HubKind),
    SourceControl(SourceHostControl),
    Shortcuts,
    Settings,
    ExtendedStats,
    About,
    Fullscreen,
}

fn title_menu_confirm(selection: usize) -> Option<TitleMenuConfirm> {
    use spelunky_core::hub::HubKind;

    Some(match selection {
        0 => TitleMenuConfirm::StartAdventure,
        1 => TitleMenuConfirm::Tutorial,
        2 => TitleMenuConfirm::OpenHub(HubKind::Title),
        3 | 4 => TitleMenuConfirm::SourceControl(title_menu_source_control(selection)?),
        5 => TitleMenuConfirm::Shortcuts,
        6 => TitleMenuConfirm::Settings,
        7 => TitleMenuConfirm::OpenHub(HubKind::Scores),
        8 => TitleMenuConfirm::ExtendedStats,
        9 => TitleMenuConfirm::About,
        10 => TitleMenuConfirm::Fullscreen,
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StatsMenuAction {
    Import,
    Export,
    RunHistory,
    Back,
}

fn stats_menu_action(selection: usize) -> Option<StatsMenuAction> {
    Some(match selection {
        0 => StatsMenuAction::Import,
        1 => StatsMenuAction::Export,
        2 => StatsMenuAction::RunHistory,
        3 => StatsMenuAction::Back,
        _ => return None,
    })
}

fn title_menu_action(
    physical_key: KeyCode,
    mapped_key: KeyCode,
    selection: usize,
) -> Option<TitleMenuAction> {
    // Classic oTitle's Escape route restarts rTitle at the title rope start;
    // it enters the authored title hub instead of starting a campaign.
    if physical_key == KeyCode::Escape {
        Some(TitleMenuAction::OpenTitleHub)
    } else if mapped_key == KeyCode::Enter {
        Some(TitleMenuAction::ConfirmSelection(selection))
    } else {
        None
    }
}

fn title_menu_source_control(selection: usize) -> Option<SourceHostControl> {
    match selection {
        3 => Some(SourceHostControl::CustomLevels),
        4 => Some(SourceHostControl::Editor),
        _ => None,
    }
}

fn title_adventure_starts_tutorial(first_time: bool) -> bool {
    first_time
}

/// The title's Start Adventure action stands in for Classic's `xSTART` portal.
/// That portal clears `firstTime` for this process; the persisted profile is
/// already marked as past its one-time startup by Store's serialized form.
/// The separate Tutorial action leaves the current process flag alone.
fn consume_title_start_onboarding(game: &mut Game, data: &mut crate::storage::SaveData) {
    if game.flags.remove("first_time") {
        data.first_time = false;
    }
}

fn settings_entry_stops_music(settings_return: Screen) -> bool {
    settings_return != Screen::Pause
}

fn settings_audio_action_for_screen(
    settings_return: Screen,
    action: Option<SettingsAudioAction>,
) -> Option<SettingsAudioAction> {
    (settings_return != Screen::Pause)
        .then_some(action)
        .flatten()
}

impl App {
    fn new(proxy: EventLoopProxy<UserEvent>) -> Self {
        Self::new_with_store(Some(proxy), Store::load())
    }
    #[cfg(test)]
    fn new_for_test(store: Store) -> Self {
        Self::new_with_store(None, store)
    }
    fn new_with_store(proxy: Option<EventLoopProxy<UserEvent>>, store: Store) -> Self {
        let custom_level_catalog = store.data.custom_levels.clone();
        let mut audio = Audio::new();
        // Classic applies the saved effects level to every loaded sound once
        // during initialization. Live slider changes are resource-specific.
        audio.set_volumes(
            store.data.settings.music_volume,
            store.data.settings.effects_volume,
        );
        let sfx_preload_was_ready = audio.sfx_preload_ready();
        let mut input = InputState::default();
        input.set_bindings(&store.data.settings.bindings);
        input.set_controller_bindings(&store.data.settings.controller_bindings);
        input.set_browser_direction_bindings(store.data.settings.browser_direction_bindings);
        // Classic suppresses the saved controller mode for this session when
        // both supported joystick slots are empty at startup.
        input.update_gamepad();
        input.initialize_controller_enabled(crate::input::startup_controller_enabled(
            store.data.settings.controller_enabled,
            input.gamepad_available(),
        ));
        let source_music = SourceMusicState::default();
        let mut game = Game::shell_with_music(
            wall_seed(),
            store.data.settings.rules,
            source_music.session_state(),
        );
        game.set_graphics_high(store.data.settings.graphics_high);
        hydrate_run(&mut game, &store.data);
        spelunky_core::opening::begin_intro(&mut game);
        let editor = fresh_editor_for_game(Some(&game));
        Self {
            proxy,
            window: None,
            renderer: None,
            atlas: None,
            input,
            audio,
            #[cfg(target_arch = "wasm32")]
            audio_activation_prompt: false,
            source_music,
            store,
            custom_level_catalog,
            #[cfg(not(target_arch = "wasm32"))]
            native_custom_level_paths: std::collections::BTreeMap::new(),
            unreadable_custom_levels: std::collections::BTreeSet::new(),
            timing: HostTiming::default(),
            sfx_preload_was_ready,
            scene_buffers: scene::SceneBuffers::default(),
            profiler: Profiler::default(),
            game: Some(game),
            screen: Screen::Playing,
            pause_summary: Vec::new(),
            settings_return: Screen::Title,
            cheats_return: Screen::Pause,
            selection: 0,
            level_selector: LevelSelector::default(),
            settings_ui: SettingsUi::new(),
            cheat_ui: CheatUi::default(),
            editor,
            editor_play: false,
            editor_test_previous_level: String::new(),
            donation: None,
            donation_cancel_requested: false,
            recorded: false,
            cinematic_action: false,
            credits_keyboard_skip: false,
            pause_start_requested: false,
            pending_pause_host_keys: Vec::new(),
            pending_pause_port_actions: Vec::new(),
            source_controller_step: SourceControllerStep::default(),
            resume_gameplay_input: None,
            exit_requested: false,
            browser_ended: false,
            focused: true,
            occluded: false,
            #[cfg(target_arch = "wasm32")]
            browser_render_sequence: 0,
            #[cfg(target_arch = "wasm32")]
            test_source_step: test_source_step_callback(),
            #[cfg(not(target_arch = "wasm32"))]
            next_frame: 0.,
            #[cfg(not(target_arch = "wasm32"))]
            next_frame_cap: None,
            #[cfg(target_arch = "wasm32")]
            presentation_cadence: crate::timing::PresentationCadence::default(),
            system_cursor_visible: false,
            cursor: [0.; 2],
            cursor_physical: None,
            mouse_left: false,
            mouse_right: false,
            control: false,
            #[cfg(target_arch = "wasm32")]
            browser_shortcuts: None,
            #[cfg(target_arch = "wasm32")]
            browser_fullscreen_listener: None,
            #[cfg(target_arch = "wasm32")]
            browser_focus_listener: None,
            message: String::new(),
            message_until: 0.,
            message_simulated: false,
            source_message: None,
            drawn_source_message: None,
            #[cfg(not(target_arch = "wasm32"))]
            epoch: std::time::Instant::now(),
        }
    }
    fn now(&self) -> f64 {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.epoch.elapsed().as_secs_f64()
        }
        #[cfg(target_arch = "wasm32")]
        {
            web_sys::window()
                .and_then(|w| w.performance())
                .map(|p| p.now() / 1000.)
                .unwrap_or_else(|| js_sys::Date::now() / 1000.)
        }
    }
    fn reset_timing(&mut self) {
        self.reset_timing_with_gameplay_levels(false);
    }
    fn reset_timing_for_suspension(&mut self) {
        self.cinematic_action = false;
        self.credits_keyboard_skip = false;
        self.pause_start_requested = false;
        self.pending_pause_host_keys.clear();
        self.pending_pause_port_actions.clear();
        self.resume_gameplay_input = None;
        let now = self.now();
        // Preserve Game's normalized controller levels too; the source gamepad
        // Step did not run while the room was frozen.
        self.timing
            .reset_for_suspension(now, &mut self.input, &mut self.source_controller_step);
        self.cancel_pointer_gestures();
    }
    fn set_focused(&mut self, focused: bool) {
        let focus_changed = self.focused != focused;
        self.focused = focused;
        self.mouse_left = false;
        self.mouse_right = false;
        self.level_selector.cancel_pointer();
        clear_control_on_focus_loss(&mut self.control, focused);
        // Source freezeOnLoseFocus suspends simulation without changing the
        // explicit pause state. Focus return resumes the same screen.
        if focus_changed {
            self.reset_timing_for_suspension();
        }
        self.apply_audio_policy();
    }
    fn cancel_pointer_gestures(&mut self) {
        self.mouse_left = false;
        self.mouse_right = false;
        self.level_selector.cancel_pointer();
        self.settings_ui.cancel_pointer();
        self.apply_settings_audio_action();
        self.editor.cancel_pointer();
    }
    fn window_cursor_left(&mut self) {
        // Do not route editor Attack or other pointer-gated actions using the
        // last in-window position. A resize must not restore that stale sample.
        self.cursor = [-1.0, -1.0];
        self.cursor_physical = None;
        self.level_selector.cancel_pointer();
        self.settings_ui.pointer_leave();
        self.editor.pointer_leave();
    }
    fn reset_timing_with_gameplay_levels(&mut self, preserve_levels: bool) {
        self.cinematic_action = false;
        self.credits_keyboard_skip = false;
        self.pause_start_requested = false;
        self.timing.reset(self.now());
        reset_gameplay_input(&mut self.input, self.game.as_mut(), preserve_levels);
        self.cancel_pointer_gestures();
    }
    #[cfg(target_arch = "wasm32")]
    fn resume_browser_lifecycle(&mut self) {
        self.install_browser_fullscreen_listener();
        self.install_browser_focus_listener();
        if let Some(document) = web_sys::window().and_then(|window| window.document()) {
            self.occluded = document.hidden();
            if let Ok(document_focused) = document.has_focus() {
                use wasm_bindgen::JsCast;
                use winit::platform::web::WindowExtWebSys;

                let canvas_focused = self
                    .window
                    .as_ref()
                    .and_then(|window| window.canvas())
                    .zip(document.active_element())
                    .is_some_and(|(canvas, active_element)| {
                        let canvas: web_sys::Element = canvas.unchecked_into();
                        active_element == canvas
                    });
                self.focused = browser_resume_focus(document_focused, canvas_focused);
            }
        }
        self.reset_timing_for_suspension();
        self.apply_audio_policy();
        if !self.occluded
            && let Some(window) = &self.window
        {
            window.request_redraw();
        }
    }
    #[cfg(target_arch = "wasm32")]
    fn install_browser_focus_listener(&mut self) {
        use wasm_bindgen::JsCast;
        use winit::platform::web::WindowExtWebSys;

        if self.browser_focus_listener.is_some() {
            return;
        }
        let Some(browser_window) = web_sys::window() else {
            return;
        };
        let Some(document) = browser_window.document() else {
            return;
        };
        let Some(canvas) = self.window.as_ref().and_then(|window| window.canvas()) else {
            return;
        };
        let canvas: web_sys::Element = canvas.unchecked_into();
        let focus_canvas = canvas.clone();
        let Some(proxy) = self.proxy.clone() else {
            return;
        };
        let listener =
            wasm_bindgen::closure::Closure::wrap(Box::new(move |event: web_sys::Event| {
                // The canvas can remain the active DOM element while its
                // browser window loses OS focus. Also observe canvas focus
                // directly: after a browser restore Winit can suppress a
                // focus event because its cached canvas state is stale.
                let focused = event.type_() == "focus"
                    && document.has_focus().unwrap_or(false)
                    && document
                        .active_element()
                        .is_some_and(|active_element| active_element == focus_canvas);
                let _ = proxy.send_event(UserEvent::BrowserWindowFocusChanged(focused));
            }) as Box<dyn FnMut(web_sys::Event)>);
        let callback = listener.as_ref().unchecked_ref();
        if let Err(error) = browser_window.add_event_listener_with_callback("blur", callback) {
            self.toast(format!("Cannot observe browser focus state: {error:?}"));
            return;
        }
        if let Err(error) = browser_window.add_event_listener_with_callback("focus", callback) {
            let _ = browser_window.remove_event_listener_with_callback("blur", callback);
            self.toast(format!("Cannot observe browser focus state: {error:?}"));
            return;
        }
        if let Err(error) = canvas.add_event_listener_with_callback("blur", callback) {
            let _ = browser_window.remove_event_listener_with_callback("blur", callback);
            let _ = browser_window.remove_event_listener_with_callback("focus", callback);
            self.toast(format!("Cannot observe game canvas focus state: {error:?}"));
            return;
        }
        if let Err(error) = canvas.add_event_listener_with_callback("focus", callback) {
            let _ = browser_window.remove_event_listener_with_callback("blur", callback);
            let _ = browser_window.remove_event_listener_with_callback("focus", callback);
            let _ = canvas.remove_event_listener_with_callback("blur", callback);
            self.toast(format!("Cannot observe game canvas focus state: {error:?}"));
            return;
        }
        self.browser_focus_listener = Some(listener);
    }
    #[cfg(target_arch = "wasm32")]
    fn install_browser_fullscreen_listener(&mut self) {
        use wasm_bindgen::JsCast;
        if self.browser_fullscreen_listener.is_some() {
            return;
        }
        let Some(document) = web_sys::window().and_then(|window| window.document()) else {
            return;
        };
        let Some(proxy) = self.proxy.clone() else {
            return;
        };
        let listener =
            wasm_bindgen::closure::Closure::wrap(Box::new(move |_event: web_sys::Event| {
                let _ = proxy.send_event(UserEvent::BrowserFullscreenChanged(
                    browser_fullscreen_active(),
                ));
            }) as Box<dyn FnMut(web_sys::Event)>);
        let callback = listener.as_ref().unchecked_ref();
        if let Err(error) = document.add_event_listener_with_callback("fullscreenchange", callback)
        {
            self.toast(format!("Cannot observe fullscreen state: {error:?}"));
            return;
        }
        // Safari's prefixed event is still used by older WebKit fullscreen APIs.
        let _ = document.add_event_listener_with_callback("webkitfullscreenchange", callback);
        self.browser_fullscreen_listener = Some(listener);
    }
    fn reset_room_timing(&mut self) {
        if let Some(game) = &mut self.game {
            resume_room_music(game);
        }
        self.credits_keyboard_skip = false;
        self.source_controller_step.clear();
        self.timing.reset(self.now());
        self.input.clear_edges();
    }
    fn request_app_exit(&mut self) {
        match session_exit_action(cfg!(target_arch = "wasm32")) {
            SessionExitAction::CloseApplication => self.exit_requested = true,
            SessionExitAction::ShowBrowserEndCard => {
                self.exit_requested = false;
                self.browser_ended = true;
                self.persist_exit_state();
                self.screen(Screen::Title);
                #[cfg(target_arch = "wasm32")]
                set_browser_ended_status();
            }
        }
        self.input.clear();
        if self.browser_ended {
            self.audio.shutdown();
        } else {
            self.audio.stop_music();
            self.audio.pause(true);
        }
    }
    fn screen(&mut self, screen: Screen) {
        let previous_screen = self.screen;
        if previous_screen != screen {
            self.donation_cancel_requested = false;
        }
        if matches!(screen, Screen::Title | Screen::Custom) {
            // Classic's title creation resets global.prevCustomLevel. A custom
            // selector run is a separate load session as well.
            self.editor_test_previous_level.clear();
        }
        if previous_screen == Screen::Pause && screen != Screen::Pause {
            self.pending_pause_host_keys.clear();
            self.pending_pause_port_actions.clear();
        }
        if (previous_screen, screen) != (Screen::Pause, Screen::Playing) {
            self.resume_gameplay_input = None;
        }
        reactivate_instances_after_pause(previous_screen, screen, self.game.as_mut());
        let entering_settings = screen == Screen::Settings && self.screen != Screen::Settings;
        if screen == Screen::Custom && previous_screen != Screen::Custom {
            self.refresh_custom_level_catalog();
            self.level_selector.reset_navigation();
        }
        if screen == Screen::Pause {
            self.pause_summary = self
                .game
                .as_ref()
                .map(|game| {
                    source_pause_summary(
                        game,
                        self.input.controller_enabled(),
                        &self.custom_level_catalog,
                    )
                })
                .unwrap_or_default();
        } else {
            self.pause_summary.clear();
        }
        if screen == Screen::Editor && self.screen != Screen::Editor {
            if let Some(game) = &self.game {
                self.editor.set_source_rng(game.rng.clone());
                self.editor.set_source_context(editor_preview_context(game));
            }
            if self.editor_play {
                self.editor.return_from_playtest();
            }
            if let Some(game) = &mut self.game {
                game.rng = self.editor.source_rng().clone();
            }
            self.editor
                .set_palette_progress(editor_palette_progress_for_game(
                    &self.store.data.unlocks,
                    self.game.as_ref(),
                ));
        }
        self.screen = screen;
        self.apply_source_cursor_visibility();
        if !screen_transition_preserves_gameplay_levels(previous_screen, screen) {
            self.source_controller_step.clear();
        }
        #[cfg(target_arch = "wasm32")]
        publish_browser_pause_menu_state(self.screen, self.settings_return);
        self.selection = usize::from(screen == Screen::Finished && self.is_hub());
        self.reset_timing_with_gameplay_levels(screen_transition_preserves_gameplay_levels(
            previous_screen,
            screen,
        ));
        if entering_settings && settings_entry_stops_music(self.settings_return) {
            // Classic oSlider1's idle Step branch calls stopAllMusic while
            // rInit is open; the host stops the prior screen's track on entry.
            // Settings opened over Pause are an in-game overlay, so retain the
            // muted room track for the later Pause -> Playing transition.
            self.audio.stop_all_music();
        }
        self.apply_audio_policy();
    }

    fn open_cheats(&mut self) {
        self.cheats_return = cheats_return_screen(self.screen);
        self.screen(Screen::Cheats);
    }

    /// Classic clears `global.testLevel` before opening the level editor from
    /// the title screen, so a fresh title/editor entry must not revive the last
    /// document. Its preview still shares the game's source RNG stream.
    fn enter_fresh_editor(&mut self) {
        self.refresh_custom_level_catalog();
        self.editor = fresh_editor_for_game(self.game.as_ref());
        self.editor.begin_open_level_name(String::new());
        self.editor_play = false;
        self.editor_test_previous_level.clear();
        self.source_message = None;
        self.drawn_source_message = None;
        if let Some(game) = &mut self.game {
            game.flags.remove("editor_test");
            game.flags.remove("source_load_level_menu");
            game.flags.insert("source_music_stopped".into());
        }
        self.screen(Screen::Editor);
    }
    fn refresh_custom_level_catalog(&mut self) {
        self.custom_level_catalog = self.store.data.custom_levels.clone();
        self.unreadable_custom_levels.clear();
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.native_custom_level_paths.clear();
        }
        #[cfg(not(target_arch = "wasm32"))]
        match crate::editor_io::index_native_level_directory(std::path::Path::new("levels")) {
            Ok(catalog) => {
                for (name, path) in catalog.paths {
                    // The native file shadows saved imports as Classic's
                    // levels/ directory is the selector's source of truth.
                    self.custom_level_catalog.remove(&name);
                    self.custom_level_catalog
                        .insert(name.clone(), String::new());
                    self.native_custom_level_paths.insert(name, path);
                }
            }
            Err(error) => self.toast(error),
        }
    }
    fn custom_level_contents(&mut self, name: &str) -> Result<String, String> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(path) = self.native_custom_level_paths.get(name).cloned() {
            return match crate::editor_io::read_native_level_contents(&path) {
                Ok(contents) => {
                    self.custom_level_catalog
                        .insert(name.to_owned(), contents.clone());
                    self.unreadable_custom_levels.remove(name);
                    Ok(contents)
                }
                Err(_) => {
                    self.unreadable_custom_levels.insert(name.to_owned());
                    Err("NO SUCH LEVEL EXISTS!".into())
                }
            };
        }
        self.custom_level_catalog
            .get(name)
            .cloned()
            .ok_or_else(|| "NO SUCH LEVEL EXISTS!".into())
    }
    fn dispatch_source_host_control(&mut self, control: SourceHostControl) {
        if control.stops_all_music() {
            self.audio.stop_all_music();
        }
        match control {
            SourceHostControl::Suicide => {
                if let Some(game) = &mut self.game {
                    apply_source_suicide(game);
                }
                self.screen(Screen::Playing);
                self.audio.stop_all_music();
            }
            SourceHostControl::Quit => {
                self.request_app_exit();
            }
            SourceHostControl::Editor => self.enter_fresh_editor(),
            SourceHostControl::CustomLevels => self.enter_custom_levels(),
        }
    }
    fn apply_audio_policy(&mut self) {
        let policy = audio_policy(
            self.screen,
            self.settings_return,
            self.focused,
            self.occluded,
        );
        self.audio.pause(policy.pause_all);
        self.audio.set_music_muted(policy.mute_music);
    }
    fn toast(&mut self, message: impl Into<String>) {
        let expiry = self.now() + 6.;
        let message = message.into();
        replace_host_toast(
            &mut self.message,
            &mut self.message_until,
            &mut self.message_simulated,
            &message,
            expiry,
        );
    }
    fn snapshot_lifetime_stats(&mut self) {
        if let Some(game) = &self.game {
            capture_lifetime_stats(game, &mut self.store.data);
        }
    }
    fn shutdown(&mut self, event_loop: &ActiveEventLoop) {
        self.exit_requested = true;
        self.persist_exit_state();
        self.input.clear();
        self.audio.stop_music();
        self.audio.pause(true);
        event_loop.exit();
    }
    fn persist_exit_state(&mut self) {
        snapshot_exit_stats(self.game.as_ref(), &mut self.store.data);
        let _ = self.store.save();
        #[cfg(not(target_arch = "wasm32"))]
        if self.store.may_write_classic_stats_report() {
            if let Err(error) = crate::editor_io::write_classic_stats_file(
                &self.store.data.lifetime_stats.to_classic_report(),
            ) {
                eprintln!("Cannot write Classic stats report: {error}");
            }
        }
    }
    fn settings_changed(&mut self) {
        let graphics_high = self.store.data.settings.graphics_high;
        let settings = &self.store.data.settings;
        self.input.set_bindings(&settings.bindings);
        self.input
            .set_controller_bindings(&settings.controller_bindings);
        self.input
            .set_browser_direction_bindings(settings.browser_direction_bindings);
        self.audio.set_music_volume(settings.music_volume);
        self.audio
            .set_effect_volume("sndJump", settings.effects_volume);
        if let Some(renderer) = &mut self.renderer {
            renderer.set_vsync(settings.vsync);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(window) = &self.window {
            let currently_fullscreen = window.fullscreen().is_some();
            if settings.fullscreen != currently_fullscreen {
                window.set_fullscreen(fullscreen_attribute(settings.fullscreen));
            }
        }
        if let Some(game) = &mut self.game {
            game.set_graphics_high(graphics_high);
        }
        if let Err(error) = self.store.save() {
            self.toast(error);
        }
    }
    fn fullscreen(&mut self) {
        #[cfg(target_arch = "wasm32")]
        {
            toggle_browser_fullscreen();
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let fullscreen = self
                .window
                .as_ref()
                .is_none_or(|window| window.fullscreen().is_none());
            if let Some(window) = &self.window {
                window.set_fullscreen(if fullscreen {
                    Some(Fullscreen::Borderless(None))
                } else {
                    None
                });
            }
            self.store.data.settings.fullscreen = fullscreen;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Err(error) = self.store.save() {
            self.toast(error);
        }
    }
    fn flush_source_music(&mut self) {
        if let Some(game) = &mut self.game {
            consume_source_music(&mut self.audio, &mut self.source_music, game);
        }
    }
    fn start_game(&mut self, tutorial: bool) {
        let tunnel_session = self.game.as_ref().map(tunnel_session_state);
        self.flush_source_music();
        // Classic's xSTART shortcut exits stop every music resource before
        // the destination room starts its own track. The host's title menu
        // skips that physical exit, so perform the same boundary here.
        self.audio.stop_all_music();
        self.snapshot_lifetime_stats();
        self.source_message = None;
        self.drawn_source_message = None;
        let seed = wall_seed() ^ fold_seed_entropy(u128::from(self.now().to_bits()));
        let graphics_high = self.store.data.settings.graphics_high;
        let mut game = if tutorial {
            Game::tutorial_with_music_and_graphics(
                seed,
                self.store.data.settings.rules,
                self.source_music.session_state(),
                graphics_high,
            )
        } else {
            Game::new_with_music_and_graphics(
                seed,
                self.store.data.settings.rules,
                self.source_music.session_state(),
                graphics_high,
            )
        };
        hydrate_run_with_session(&mut game, &self.store.data, tunnel_session);
        if tutorial {
            game.player.bombs = 0.0;
            game.player.ropes = 2.0;
            self.input.apply_tutorial_sign_labels(&mut game);
        }
        self.game = Some(game);
        self.editor_play = false;
        self.recorded = false;
        self.screen(Screen::Playing);
    }
    fn start_shortcut_game(&mut self, level: u32) {
        let tunnel_session = self.game.as_ref().map(tunnel_session_state);
        self.flush_source_music();
        self.audio.stop_all_music();
        self.snapshot_lifetime_stats();
        self.source_message = None;
        self.drawn_source_message = None;
        let seed = wall_seed() ^ fold_seed_entropy(u128::from(self.now().to_bits()));
        let game = new_shortcut_game(
            seed,
            self.store.data.settings.rules,
            self.source_music.session_state(),
            self.store.data.settings.graphics_high,
            &self.store.data,
            tunnel_session,
            level,
        );
        self.game = Some(game);
        self.editor_play = false;
        self.recorded = false;
        self.screen(Screen::Playing);
    }
    fn start_from_hub(&mut self, tutorial: bool, level: u32) {
        self.snapshot_lifetime_stats();
        self.source_message = None;
        self.drawn_source_message = None;
        if let Some(game) = &mut self.game {
            game.start_from_hub(tutorial, level);
            if tutorial {
                self.input.apply_tutorial_sign_labels(game);
            }
            donation_ui::hydrate(game, &self.store.data.tunnel_remaining);
        } else {
            self.start_game(tutorial);
        }
        self.editor_play = false;
        self.recorded = false;
        self.screen(Screen::Playing);
    }
    fn open_hub(&mut self, kind: spelunky_core::hub::HubKind) {
        self.snapshot_lifetime_stats();
        self.source_message = None;
        self.drawn_source_message = None;
        if refresh_profile_score_unlocks(&mut self.store.data) {
            if let Err(error) = self.store.save() {
                self.toast(error);
            }
        }
        if self.game.is_none() {
            self.start_game(false);
        }
        if let Some(game) = &mut self.game {
            resume_room_music(game);
            game.flags.extend(
                self.store
                    .data
                    .unlocks
                    .iter()
                    .filter(|flag| persistent_flag(flag))
                    .cloned(),
            );
            game.load_hub(kind);
            for (key, value) in &self.store.data.challenge_records {
                game.data.insert(format!("best_{key}"), f64::from(*value));
            }
            let records: Vec<_> = self.store.data.records.iter().collect();
            let source_highscores = profile_source_highscores(&self.store.data);
            for (key, value) in [
                (
                    "best_money",
                    f64::from(
                        source_highscores
                            .money
                            .max(records.iter().map(|record| record.score).max().unwrap_or(0)),
                    ),
                ),
                (
                    "best_time",
                    records
                        .iter()
                        .filter(|record| record.won && record.fastest_eligible)
                        .map(|record| record.elapsed_seconds())
                        .min()
                        .unwrap_or(0) as f64,
                ),
                (
                    "best_kills",
                    f64::from(
                        source_highscores
                            .kills
                            .max(records.iter().map(|record| record.kills).max().unwrap_or(0)),
                    ),
                ),
                (
                    "best_saves",
                    f64::from(
                        source_highscores.saves.max(
                            records
                                .iter()
                                .map(|record| record.rescues)
                                .max()
                                .unwrap_or(0),
                        ),
                    ),
                ),
                ("total_plays", records.len() as f64),
                (
                    "total_deaths",
                    records.iter().filter(|record| !record.won).count() as f64,
                ),
                (
                    "total_wins",
                    records.iter().filter(|record| record.won).count() as f64,
                ),
            ] {
                game.data.insert(key.into(), value);
            }
        }
        self.editor_play = false;
        self.recorded = false;
        self.screen(Screen::Playing);
    }
    fn is_hub(&self) -> bool {
        self.game
            .as_ref()
            .is_some_and(|game| game.flags.contains("hub"))
    }
    fn is_custom(&self) -> bool {
        self.game
            .as_ref()
            .is_some_and(|game| game.flags.contains("custom"))
    }
    fn return_from_challenge(&mut self) {
        let changed = if let Some(game) = &mut self.game {
            let mut changed = commit_source_highscore_update(game, &mut self.store.data);
            changed |= capture_challenge_records(game, &mut self.store.data.challenge_records);
            prepare_challenge_scores(game);
            changed
        } else {
            false
        };
        if changed {
            if let Err(error) = self.store.save() {
                self.toast(error);
            }
        }
        self.open_hub(spelunky_core::hub::HubKind::Scores);
    }
    fn key(&mut self, key: KeyCode, text_value: Option<&str>, shortcut_control: Option<bool>) {
        if self.browser_ended {
            return;
        }
        let gameplay_binding = matches!(self.screen, Screen::Playing | Screen::Pause)
            && configured_gameplay_binding(&self.input, &self.store.data.settings.bindings, key);
        let menu_attack_binding = source_menu_attack_binding(self.screen, &self.input, key);
        if key == KeyCode::F7
            && !gameplay_binding
            && !menu_attack_binding
            && !(self.screen == Screen::Settings && self.settings_ui.awaiting_binding())
        {
            self.profiler.toggle();
            return;
        }
        if key == KeyCode::F4 && self.screen == Screen::Cheats {
            self.fullscreen();
            return;
        }
        if self.screen == Screen::Cheats {
            if let Some(game) = &mut self.game {
                if self.cheat_ui.key(key, game) {
                    self.screen(self.cheats_return);
                }
            }
            return;
        }
        if key == KeyCode::F6
            && !gameplay_binding
            && matches!(self.screen, Screen::Playing | Screen::Pause)
            && self.game.as_ref().is_some_and(|g| {
                g.state == RunState::Playing && g.opening.is_none() && g.ending.is_none()
            })
        {
            if !queue_paused_cheats_key(self.screen, &mut self.pending_pause_port_actions) {
                self.open_cheats();
            }
            return;
        }
        if queue_paused_host_key(self.screen, key, &mut self.pending_pause_host_keys) {
            // Preserve the source screen Begin Step even when its Start key
            // is itself one of the hardcoded host shortcut keys.
            let start_requested = self.pause_key(key);
            self.pause_start_requested |= start_requested;
            return;
        }
        // Deliver earlier room producers before a new F1/selector stop.
        self.flush_source_music();
        if key == KeyCode::F4
            && !gameplay_binding
            && !menu_attack_binding
            && !(self.screen == Screen::Settings && self.settings_ui.awaiting_binding())
        {
            self.fullscreen();
            return;
        }
        let control = source_host_control(self.screen, self.game.as_ref(), key);
        if let Some(control) = control {
            self.dispatch_source_host_control(control);
            return;
        }
        match self.screen {
            Screen::Donation => {
                if matches!(key, KeyCode::Enter | KeyCode::Escape) {
                    self.continue_transition();
                }
            }
            Screen::Pause => {
                self.pause_start_requested |= self.pause_key(key);
                // Source BeginStep resolves all queued independent edges together.
                // A rebound menu key must not also select a modern pause item.
                if self.pause_start_requested
                    || self.input.action_key("bomb", key)
                    || self.input.action_key("rope", key)
                {
                    return;
                }
                if queue_paused_menu_key(self.screen, key, &mut self.pending_pause_port_actions) {
                    return;
                }
                self.menu_key(key, None, self.control);
            }
            Screen::Playing => {
                if self
                    .game
                    .as_ref()
                    .and_then(|game| game.opening.as_ref())
                    .is_some_and(|opening| !opening.can_pause)
                {
                    self.cinematic_action |= source_start_key(key, true);
                    return;
                }
                if self
                    .game
                    .as_ref()
                    .is_some_and(ending_uses_cinematic_controls)
                {
                    if self.game.as_ref().is_some_and(|game| {
                        game.ending.as_ref().is_some_and(|ending| {
                            ending.stage == spelunky_core::ending::EndingStage::Credits
                        })
                    }) {
                        self.credits_keyboard_skip |= source_credits_skip_key(key);
                    }
                    self.cinematic_action |= source_ending_start_key(
                        key,
                        self.game.as_ref().expect("ending control requires a game"),
                    );
                    return;
                }
                if self
                    .game
                    .as_ref()
                    .is_some_and(|game| game.state == RunState::Dead)
                {
                    self.cinematic_action |= source_start_key(key, false);
                    return;
                }
                if source_keyboard_pause_requested(
                    self.game.as_ref(),
                    key,
                    &self.store.data.settings.bindings,
                ) {
                    // Classic resolves Bomb, Rope, and Start together in
                    // oScreen Begin Step. Defer keyboard Start until the
                    // gameplay tick so its higher-priority action edges are
                    // still available before a pause clears input.
                    self.pause_start_requested = true;
                }
            }
            Screen::Settings => {
                let was_awaiting_controller_binding =
                    self.settings_ui.awaiting_controller_binding();
                let command = self.settings_ui.key_with_runtime_controller(
                    key,
                    &mut self.store.data.settings,
                    self.input.controller_enabled(),
                );
                if !was_awaiting_controller_binding
                    && self.settings_ui.awaiting_controller_binding()
                {
                    self.input.arm_source_controller_capture();
                }
                self.apply_settings_command(command);
            }
            Screen::Editor => {
                let control = shortcut_control.unwrap_or(self.control);
                let configured_attack_conflict = control
                    && source_editor_attack_key(&self.input, &self.editor, key, self.cursor);
                // Classic's N key event is a no-op while editing; the Step
                // still checks Attack afterward. M/L are port shortcuts with
                // no matching Classic editor event, so a rebound Attack must
                // reach that same check before those conveniences run.
                let editor_key = if configured_attack_conflict {
                    key
                } else {
                    source_editor_key_before_port_shortcut(
                        &self.input,
                        &self.editor,
                        key,
                        control,
                        self.cursor,
                    )
                };
                let command = if configured_attack_conflict {
                    source_editor_key_event(&mut self.editor, key, text_value)
                } else if editor_key == key {
                    self.editor.key(key, text_value, control)
                } else {
                    self.editor.key(editor_key, None, false)
                };
                self.editor_command(command);
                // Classic dispatches keyboard events before the editor Step.
                // E can enter sign/door editing and Escape can change status;
                // in either case the Step no longer sees an editable room.
                if self.screen == Screen::Editor {
                    let step_key =
                        source_editor_key(&self.input, &self.editor, key, control, self.cursor);
                    if step_key != key {
                        let command = self.editor.key(step_key, None, false);
                        self.editor_command(command);
                    }
                }
                self.apply_source_cursor_visibility();
            }
            _ => self.menu_key(key, text_value, shortcut_control.unwrap_or(self.control)),
        }
    }
    fn pause_key(&self, key: KeyCode) -> bool {
        configured_pause_key(&self.store.data.settings.bindings, key)
    }
    fn menu_key(&mut self, key: KeyCode, text_value: Option<&str>, control: bool) {
        if self.screen == Screen::Custom {
            self.custom_level_key(key, text_value, control);
            return;
        }
        let physical_key = key;
        let mapped_key = source_confirm_key(self.screen, &self.input, key);
        let title_action = if self.screen == Screen::Title {
            title_menu_action(physical_key, mapped_key, self.selection)
        } else {
            None
        };
        if title_action == Some(TitleMenuAction::OpenTitleHub) {
            self.open_hub(spelunky_core::hub::HubKind::Title);
            return;
        }
        if mapped_key == KeyCode::Escape && menu_escape_routes_back(self.screen) {
            match self.screen {
                Screen::Pause => self.screen(Screen::Playing),
                Screen::Records => self.screen(Screen::Stats),
                Screen::Finished if self.editor_play => self.screen(Screen::Editor),
                Screen::Finished if self.is_hub() => self.return_from_challenge(),
                _ => self.screen(Screen::Title),
            };
            return;
        }
        let key = mapped_key;
        let count = match self.screen {
            Screen::Title => TITLE_MENU_ITEMS.len(),
            Screen::Stats => 4,
            Screen::Shortcuts => self.shortcuts().len() + 1,
            Screen::Pause => {
                if self.editor_play {
                    5
                } else {
                    4
                }
            }
            Screen::Finished => 2,
            _ => 1,
        };
        if key == KeyCode::ArrowUp {
            self.selection = (self.selection + count - 1) % count;
            return;
        }
        if key == KeyCode::ArrowDown {
            self.selection = (self.selection + 1) % count;
            return;
        }
        let confirms = if self.screen == Screen::Title {
            matches!(title_action, Some(TitleMenuAction::ConfirmSelection(_)))
        } else {
            menu_confirm_requested(self.screen, key)
        };
        if !confirms {
            return;
        }
        match self.screen {
            Screen::Title => match title_action {
                Some(TitleMenuAction::ConfirmSelection(selection)) => {
                    match title_menu_confirm(selection) {
                        Some(TitleMenuConfirm::StartAdventure) => {
                            let first_time = self.store.data.first_time;
                            self.start_game(title_adventure_starts_tutorial(first_time));
                            if first_time {
                                if let Some(game) = &mut self.game {
                                    consume_title_start_onboarding(game, &mut self.store.data);
                                }
                            }
                        }
                        Some(TitleMenuConfirm::Tutorial) => self.start_game(true),
                        Some(TitleMenuConfirm::OpenHub(kind)) => self.open_hub(kind),
                        Some(TitleMenuConfirm::SourceControl(control)) => {
                            self.dispatch_source_host_control(control)
                        }
                        Some(TitleMenuConfirm::Shortcuts) => self.screen(Screen::Shortcuts),
                        Some(TitleMenuConfirm::Settings) => {
                            self.settings_return = Screen::Title;
                            self.screen(Screen::Settings)
                        }
                        Some(TitleMenuConfirm::ExtendedStats) => self.screen(Screen::Stats),
                        Some(TitleMenuConfirm::About) => self.screen(Screen::About),
                        Some(TitleMenuConfirm::Fullscreen) => self.fullscreen(),
                        None => {}
                    }
                }
                Some(TitleMenuAction::OpenTitleHub) | None => return,
            },
            Screen::Stats => match stats_menu_action(self.selection) {
                Some(StatsMenuAction::Import) => self.import_classic_stats_dialog(),
                Some(StatsMenuAction::Export) => self.export_classic_stats_report(),
                Some(StatsMenuAction::RunHistory) => self.screen(Screen::Records),
                Some(StatsMenuAction::Back) | None => self.screen(Screen::Title),
            },
            Screen::Records => self.screen(Screen::Stats),
            Screen::Pause => {
                match pause_menu_action(self.selection, self.editor_play, self.game.as_mut()) {
                    PauseMenuAction::Resume => self.screen(Screen::Playing),
                    PauseMenuAction::Settings => {
                        self.settings_return = Screen::Pause;
                        self.screen(Screen::Settings)
                    }
                    PauseMenuAction::Editor => self.screen(Screen::Editor),
                    PauseMenuAction::Title => self.screen(Screen::Title),
                    PauseMenuAction::Cheats => self.open_cheats(),
                }
            }
            Screen::Finished => match self.selection {
                0 => {
                    if self.editor_play {
                        self.screen(Screen::Editor)
                    } else if self.is_hub() {
                        let kind = self.game.as_ref().map(retry_hub).unwrap();
                        self.open_hub(kind);
                    } else if self.is_custom() {
                        self.screen(Screen::Custom)
                    } else {
                        self.start_game(false)
                    }
                }
                1 if self.is_hub() => self.return_from_challenge(),
                1 => self.screen(Screen::Title),
                _ => self.screen(Screen::Editor),
            },
            Screen::Shortcuts => {
                let levels = self.shortcuts();
                if let Some(&level) = levels.get(self.selection) {
                    self.start_shortcut_game(level);
                    self.reset_timing();
                } else {
                    self.screen(Screen::Title)
                }
            }
            _ => self.screen(Screen::Title),
        }
    }
    fn apply_settings_command(&mut self, command: SettingsCommand) {
        match command {
            SettingsCommand::Changed => {
                if self.settings_ui.controller_state_row_selected() {
                    self.input
                        .set_controller_enabled(self.store.data.settings.controller_enabled);
                }
                self.settings_changed();
            }
            SettingsCommand::Back => self.screen(self.settings_return),
            SettingsCommand::Fullscreen => self.fullscreen(),
            SettingsCommand::None => {}
        }
    }
    fn apply_settings_audio_action(&mut self) {
        // A preview would replace the paused room track; its matching
        // StopAllMusic would leave resume silent. Keep the room track muted.
        let action = settings_audio_action_for_screen(
            self.settings_return,
            self.settings_ui.take_audio_action(),
        );
        match action {
            Some(SettingsAudioAction::PreviewCave) => {
                if let Some(game) = &mut self.game {
                    // Source playMusic(musCave, true) checks global.music and
                    // resource idleness before starting the looping track.
                    spelunky_core::music::play(game, "musCave", true);
                }
                self.flush_source_music();
            }
            Some(SettingsAudioAction::StopAllMusic) => self.audio.stop_all_music(),
            None => {}
        }
    }
    fn import_classic_stats_dialog(&mut self) {
        if self.store.data.classic_stats_imported {
            self.toast("CLASSIC STATS HAVE ALREADY BEEN IMPORTED");
            return;
        }
        #[cfg(target_arch = "wasm32")]
        {
            let Some(proxy) = self.proxy.clone() else {
                return;
            };
            if let Err(error) = crate::editor_io::choose_stats(move |result| {
                let event = match result {
                    Ok((_name, text)) => UserEvent::StatsImported(text),
                    Err(error) => UserEvent::StatsImportError(error),
                };
                let _ = proxy.send_event(event);
            }) {
                self.toast(error);
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.toast("DROP stats.txt ON THIS WINDOW TO IMPORT");
    }
    fn import_classic_stats(&mut self, report: &str) {
        match apply_classic_stats_import(&mut self.store.data, self.game.as_mut(), report) {
            Ok(()) => match self.store.save() {
                Ok(()) => self.toast("IMPORTED CLASSIC LIFETIME STATS"),
                Err(error) => self.toast(error),
            },
            Err(error) => self.toast(error),
        }
    }
    fn export_classic_stats_report(&mut self) {
        self.snapshot_lifetime_stats();
        if let Err(error) = self.store.save() {
            self.toast(error);
            return;
        }
        let report = self.store.data.lifetime_stats.to_classic_report();
        match crate::editor_io::export_classic_stats_report(&report) {
            Ok(()) => self.toast("EXPORTED stats.txt"),
            Err(error) => self.toast(error),
        }
    }
    fn import_level(&mut self, name: String, contents: String) {
        let name = level_name(&name);
        let mut imported_editor = self.editor.clone();
        if let Some(game) = &self.game {
            imported_editor.set_source_rng(game.rng.clone());
            imported_editor.set_source_context(editor_preview_context(game));
        }
        if let Err(error) = imported_editor.load_catalog_key(&name, &contents) {
            self.toast(format!("INVALID LEVEL: {error}"));
            return;
        }
        if let Err(error) = self
            .store
            .persist_custom_level(name.clone(), contents.clone())
        {
            self.toast(error);
            return;
        }
        self.editor = imported_editor;
        if let Some(game) = &mut self.game {
            game.rng = self.editor.source_rng().clone();
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.native_custom_level_paths.remove(&name);
        self.unreadable_custom_levels.remove(&name);
        self.custom_level_catalog.insert(name.clone(), contents);
        self.apply_source_cursor_visibility();
        self.toast(format!("IMPORTED {name}"));
    }
    #[cfg(target_arch = "wasm32")]
    fn import_level_directory(&mut self, files: Vec<(String, String)>) {
        let levels = match canonical_imported_level_sources(files) {
            Ok(levels) => levels,
            Err(error) => {
                self.editor.message(error.clone());
                self.toast(error);
                return;
            }
        };
        let count = levels.len();
        let old_levels = self.store.data.custom_levels.clone();
        let old_catalog = self.custom_level_catalog.clone();
        self.store.data.custom_levels.extend(levels.clone());
        self.custom_level_catalog.extend(levels);
        if let Err(error) = self.store.save() {
            self.store.data.custom_levels = old_levels;
            self.custom_level_catalog = old_catalog;
            self.editor.message(error.clone());
            self.toast(error);
        } else {
            self.toast(format!("IMPORTED {count} LEVELS"));
        }
    }
    fn import_dialog(&mut self) {
        #[cfg(target_arch = "wasm32")]
        {
            let Some(proxy) = self.proxy.clone() else {
                return;
            };
            if let Err(error) = crate::editor_io::choose_level(move |result| {
                let event = match result {
                    Ok((name, text)) => UserEvent::Imported(name, text),
                    Err(error) => UserEvent::ImportError(error),
                };
                let _ = proxy.send_event(event);
            }) {
                self.toast(error);
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.toast("DROP A .LVL FILE ON THIS WINDOW TO IMPORT");
            self.editor.message("DROP A .LVL FILE ON THE WINDOW".into());
        }
    }
    #[cfg(target_arch = "wasm32")]
    fn import_level_directory_dialog(&mut self) {
        let Some(proxy) = self.proxy.clone() else {
            return;
        };
        if let Err(error) = crate::editor_io::choose_level_directory(move |result| {
            let event = match result {
                Ok(files) => UserEvent::ImportedDirectory(files),
                Err(error) => UserEvent::ImportError(error),
            };
            let _ = proxy.send_event(event);
        }) {
            self.toast(error);
        }
    }
    fn editor_command(&mut self, command: EditorCommand) {
        if self.screen == Screen::Editor {
            if let Some(game) = &mut self.game {
                game.rng = self.editor.source_rng().clone();
                apply_editor_water_check(game, self.editor.source_check_water());
            }
            for sound in self.editor.take_source_sounds() {
                self.audio.play(sound, 0.0);
            }
        }
        match command {
            EditorCommand::None => {}
            EditorCommand::OpenLevel { name } => {
                #[cfg(not(target_arch = "wasm32"))]
                let native_key =
                    crate::editor_io::canonical_level_target_key(&name.to_ascii_lowercase());
                #[cfg(not(target_arch = "wasm32"))]
                if self.native_custom_level_paths.contains_key(&native_key) {
                    match self.custom_level_contents(&native_key) {
                        Ok(contents) => {
                            open_editor_level_contents(&mut self.editor, &name, &contents)
                        }
                        Err(error) => {
                            self.editor.message(error.clone());
                            self.toast(error);
                        }
                    }
                } else {
                    open_editor_level_name(&mut self.editor, &self.custom_level_catalog, &name);
                }
                #[cfg(target_arch = "wasm32")]
                open_editor_level_name(&mut self.editor, &self.custom_level_catalog, &name);
            }
            EditorCommand::Back => {
                self.flush_source_music();
                if self.game.is_none() {
                    let mut game = Game::shell_with_music(
                        wall_seed(),
                        self.store.data.settings.rules,
                        self.source_music.session_state(),
                    );
                    hydrate_run(&mut game, &self.store.data);
                    self.game = Some(game);
                }
                if let Some(game) = &mut self.game {
                    prepare_editor_return(game);
                }
                self.editor_play = false;
                self.editor_test_previous_level.clear();
                self.recorded = false;
                self.open_hub(spelunky_core::hub::HubKind::Title);
            }
            EditorCommand::Import => self.import_dialog(),
            EditorCommand::ImportDirectory => {
                #[cfg(target_arch = "wasm32")]
                self.import_level_directory_dialog();
                #[cfg(not(target_arch = "wasm32"))]
                self.editor
                    .message("NATIVE LEVELS ARE READ FROM THE levels/ FOLDER".into());
            }
            EditorCommand::Save { name, text } => {
                let key = match editor_level_key(&name) {
                    Ok(key) => key,
                    Err(error) => {
                        complete_editor_save(&mut self.editor, &name, Err(error));
                        return;
                    }
                };
                #[cfg(not(target_arch = "wasm32"))]
                let native_save = self.native_custom_level_paths.get(&key).map_or_else(
                    || crate::editor_io::save_native_level(&name, &text),
                    |path| crate::editor_io::save_native_level_at_path(path, &text),
                );
                #[cfg(not(target_arch = "wasm32"))]
                if let Err(error) = native_save {
                    complete_editor_save(&mut self.editor, &name, Err(error));
                    return;
                }
                self.store
                    .data
                    .custom_levels
                    .insert(key.clone(), text.clone());
                self.unreadable_custom_levels.remove(&key);
                self.custom_level_catalog.insert(key.clone(), text);
                let result = self.store.save();
                #[cfg(not(target_arch = "wasm32"))]
                let command = complete_native_editor_save(&mut self.editor, &key, result);
                #[cfg(target_arch = "wasm32")]
                let command = complete_editor_save(&mut self.editor, &key, result);
                self.editor_command(command);
            }
            EditorCommand::Export { name, text } => match crate::editor_io::export(&name, &text) {
                Ok(()) => self.editor.message(format!("EXPORTED {name}")),
                Err(error) => self.editor.message(error),
            },
            EditorCommand::Play(test) => {
                let editor_level_name = runtime_level_name(self.editor.level_name());
                let previous_editor_level = self.editor_test_previous_level.clone();
                let tunnel_session = self.game.as_ref().map(tunnel_session_state);
                self.flush_source_music();
                self.snapshot_lifetime_stats();
                self.source_message = None;
                self.drawn_source_message = None;
                let mut game = new_custom_game(
                    wall_seed(),
                    self.store.data.settings.rules,
                    &self.source_music,
                    self.store.data.settings.graphics_high,
                );
                hydrate_run_with_session(&mut game, &self.store.data, tunnel_session);
                game.rng = self.editor.source_rng().clone();
                game.load_custom_editor_test(
                    &test.level,
                    &editor_level_name,
                    &previous_editor_level,
                    test.starting_inventory,
                );
                // scrLoadLevel writes global.prevCustomLevel = levelName after
                // choosing the player spawn. Editor filename input is uppercased
                // by Classic's scrGetChar before it becomes levelName.
                self.editor_test_previous_level = editor_level_name.to_ascii_uppercase();
                apply_editor_water_check(&mut game, self.editor.source_check_water());
                game.flags.insert("editor_test".into());
                self.game = Some(game);
                self.editor_play = true;
                self.recorded = false;
                self.screen(Screen::Playing)
            }
        }
    }
    fn finish_record(&mut self) {
        self.snapshot_lifetime_stats();
        let Some(game) = self.game.as_ref() else {
            return;
        };
        if self.recorded || game.flags.contains("cheats_used") {
            return;
        }
        let Some(record) = campaign_record(game) else {
            return;
        };
        self.recorded = true;
        if self.editor_play {
            return;
        }
        let highscore_baseline = profile_source_highscores(&self.store.data);
        let improvements =
            record_improvements(&record, &self.store.data.records, highscore_baseline);
        commit_campaign_source_highscores(&mut self.store.data, &record);
        self.game.as_mut().unwrap().flags.extend(improvements);
        let game = self.game.as_ref().unwrap();
        self.store
            .data
            .tunnel_remaining
            .extend(tunnel_progress(game));
        self.store
            .data
            .unlocks
            .extend(game.flags.iter().filter(|s| persistent_flag(s)).cloned());
        self.store
            .data
            .unlocks
            .extend(spelunky_core::hub::record_unlocks(
                record.score,
                (record.won && record.fastest_eligible).then_some(record.elapsed_seconds() as f64),
                record.kills,
                record.rescues,
            ));
        if ["unlock_sun", "unlock_moon", "unlock_stars", "unlock_damsel"]
            .iter()
            .all(|key| self.store.data.unlocks.contains(*key))
        {
            self.store.data.unlocks.insert("unlock_tunnel_man".into());
        }
        if let Err(error) = self.store.add_record(record) {
            self.toast(error)
        }
    }
    fn finish_cinematic(&mut self) -> bool {
        use spelunky_core::ending::{EndingKind, EndingStage};
        let Some(ending) = self.game.as_ref().and_then(|game| game.ending.as_ref()) else {
            return false;
        };
        if ending.stage != EndingStage::Complete {
            return false;
        }
        match ending.kind {
            EndingKind::Campaign => {
                self.finish_record();
                if let Some(game) = &mut self.game {
                    game.flags.insert("reset_run_on_hub".into());
                }
                self.open_hub(spelunky_core::hub::HubKind::Scores);
            }
            EndingKind::Custom => {
                if let Some(game) = &mut self.game {
                    game.flags.insert("reset_run_on_hub".into());
                }
                self.open_hub(spelunky_core::hub::HubKind::Scores);
            }
            EndingKind::TitleCredits => {
                finish_title_credits(
                    &mut self.game,
                    &mut self.store.data,
                    &mut self.exit_requested,
                );
                self.flush_source_music();
                self.request_app_exit();
            }
            EndingKind::Transition => self.transition(),
            EndingKind::HubPortal => {
                if self
                    .game
                    .as_ref()
                    .is_some_and(|game| game.state == RunState::Transition)
                {
                    self.transition();
                } else {
                    if let Some(game) = &mut self.game {
                        game.ending = None;
                    }
                    self.reset_room_timing();
                }
            }
        }
        true
    }
    fn finish_game_over(&mut self) -> bool {
        use spelunky_core::progression::GameOverDestination;
        let destination = self
            .game
            .as_ref()
            .and_then(|game| game.game_over.destination);
        let Some(destination) = destination else {
            return false;
        };
        self.snapshot_lifetime_stats();
        if let Some(game) = &mut self.game {
            commit_source_highscore_update(game, &mut self.store.data);
            capture_challenge_records(game, &mut self.store.data.challenge_records);
        }
        if let Err(error) = self.store.save() {
            self.toast(error);
        }
        match destination {
            GameOverDestination::Editor => {
                // oPlayer1 Step clears global.prevCustomLevel only on the
                // acknowledged-death return; a successful exit keeps it.
                self.editor_test_previous_level.clear();
                self.screen(Screen::Editor);
            }
            GameOverDestination::CustomLevels => self.screen(Screen::Custom),
            GameOverDestination::Scores => {
                if let Some(game) = &mut self.game {
                    game.flags.insert("reset_run_on_hub".into());
                }
                self.open_hub(spelunky_core::hub::HubKind::Scores);
            }
        }
        true
    }
    fn transition(&mut self) {
        // Classic's oTransition Create event clears both source message globals.
        clear_source_dialogue_on_transition(
            &mut self.source_message,
            &mut self.drawn_source_message,
        );
        let score_data_changed = if let Some(game) = &mut self.game {
            let mut changed = commit_source_highscore_update(game, &mut self.store.data);
            changed |= capture_challenge_records(game, &mut self.store.data.challenge_records);
            changed
        } else {
            false
        };
        if score_data_changed {
            if let Err(error) = self.store.save() {
                self.toast(error);
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        let mut native_resolution_failed = false;
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(key) = self
            .game
            .as_ref()
            .filter(|game| game.flags.contains("custom"))
            .and_then(|game| {
                game.flags
                    .iter()
                    .find_map(|flag| flag.strip_prefix("custom_level:"))
                    .or_else(|| {
                        game.flags
                            .iter()
                            .find_map(|flag| flag.strip_prefix("default_next_custom:"))
                    })
            })
            .map(str::to_owned)
        {
            if let Err(error) = refresh_native_custom_target(
                std::path::Path::new("levels"),
                &key,
                &mut self.native_custom_level_paths,
                &mut self.custom_level_catalog,
                &mut self.unreadable_custom_levels,
            ) {
                native_resolution_failed = true;
                self.toast(error);
            }
        }
        let Some(game) = &mut self.game else {
            return;
        };
        consume_onboarding(game, &mut self.store.data);
        if let Some(destination) = game
            .flags
            .iter()
            .find_map(|flag| flag.strip_prefix("hub_destination:"))
            .map(str::to_owned)
        {
            game.flags
                .retain(|flag| !flag.starts_with("hub_destination:"));
            match destination.as_str() {
                "title" => self.open_hub(spelunky_core::hub::HubKind::Title),
                "scores" => self.open_hub(spelunky_core::hub::HubKind::Scores),
                "sun" => self.open_hub(spelunky_core::hub::HubKind::Sun),
                "moon" => self.open_hub(spelunky_core::hub::HubKind::Moon),
                "stars" => self.open_hub(spelunky_core::hub::HubKind::Stars),
                "tutorial" => self.start_from_hub(true, 1),
                "shortcut5" | "shortcut9" | "shortcut13" => {
                    let level = destination
                        .trim_start_matches("shortcut")
                        .parse::<u32>()
                        .unwrap_or(1);
                    self.start_from_hub(false, level);
                }
                _ => self.start_from_hub(false, 1),
            }
            return;
        }
        if game.flags.contains("custom") {
            #[cfg(not(target_arch = "wasm32"))]
            let levels = if native_resolution_failed {
                &std::collections::BTreeMap::new()
            } else {
                &self.custom_level_catalog
            };
            #[cfg(target_arch = "wasm32")]
            let levels = &self.custom_level_catalog;
            match custom_exit(game, levels, self.editor_play) {
                CustomExit::Editor => self.screen(Screen::Editor),
                CustomExit::Finished => {}
                CustomExit::Continued => self.reset_room_timing(),
                CustomExit::Invalid { target, reason } => {
                    self.toast(format!("LINKED LEVEL INVALID: {target} ({reason})"));
                    self.screen(Screen::Custom)
                }
            }
        } else {
            let source_transition_complete = game.ending.as_ref().is_some_and(|ending| {
                ending.kind == spelunky_core::ending::EndingKind::Transition
                    && ending.stage == spelunky_core::ending::EndingStage::Complete
            });
            if let Some(donation) = (!source_transition_complete)
                .then(|| TransitionDonation::begin(game))
                .flatten()
            {
                self.donation = Some(donation);
                self.screen(Screen::Donation);
            } else {
                game.next_level();
                self.reset_room_timing();
            }
        }
    }
    fn continue_transition(&mut self) {
        self.donation = None;
        if let Some(game) = &mut self.game {
            game.next_level();
            resume_room_music(game);
        }
        self.screen(Screen::Playing);
    }
    fn shortcuts(&self) -> Vec<u32> {
        let unlocks = effective_shortcut_unlocks(&self.store.data.unlocks, self.game.as_ref());
        // rTitle authors oXShortcut5 unconditionally; only the later doors
        // depend on Tunnel Man donations (oTitle Create and the room events).
        [5, 9, 13]
            .into_iter()
            .filter(|level| *level == 5 || unlocks.contains(&format!("shortcut_{level}")))
            .collect()
    }
    fn update(&mut self) {
        if self.browser_ended {
            return;
        }
        self.flush_source_music();
        if !matches!(self.screen, Screen::Playing | Screen::Finished) {
            let pressed = self.input.take_music_pressed();
            if pressed && source_music_input_active(self.screen, self.game.as_ref()) {
                if let Some(game) = &mut self.game {
                    spelunky_core::music::key_pressed(game);
                }
            }
        }
        if self.exit_requested {
            return;
        }
        let now = self.now();
        let host_frame = self.timing.begin_frame(now);
        let mut source_resume_tick = false;
        if self.focused && !self.occluded {
            self.input.update_gamepad();
        }
        let controller_buttons = self.input.controller_pressed();
        let browser_direction_controls = self.input.browser_direction_pressed();
        let mut buttons = self.input.ui_pressed();
        if self.screen == Screen::Pause {
            suppress_pause_menu_screen_transition_edges(
                &mut buttons,
                &self.input,
                &self.source_controller_step,
                self.pause_start_requested,
            );
        }
        if self.screen == Screen::Settings {
            settings_controller_frame(
                &mut self.settings_ui,
                &mut self.store.data.settings,
                &[] as &[crate::controller::Binding],
                &mut buttons,
            );
            let directions_changed = settings_browser_direction_frame(
                &mut self.settings_ui,
                &mut self.store.data.settings,
                &browser_direction_controls,
                &mut buttons,
            );
            if directions_changed {
                self.settings_changed();
            }
        }
        // Gamepad state is polled, so it cannot supply the trusted browser
        // gesture required to resume audio or retry a rejected music stream.
        if !buttons.is_empty() || !controller_buttons.is_empty() {
            #[cfg(target_arch = "wasm32")]
            if !self.audio.is_unlocked() {
                self.audio_activation_prompt = true;
            }
        }
        if self.screen == Screen::Pause && buttons.contains(&UiButton::Pause) {
            // The fixed source-tick snapshot owns Pause Start. Drop its
            // render-rate UI edge so it cannot bypass the source latch.
            // Start has source action priority over pause-menu navigation.
            buttons.clear();
        }
        let controller_screen = self.screen;
        for button in buttons {
            // One physical control may be both Confirm/Cancel and remapped
            // Start. Its remaining edges belong to the screen it came from.
            if self.screen != controller_screen {
                break;
            }
            if self.screen == Screen::Donation {
                match button {
                    // Classic reads Attack and Start from oGamepad once per
                    // Step. The source-tick Donation input below owns those
                    // controls. Keep the port's extra East/Cancel affordance
                    // only while East remains held at a source tick.
                    UiButton::Confirm | UiButton::Pause => {}
                    UiButton::Cancel => self.donation_cancel_requested = true,
                    _ => {}
                }
                continue;
            }
            if self.screen == Screen::Playing
                && self
                    .game
                    .as_ref()
                    .and_then(|game| game.opening.as_ref())
                    .is_some_and(|opening| !opening.can_pause)
            {
                // Attack has already been preserved as InputFrame.attack_pressed;
                // only the controller Start edge maps to checkStartPressed here.
                self.cinematic_action |= button == UiButton::Pause;
                continue;
            }
            if self.screen == Screen::Playing
                && self
                    .game
                    .as_ref()
                    .is_some_and(ending_uses_cinematic_controls)
            {
                // Attack has already been preserved as InputFrame.attack_pressed;
                // the extra East/Cancel affordance is not a Classic skip input.
                self.cinematic_action |= button == UiButton::Pause;
                continue;
            }
            if self.screen == Screen::Playing
                && self
                    .game
                    .as_ref()
                    .is_some_and(|game| game.state == RunState::Dead)
            {
                self.cinematic_action |= button == UiButton::Pause;
                continue;
            }
            if self.screen == Screen::Playing
                && source_controller_pause_requested(self.game.as_ref(), button)
            {
                // The fixed source-tick snapshot handles Start after the
                // render-rate menu edge has been removed from this path.
                break;
            }
            if self.screen != Screen::Playing {
                if self.screen == Screen::Editor
                    && button == UiButton::Confirm
                    && !source_editor_controller_edge_allowed(button, self.cursor)
                {
                    // Editor Confirm is the configured controller Attack
                    // edge in Classic, which only plays inside the view.
                    continue;
                }
                let capturing =
                    self.screen == Screen::Settings && self.settings_ui.awaiting_binding();
                if let Some(key) = controller_menu_key(self.screen, button, capturing) {
                    if self.screen == Screen::Pause {
                        // These are menu edges, not physical keyboard presses.
                        // Source action edges were resolved above; keyboard aliases
                        // must not swallow a controller navigation or confirmation.
                        if !queue_paused_menu_key(
                            self.screen,
                            key,
                            &mut self.pending_pause_port_actions,
                        ) {
                            self.menu_key(key, None, false);
                        }
                    } else {
                        self.key(key, None, None);
                    }
                }
            }
        }
        let sfx_preload_ready = self.audio.sfx_preload_ready();
        apply_sfx_startup_gate(
            self.screen,
            sfx_preload_ready,
            &mut self.sfx_preload_was_ready,
            now,
            &mut self.timing,
            &mut self.input,
            &mut self.source_controller_step,
        );
        if ui_tick_clock_running(self.screen, self.focused, self.occluded)
            && self.screen == Screen::Settings
        {
            let frame = self
                .timing
                .advance_with_presentation_cap(host_frame, self.store.data.settings.frame_cap);
            for _ in 0..frame.ticks {
                if let Some(binding) = self
                    .input
                    .source_controller_capture_step(self.settings_ui.awaiting_controller_binding())
                {
                    let command = self
                        .settings_ui
                        .controller(binding, &mut self.store.data.settings);
                    self.apply_settings_command(command);
                }
                if self.settings_ui.tick_music_preview() {
                    self.apply_settings_audio_action();
                }
                if self.settings_ui.tick_effects_preview() {
                    self.audio.play("sndJump", 0.0);
                }
            }
        }
        if ui_tick_clock_running(self.screen, self.focused, self.occluded)
            && self.screen == Screen::Editor
        {
            let frame = self
                .timing
                .advance_with_presentation_cap(host_frame, self.store.data.settings.frame_cap);
            for _ in 0..frame.ticks {
                let command = self.editor.source_tick();
                self.editor_command(command);
                if self.screen != Screen::Editor {
                    break;
                }
            }
        }
        if ui_tick_clock_running(self.screen, self.focused, self.occluded)
            && self.screen == Screen::Donation
        {
            let frame = self
                .timing
                .advance_with_presentation_cap(host_frame, self.store.data.settings.frame_cap);
            for _ in 0..frame.ticks {
                let input = self.input.take_source_tick_phased().0;
                let cancel_requested = donation_controller_cancel_requested(
                    std::mem::take(&mut self.donation_cancel_requested),
                    &self.input,
                );
                if input.start_pressed || cancel_requested {
                    self.continue_transition();
                    break;
                }
                if let (Some(ui), Some(game)) = (&mut self.donation, &mut self.game) {
                    let paid = ui.tick(game, &input);
                    if paid > 0 {
                        replace_host_toast(
                            &mut self.message,
                            &mut self.message_until,
                            &mut self.message_simulated,
                            &format!("THANKS FOR THE ${paid} DONATION!"),
                            now + 4.,
                        );
                    }
                }
            }
        }
        if self.screen == Screen::Pause
            && ui_tick_clock_running(self.screen, self.focused, self.occluded)
        {
            let frame = self
                .timing
                .advance_with_presentation_cap(host_frame, self.store.data.settings.frame_cap);
            for _ in 0..frame.ticks {
                let (tick_input, keyboard_edges, controller_edges) =
                    self.input.take_source_tick_phased();
                let controller = self.source_controller_step.advance(controller_edges);
                let source_input = source_screen_control_input(keyboard_edges, controller);
                let start = source_screen_start_pressed(
                    std::mem::take(&mut self.pause_start_requested),
                    controller,
                );
                if let Some(control) =
                    source_paused_control(self.game.as_ref(), &source_input, start)
                {
                    // Any source pause-control branch consumes the parallel
                    // port-menu edge, including Bomb when its suicide guard
                    // blocks the actual action.
                    self.pending_pause_port_actions.clear();
                    // Bomb's branch consumes Rope/Start even if its room/life guard fails.
                    match control {
                        SourcePausedControl::Blocked => {}
                        SourcePausedControl::Suicide => {
                            self.resume_gameplay_input = Some(tick_input);
                            let stop_music =
                                self.game.as_mut().is_some_and(apply_source_pause_suicide);
                            self.screen(Screen::Playing);
                            source_resume_tick = true;
                            if stop_music {
                                self.audio.stop_all_music();
                            }
                        }
                        SourcePausedControl::Quit => {
                            self.request_app_exit();
                            return;
                        }
                        SourcePausedControl::Resume => {
                            // Classic resumes in oScreen Begin Step, then the
                            // later player Step still sees this frame's action
                            // edges, including newly sampled gamepad edges.
                            self.resume_gameplay_input = Some(tick_input);
                            self.screen(Screen::Playing);
                            source_resume_tick = true;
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
                let ready_host_keys = take_ready_paused_host_keys(
                    self.screen,
                    &self.input,
                    &self.source_controller_step,
                    self.pause_start_requested,
                    &mut self.pending_pause_host_keys,
                );
                for key in ready_host_keys {
                    if self.screen != Screen::Pause || self.exit_requested {
                        break;
                    }
                    self.flush_source_music();
                    if let Some(control) = source_host_control(self.screen, self.game.as_ref(), key)
                    {
                        if control == SourceHostControl::Suicide {
                            self.resume_gameplay_input = Some(tick_input);
                            source_resume_tick = true;
                        }
                        self.dispatch_source_host_control(control);
                    }
                }
                if self.screen != Screen::Pause || self.exit_requested {
                    break;
                }

                let ready_port_actions = take_ready_paused_port_actions(
                    self.screen,
                    &self.input,
                    &self.source_controller_step,
                    self.pause_start_requested,
                    &mut self.pending_pause_port_actions,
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
        }
        if self.screen == Screen::Playing
            && simulation_clock_running(
                self.screen,
                self.focused,
                self.occluded,
                self.game.as_ref(),
                sfx_preload_ready,
            )
        {
            let frame = if source_resume_tick {
                self.timing.advance_source_resume_tick(
                    host_frame.sampled_at,
                    self.store.data.settings.frame_cap,
                )
            } else {
                self.timing
                    .advance_with_presentation_cap(host_frame, self.store.data.settings.frame_cap)
            };
            for _ in 0..frame.ticks {
                let (mut input, keyboard_edges, controller, resumed_source_tick) =
                    take_playing_source_tick(
                        &mut self.input,
                        &mut self.source_controller_step,
                        &mut self.resume_gameplay_input,
                    );
                let source_control_input = source_screen_control_input(keyboard_edges, controller);
                let mut start = if resumed_source_tick {
                    false
                } else {
                    source_screen_start_pressed(
                        std::mem::take(&mut self.pause_start_requested),
                        controller,
                    )
                };
                if !resumed_source_tick
                    && take_playing_pause_request(&source_control_input, &mut start)
                {
                    self.screen(Screen::Pause);
                    break;
                }
                apply_cinematic_start(&mut input, &mut self.cinematic_action);
                apply_credits_keyboard_skip(&mut input, &mut self.credits_keyboard_skip);
                let mut source_score_changed = false;
                let viewport = self.viewport();
                if let Some(game) = &mut self.game {
                    let mut begin_message = self.source_message.clone();
                    game.down_to_run = self.store.data.settings.down_to_run;
                    configure_simulation_view(game, Screen::Playing, viewport);
                    consume_source_music(&mut self.audio, &mut self.source_music, game);
                    self.cheat_ui.cheats.apply(game);
                    game.step(&input);
                    self.cheat_ui.cheats.apply(game);
                    #[cfg(target_arch = "wasm32")]
                    if let Some(callback) = &self.test_source_step {
                        publish_test_source_step(callback, game);
                    }
                    consume_source_music(&mut self.audio, &mut self.source_music, game);
                    self.timing.history_ready = true;
                    for event in &game.events {
                        match event {
                            GameEvent::SoundStop { name } => self.audio.stop_sound(name),
                            GameEvent::SoundPan { name, pan } => {
                                self.audio.set_sound_pan(name, *pan)
                            }
                            GameEvent::Sound { name, pos } => {
                                self.audio.play(name, source_sound_pan(*pos))
                            }
                            GameEvent::SoundIfIdle { name, pos } => {
                                self.audio.play_if_idle(name, source_sound_pan(*pos))
                            }
                            GameEvent::Message(message) => {
                                // Bare events are host notices, never source
                                // assignments inferred from an unrelated timer.
                                replace_host_toast(
                                    &mut self.message,
                                    &mut self.message_until,
                                    &mut self.message_simulated,
                                    message,
                                    now + 5.,
                                );
                            }
                            GameEvent::Dialogue(message) => {
                                replace_source_dialogue(
                                    &mut self.message,
                                    &mut self.message_until,
                                    &mut self.message_simulated,
                                    &mut self.source_message,
                                    message,
                                );
                            }
                            GameEvent::ClearSourceDialogue => {
                                clear_source_dialogue_on_transition(
                                    &mut self.source_message,
                                    &mut self.drawn_source_message,
                                );
                                begin_message = None;
                            }
                            _ => {}
                        }
                    }
                    self.drawn_source_message = begin_source_message(game, begin_message.as_ref());
                    source_score_changed =
                        commit_source_highscore_update(game, &mut self.store.data);
                }
                if source_score_changed {
                    if let Err(error) = self.store.save() {
                        self.toast(error);
                    }
                }
                if self.finish_cinematic() {
                    break;
                }
                if self.finish_game_over() {
                    break;
                }
                let state = self.game.as_ref().map(|g| g.state);
                if state == Some(RunState::Transition)
                    || self.game.as_ref().is_some_and(|game| {
                        game.flags
                            .iter()
                            .any(|flag| flag.starts_with("hub_destination:"))
                    })
                {
                    self.transition();
                    break;
                }
                if state == Some(RunState::Dead) {
                    // Source writes highscores on the lethal frame, before
                    // corpse/world simulation advances the room clock again.
                    self.finish_record();
                } else if state == Some(RunState::Won) {
                    self.finish_record();
                    self.open_hub(spelunky_core::hub::HubKind::Scores);
                    break;
                }
            }
        }
        if self.screen == Screen::Finished
            && simulation_clock_running(
                self.screen,
                self.focused,
                self.occluded,
                self.game.as_ref(),
                sfx_preload_ready,
            )
        {
            let frame = self
                .timing
                .advance_with_presentation_cap(host_frame, self.store.data.settings.frame_cap);
            let viewport = self.viewport();
            for _ in 0..frame.ticks {
                if let Some(game) = &mut self.game {
                    game.down_to_run = self.store.data.settings.down_to_run;
                    configure_simulation_view(game, Screen::Finished, viewport);
                    let input = self.input.take_tick();
                    consume_source_music(&mut self.audio, &mut self.source_music, game);
                    game.step(&spelunky_core::InputFrame {
                        music_pressed: input.music_pressed,
                        ..Default::default()
                    });
                    consume_source_music(&mut self.audio, &mut self.source_music, game);
                    self.timing.history_ready = true;
                    for event in &game.events {
                        match event {
                            GameEvent::SoundStop { name } => self.audio.stop_sound(name),
                            GameEvent::SoundPan { name, pan } => {
                                self.audio.set_sound_pan(name, *pan)
                            }
                            GameEvent::Sound { name, pos } => {
                                self.audio.play(name, source_sound_pan(*pos))
                            }
                            GameEvent::SoundIfIdle { name, pos } => {
                                self.audio.play_if_idle(name, source_sound_pan(*pos))
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        if let Some(game) = &mut self.game {
            consume_onboarding(game, &mut self.store.data);
        }
        let highscores_reset = self
            .game
            .as_mut()
            .is_some_and(|game| consume_highscores_reset(game, &mut self.store.data));
        if highscores_reset {
            if let Err(error) = self.store.save() {
                self.toast(error);
            }
        }
        self.snapshot_lifetime_stats();
        if let Some(game) = &self.game {
            let previous = self.store.data.unlocks.clone();
            let previous_challenges = self.store.data.challenge_records.clone();
            capture_challenge_records(game, &mut self.store.data.challenge_records);
            if game.flags.contains("hub") {
                self.store
                    .data
                    .unlocks
                    .retain(|flag| !flag.starts_with("character_"));
            }
            capture_live_persistent_unlocks(game, &mut self.store.data);
            if self.store.data.unlocks != previous
                || self.store.data.challenge_records != previous_challenges
            {
                if let Err(error) = self.store.save() {
                    self.toast(error)
                }
            }
        }
        // Only actual source producers authorize a new play/stop. Presentation
        // polling must not replace literal M selection or restart after OFF.
        self.flush_source_music();
        self.audio.update();
    }
    fn draw(&self, alpha: f64, buffers: &mut scene::SceneBuffers) {
        buffers.quads.clear();
        let Some(atlas) = &self.atlas else {
            return;
        };
        let viewport = self.viewport();
        if matches!(
            self.screen,
            Screen::Playing | Screen::Pause | Screen::Cheats | Screen::Finished | Screen::Donation
        ) {
            if let Some(game) = &self.game {
                scene::game_scene_in_view_into(
                    game,
                    alpha,
                    self.store.data.settings.pixel_snap,
                    atlas,
                    viewport,
                    buffers,
                );
            }
        } else {
            rect(
                &mut buffers.quads,
                [0., 0., viewport.width, viewport.height],
                [0.055, 0.035, 0.03, 1.],
            );
        }
        let quads = &mut buffers.quads;
        // Scene owns the expanded world and its HUD. Host menus, editor and
        // overlays retain their authored coordinates within the centered UI.
        let ui_start = quads.len();
        match self.screen {
            Screen::Playing => {
                if let Some(game) = self.game.as_ref().filter(|game| {
                    game.state == RunState::Dead
                        || (game.flags.contains("hub_moon")
                            && game.data.get("timer").copied().unwrap_or(0.0) < 0.0)
                }) {
                    let hint = source_game_over_hint_for_input(game, self.editor_play, &self.input);
                    scene::game_over_overlay(quads, atlas, game, &hint);
                }
            }
            Screen::Donation => {
                rect(quads, [22., 25., 276., 190.], [0.035, 0.02, 0.015, 0.97]);
                text(quads, atlas, "TUNNEL MAN", 99., 38., 1.5, GOLD);
                if let Some(frame) = atlas.sprite("sTunnelManLeft", 0.) {
                    quads.push(DrawQuad {
                        rect: [38., 76., frame.size[0] * 2., frame.size[1] * 2.],
                        uv: frame.uv,
                        color: WHITE,
                        ..Default::default()
                    });
                }
                if let (Some(ui), Some(game)) = (&self.donation, &self.game) {
                    text(
                        quads,
                        atlas,
                        &format!("SHORTCUT TO LEVEL {}", ui.destination),
                        91.,
                        75.,
                        1.,
                        WHITE,
                    );
                    text(
                        quads,
                        atlas,
                        &format!("STILL NEEDED: ${}", ui.remaining(game)),
                        91.,
                        94.,
                        0.9,
                        WHITE,
                    );
                    text(
                        quads,
                        atlas,
                        &format!("YOUR GOLD: ${}", game.player.money),
                        91.,
                        111.,
                        0.9,
                        WHITE,
                    );
                    if ui.complete(game) {
                        text(quads, atlas, "THE SHORTCUT IS OPEN!", 60., 141., 1., GOLD);
                    } else {
                        text(
                            quads,
                            atlas,
                            &format!("DONATE: ${}", ui.amount),
                            83.,
                            141.,
                            1.4,
                            GOLD,
                        );
                    }
                }
                text(
                    quads,
                    atlas,
                    "UP/DOWN SELECT (HOLD TO SPEED UP)",
                    35.,
                    173.,
                    0.85,
                    WHITE,
                );
                text(
                    quads,
                    atlas,
                    "ATTACK / PAY / A: DONATE",
                    56.,
                    188.,
                    0.85,
                    WHITE,
                );
                text(
                    quads,
                    atlas,
                    "ENTER / ESC / B: CONTINUE",
                    54.,
                    201.,
                    0.85,
                    WHITE,
                );
            }
            Screen::Editor => self.editor.draw(atlas, quads),
            Screen::Settings => {
                let mut settings = self.store.data.settings.clone();
                settings.controller_enabled = self.input.controller_enabled();
                #[cfg(target_arch = "wasm32")]
                let fullscreen_active = browser_fullscreen_active();
                #[cfg(not(target_arch = "wasm32"))]
                let fullscreen_active = self
                    .window
                    .as_ref()
                    .is_some_and(|window| window.fullscreen().is_some());
                self.settings_ui.draw_with_gamepad(
                    atlas,
                    quads,
                    &settings,
                    Some(self.input.primary_gamepad_connected()),
                    fullscreen_active,
                );
            }
            Screen::Title => {
                text(quads, atlas, "SPELUNKY", 64., 18., 2.8, GOLD);
                text(quads, atlas, "CLASSIC / RUST", 88., 45., 1., WHITE);
                self.menu(quads, atlas, &TITLE_MENU_ITEMS, 72., 60., 14.);
                text(
                    quads,
                    atlas,
                    "ARROWS + ENTER / CONTROLLER",
                    54.,
                    213.,
                    0.8,
                    WHITE,
                );
                text(
                    quads,
                    atlas,
                    "F2 EDITOR  F3 LEVELS  F4 FULLSCREEN",
                    65.,
                    224.,
                    0.8,
                    WHITE,
                );
                text(
                    quads,
                    atlas,
                    "UNOFFICIAL MOD - (C) 2008,2009 DEREK YU/MOSSMOUTH",
                    12.,
                    234.,
                    0.55,
                    WHITE,
                );
            }
            Screen::Cheats => self.cheat_ui.draw(atlas, quads),
            Screen::Pause => {
                self.panel(quads);
                text(quads, atlas, "PAUSED", 123., 53., 1.5, GOLD);
                let controls_index = self.pause_summary.len().saturating_sub(1);
                for (index, line) in self.pause_summary.iter().enumerate() {
                    let is_controls = index == controls_index;
                    let y = if is_controls {
                        178.
                    } else {
                        70. + index as f32 * 11.
                    };
                    text(quads, atlas, line, 48., y, 0.68, WHITE);
                }
                self.menu(
                    quads,
                    atlas,
                    if self.editor_play {
                        &["RESUME", "SETTINGS", "RETURN TO EDITOR", "TITLE", "CHEATS"]
                    } else {
                        &["RESUME", "SETTINGS", "TITLE", "CHEATS"]
                    },
                    155.,
                    76.,
                    21.,
                );
            }
            Screen::Finished => {
                self.panel(quads);
                let won = self.game.as_ref().is_some_and(|g| g.state == RunState::Won);
                text(
                    quads,
                    atlas,
                    if won {
                        "YOU MADE IT!"
                    } else {
                        "ADVENTURE OVER"
                    },
                    82.,
                    49.,
                    1.5,
                    GOLD,
                );
                if let Some(game) = &self.game {
                    text(
                        quads,
                        atlas,
                        &format!(
                            "${}  LEVEL {}  {:.1}S",
                            game.player.money,
                            game.world.level,
                            (source_elapsed_ms(game) / 1000) as f64
                        ),
                        66.,
                        79.,
                        1.,
                        WHITE,
                    );
                }
                self.menu(
                    quads,
                    atlas,
                    if self.editor_play {
                        &["RETURN TO EDITOR", "TITLE"]
                    } else if self.is_hub() {
                        &["RETRY CHALLENGE", "RETURN TO HUB"]
                    } else if self.is_custom() {
                        &["CUSTOM LEVELS", "TITLE"]
                    } else {
                        &["NEW ADVENTURE", "TITLE"]
                    },
                    81.,
                    116.,
                    22.,
                );
            }
            Screen::Shortcuts => {
                text(quads, atlas, "TUNNEL SHORTCUTS", 68., 20., 1.5, GOLD);
                let mut entries: Vec<String> = self
                    .shortcuts()
                    .iter()
                    .map(|level| format!("START AT LEVEL {level}"))
                    .collect();
                if entries.is_empty() {
                    text(
                        quads,
                        atlas,
                        "DONATE TO TUNNEL MAN TO OPEN SHORTCUTS",
                        16.,
                        70.,
                        0.85,
                        WHITE,
                    );
                }
                entries.push("BACK".into());
                let refs: Vec<&str> = entries.iter().map(String::as_str).collect();
                self.menu(quads, atlas, &refs, 73., 103., 23.);
            }
            Screen::Custom => self.draw_custom_levels(quads, atlas),
            Screen::Records => {
                text(quads, atlas, "RUN RECORDS", 88., 14., 1.5, GOLD);
                let mut records: Vec<_> = self.store.data.records.iter().collect();
                records.sort_by_key(|r| std::cmp::Reverse(r.score));
                for (index, record) in records.iter().take(11).enumerate() {
                    text(
                        quads,
                        atlas,
                        &format!(
                            "${:<7} L{:02} {:>5.1}S K{:03} R{:02} {} {}",
                            record.score,
                            record.level,
                            record.elapsed_seconds() as f64,
                            record.kills,
                            record.rescues,
                            if record.rules == spelunky_core::RulesPreset::Classic {
                                "CLASSIC"
                            } else {
                                "ASSIST"
                            },
                            if record.won { "WIN" } else { "" }
                        ),
                        10.,
                        49. + index as f32 * 14.,
                        0.9,
                        WHITE,
                    );
                }
                if records.is_empty() {
                    text(
                        quads,
                        atlas,
                        "YOUR ADVENTURES WILL APPEAR HERE",
                        24.,
                        90.,
                        1.,
                        WHITE,
                    );
                }
                text(
                    quads,
                    atlas,
                    "ESC / ENTER BACK TO STATS",
                    77.,
                    220.,
                    0.8,
                    WHITE,
                );
            }
            Screen::Stats => {
                let stats = &self.store.data.lifetime_stats;
                text(
                    quads,
                    atlas,
                    "EXTENDED LIFETIME STATS",
                    57.,
                    12.,
                    1.35,
                    GOLD,
                );
                for (index, line) in lifetime_stats_summary_lines(stats).iter().enumerate() {
                    text(
                        quads,
                        atlas,
                        line,
                        8.,
                        30. + index as f32 * 8.5,
                        0.66,
                        WHITE,
                    );
                }
                self.menu(
                    quads,
                    atlas,
                    &[
                        if self.store.data.classic_stats_imported {
                            "CLASSIC STATS ALREADY IMPORTED"
                        } else {
                            "IMPORT CLASSIC STATS.TXT"
                        },
                        "EXPORT STATS.TXT",
                        "RUN HISTORY",
                        "BACK",
                    ],
                    63.,
                    137.,
                    17.,
                );
                let io_help = if cfg!(target_arch = "wasm32") {
                    "BROWSER: IMPORT WITH PICKER / EXPORT DOWNLOADS"
                } else {
                    "NATIVE: DROP stats.txt TO IMPORT / WRITES ON EXIT"
                };
                text(quads, atlas, io_help, 17., 211., 0.62, WHITE);
                text(quads, atlas, "ESC BACK", 132., 223., 0.75, WHITE);
            }
            Screen::About => {
                text(quads, atlas, "SPELUNKY CLASSIC", 50., 20., 1.6, GOLD);
                for (index, line) in [
                    "(C) 2008,2009 DEREK YU / MOSSMOUTH",
                    "UNOFFICIAL MODIFIED RUST PORT",
                    "CLASSIC 1.1 REFERENCE",
                    "FREE DISTRIBUTION - DO NOT SELL",
                    "LICENSE: ASSETS/LICENSE",
                    "",
                    "30 HZ AUTHORITATIVE SIMULATION",
                    "SMOOTH DISPLAY-REFRESH PRESENTATION",
                    "NATIVE LINUX + WEBGL 2 / WASM",
                    "",
                    "ARROWS MOVE, Z JUMP, X ATTACK",
                    ABOUT_CONTROL_HINT,
                    "SHIFT RUN, UP EXIT, P PAY",
                ]
                .iter()
                .enumerate()
                {
                    text(
                        quads,
                        atlas,
                        line,
                        13.,
                        53. + index as f32 * 11.,
                        0.85,
                        WHITE,
                    );
                }
                text(quads, atlas, "ESC / ENTER BACK", 98., 220., 0.8, WHITE);
            }
        }
        if self.store.warning.is_some() {
            rect(quads, [0., 0., 320., 10.], [0.4, 0.08, 0.03, 0.95]);
            text(
                quads,
                atlas,
                "SAVE UNAVAILABLE - SESSION DATA IS IN MEMORY",
                4.,
                1.,
                0.7,
                WHITE,
            );
        }
        let message_visible = if self.message_simulated {
            matches!(
                self.screen,
                Screen::Playing | Screen::Pause | Screen::Finished | Screen::Donation
            ) && self.game.as_ref().is_some_and(|game| {
                game.data
                    .get("message_timer")
                    .is_some_and(|timer| *timer > 0.)
            })
        } else {
            self.now() < self.message_until
        };
        let source_visible = matches!(self.screen, Screen::Playing | Screen::Pause)
            && self.drawn_source_message.is_some();
        if source_visible {
            let message = self.drawn_source_message.as_ref().unwrap();
            let pay = self.input.source_action_label("pay");
            scene::source_message(
                quads,
                atlas,
                &message.first.replace("{PAY}", &pay),
                &message.second.replace("{PAY}", &pay),
                self.game
                    .as_ref()
                    .is_some_and(|game| game.flags.contains("tutorial")),
            );
        }
        if !source_visible
            && !(self.message_simulated && self.source_message.is_some())
            && !self.message.is_empty()
            && message_visible
        {
            let lines = wrap_message(&self.message, 54);
            let height = lines.len() as f32 * 9. + 8.;
            let top = 240. - height;
            rect(quads, [0., top, 320., height], [0., 0., 0., 0.92]);
            for (index, line) in lines.iter().enumerate() {
                text(
                    quads,
                    atlas,
                    line,
                    5.,
                    top + 4. + index as f32 * 9.,
                    0.85,
                    GOLD,
                );
            }
        }
        #[cfg(target_arch = "wasm32")]
        if self.audio_activation_prompt && !self.audio.is_unlocked() {
            rect(quads, [47., 210., 226., 18.], [0., 0., 0., 0.9]);
            text(
                quads,
                atlas,
                "CLICK OR PRESS A KEY FOR SOUND",
                77.,
                216.,
                0.7,
                GOLD,
            );
        }
        offset_fixed_ui(&mut quads[ui_start..], viewport.ui_origin());
        if self.profiler.enabled {
            let x = (viewport.width - 298.0).max(0.0);
            rect(quads, [x, 0.0, 298.0, 79.0], [0.0, 0.0, 0.0, 0.88]);
            for (row, line) in self.profiler.overlay.lines().enumerate() {
                text(
                    quads,
                    atlas,
                    line,
                    x + 3.0,
                    3.0 + row as f32 * 9.0,
                    0.72,
                    WHITE,
                );
            }
        }
    }
    fn viewport(&self) -> Viewport {
        self.renderer
            .as_ref()
            .map(Renderer::viewport)
            .unwrap_or_else(Viewport::canonical)
    }
    fn apply_source_cursor_visibility(&mut self) {
        let visible = source_cursor_visible(self.screen, &self.editor);
        self.system_cursor_visible = visible;
        if let Some(window) = &self.window {
            window.set_cursor_visible(visible);
        }
    }
    #[cfg(target_arch = "wasm32")]
    fn publish_test_snapshot(&self, alpha: f64) {
        let Some(window) = web_sys::window() else {
            return;
        };
        let enabled = js_sys::Reflect::get(&window, &"__SPELUNKY_TEST_MODE__".into())
            .ok()
            .and_then(|value| value.as_bool())
            == Some(true);
        if !enabled {
            return;
        }
        let mut snapshot = test_snapshot(
            self.screen,
            self.game.as_ref(),
            alpha,
            self.store.data.settings.pixel_snap,
        );
        snapshot["rendererReady"] = serde_json::Value::Bool(self.renderer.is_some());
        snapshot["hostFocused"] = serde_json::Value::Bool(self.focused);
        snapshot["hostOccluded"] = serde_json::Value::Bool(self.occluded);
        snapshot["renderSequence"] = self.browser_render_sequence.into();
        apply_viewport_snapshot(
            &mut snapshot,
            self.game.as_ref(),
            self.viewport(),
            self.store.data.settings.pixel_snap,
        );
        snapshot["sourceMessage"] = self.drawn_source_message.as_ref().map(|message| {
            serde_json::json!({
                "first": message.first, "second": message.second,
                "timer": self.game.as_ref().and_then(|game| game.presentation().data.get("source_message_begin_timer")).copied().unwrap_or(0.),
            })
        }).unwrap_or(serde_json::Value::Null);
        if let Ok(value) = js_sys::JSON::parse(&snapshot.to_string()) {
            let _ = js_sys::Reflect::set(&window, &"__spelunkyTest".into(), &value);
        }
    }
    fn panel(&self, q: &mut Vec<DrawQuad>) {
        rect(q, [40., 35., 240., 165.], [0.025, 0.015, 0.015, 0.95]);
    }
    fn menu(
        &self,
        q: &mut Vec<DrawQuad>,
        atlas: &Atlas,
        items: &[&str],
        x: f32,
        y: f32,
        spacing: f32,
    ) {
        for (index, item) in items.iter().enumerate() {
            text(
                q,
                atlas,
                &format!("{} {item}", if index == self.selection { ">" } else { " " }),
                x,
                y + index as f32 * spacing,
                1.,
                if index == self.selection { GOLD } else { WHITE },
            );
        }
    }
    fn pointer(&mut self) {
        match self.screen {
            Screen::Editor => {
                let command = self.editor.stage_pointer(
                    self.cursor[0],
                    self.cursor[1],
                    self.mouse_left,
                    self.mouse_right,
                );
                self.editor_command(command);
                self.apply_source_cursor_visibility();
            }
            Screen::Settings => {
                let command = self.settings_ui.pointer_move(
                    self.cursor[0],
                    self.cursor[1],
                    self.mouse_left,
                    &mut self.store.data.settings,
                );
                self.apply_settings_command(command);
                self.apply_settings_audio_action();
            }
            Screen::Custom => self
                .level_selector
                .move_pointer(self.mouse_left, self.cursor),
            _ => {}
        }
    }
    fn pointer_press(&mut self) {
        match self.screen {
            Screen::Custom => self.level_selector.press_load(self.cursor),
            Screen::Settings => {
                let command = self.settings_ui.pointer_press_with_runtime_controller(
                    self.cursor[0],
                    self.cursor[1],
                    &mut self.store.data.settings,
                    self.input.controller_enabled(),
                );
                self.apply_settings_command(command);
                self.apply_settings_audio_action();
            }
            _ => {}
        }
    }
    fn pointer_release(&mut self) {
        let load_button_pressed = self.level_selector.release_load(self.cursor);
        if self.screen == Screen::Settings {
            let was_awaiting_controller_binding = self.settings_ui.awaiting_controller_binding();
            let command = self.settings_ui.pointer_release(
                self.cursor[0],
                self.cursor[1],
                &mut self.store.data.settings,
            );
            if !was_awaiting_controller_binding && self.settings_ui.awaiting_controller_binding() {
                self.input.arm_source_controller_capture();
            }
            self.apply_settings_command(command);
            self.apply_settings_audio_action();
        }
        if self.screen == Screen::Custom {
            self.custom_level_pointer_release(load_button_pressed);
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn publish_browser_pause_menu_state(screen: Screen, settings_return: Screen) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let open =
        screen == Screen::Pause || (screen == Screen::Settings && settings_return == Screen::Pause);
    let _ = js_sys::Reflect::set(
        &window,
        &wasm_bindgen::JsValue::from_str("__spelunkyPauseMenuOpen"),
        &wasm_bindgen::JsValue::from_bool(open),
    );
    if let Ok(event) = web_sys::Event::new(PAUSE_MENU_STATE_EVENT) {
        let _ = window.dispatch_event(&event);
    }
}

#[cfg(any(test, target_arch = "wasm32"))]
fn adaptive_actor_snapshot(game: &Game) -> (Vec<serde_json::Value>, usize) {
    // Explicit fixture families only; include parked source instances as well
    // as published world instances. This reads state and never schedules work.
    let mut selected: Vec<_> = game
        .world
        .entities
        .iter()
        .map(|entity| (entity, false))
        .chain(
            game.dispatcher
                .hidden_entities()
                .iter()
                .map(|entity| (entity, true)),
        )
        .filter(|(entity, _)| {
            matches!(
                entity.object.as_str(),
                "oSnake" | "oShopkeeper" | "oSpringTrap"
            )
        })
        .collect();
    selected.sort_by_key(|(entity, _)| entity.id);
    let total = selected.len();
    let records = selected
        .into_iter()
        .take(64)
        .map(|(entity, hidden)| {
            serde_json::json!({
                "id": entity.id.to_string(), "object": entity.object, "hidden": hidden,
                "alive": entity.alive, "engineActive": entity.engine_active,
                "x": entity.pos.x, "y": entity.pos.y,
                "previousX": entity.previous_pos.x, "previousY": entity.previous_pos.y,
                "sprite": entity.sprite, "frame": entity.animation,
            })
        })
        .collect();
    (records, total)
}

#[cfg(target_arch = "wasm32")]
fn test_source_step_callback() -> Option<js_sys::Function> {
    use wasm_bindgen::JsCast;

    let window = web_sys::window()?;
    if js_sys::Reflect::get(&window, &"__SPELUNKY_TEST_MODE__".into())
        .ok()
        .and_then(|value| value.as_bool())
        != Some(true)
    {
        return None;
    }
    js_sys::Reflect::get(&window, &"__spelunkySourceStep".into())
        .ok()?
        .dyn_into()
        .ok()
}

#[cfg(target_arch = "wasm32")]
fn publish_test_source_step(callback: &js_sys::Function, game: &Game) {
    let player = &game.player;
    let snapshot = serde_json::json!({
        "tick": game.tick,
        "player": {
            "x": player.pos.x, "y": player.pos.y, "vy": player.vel.y,
            "state": format!("{:?}", player.state), "grounded": player.grounded,
        },
    });
    if let Ok(value) = js_sys::JSON::parse(&snapshot.to_string()) {
        let _ = callback.call1(&wasm_bindgen::JsValue::UNDEFINED, &value);
    }
}

#[cfg(any(test, target_arch = "wasm32"))]
fn test_snapshot(
    screen: Screen,
    game: Option<&Game>,
    alpha: f64,
    pixel_snap: bool,
) -> serde_json::Value {
    let Some(game) = game else {
        return serde_json::json!({ "screen": format!("{screen:?}"), "player": null });
    };
    let presentation = game.presentation();
    let alpha = if presentation.flags.contains("render_discontinuity") {
        1.
    } else {
        alpha
    };
    let player = &game.player;
    let drawn_player = &presentation.player;
    let rendered = scene::interpolated_move_to(drawn_player.previous_pos, drawn_player.pos, alpha);
    let camera =
        scene::interpolated_move_to(presentation.previous_camera, presentation.camera, alpha);
    let screen_pos = spelunky_core::Vec2::new(rendered.x - camera.x, rendered.y - camera.y);
    let screen_x = if pixel_snap {
        screen_pos.x.round()
    } else {
        screen_pos.x
    };
    let screen_y = if pixel_snap {
        screen_pos.y.round()
    } else {
        screen_pos.y
    };
    let view = game.simulation_view_rect();
    let (actors, actor_count) = adaptive_actor_snapshot(game);
    let (draw_actors, draw_actor_count) = adaptive_actor_snapshot(presentation);
    let flares: Vec<_> = game
        .world
        .entities
        .iter()
        .filter(|entity| entity.alive && spelunky_core::catalog::is_a(&entity.object, "oFlare"))
        .map(|entity| {
            serde_json::json!({
                "id": entity.id, "x": entity.pos.x, "y": entity.pos.y,
                "dist_to_player": entity.data.get("dist_to_player"),
            })
        })
        .collect();
    let mut snapshot = serde_json::json!({
        "screen": format!("{screen:?}"), "state": format!("{:?}", game.state),
        "tick": game.tick, "levelTick": game.level_tick, "alpha": alpha,
        "seed": game.seed.to_string(),
        "rngAlgorithm": game.rng.algorithm(),
        "simulationVersion": game.simulation_version(),
        "rngState": game.rng.state_bits().to_string(),
        "deathTicks": game.data.get("death_ticks").copied().unwrap_or(0.),
        "money": player.money,
        "sourceTimeMs": game.source_elapsed_ms(),
        "opening": game.opening.as_ref().map(|opening| serde_json::json!({
            "kind": format!("{:?}", opening.kind), "stage": opening.stage,
            "drawStatus": opening.draw_status, "canPause": opening.can_pause,
            "playerPresent": opening.player_present, "fadeLevel": opening.fade_level,
        })),
        "gameOver": {
            "drawStatus": game.game_over.draw_status, "moneyCount": game.game_over.money_count,
            "acknowledged": game.game_over.acknowledged,
            "destination": game.game_over.destination.map(|destination| format!("{destination:?}")),
        },
        "ending": game.ending.as_ref().map(|ending| serde_json::json!({
            "kind": format!("{:?}", ending.kind), "stage": format!("{:?}", ending.stage),
            "stageTick": ending.stage_tick, "drawStatus": ending.draw_status,
            "drawLoot": ending.draw_loot,
            "levelMoney": ending.level_money(),
            "moneyCount": ending.money_count, "bonusAwarded": ending.bonus_awarded,
            "recordReady": ending.record_ready, "sourceTimeMs": ending.source_time_ms,
            "shortcutUsed": ending.shortcut_used, "fadeLevel": ending.fade_level,
            "fadeIn": ending.fade_in, "fadeOut": ending.fade_out,
            "creditsPage": ending.credits_page,
        })),
        "darkness": game.data.get("darkness"),
        "darkness_lerp": game.data.get("darkness_lerp"),
        "flares": flares,
        "lighting": scene::lighting_diagnostics(game, alpha),
        "world": {
            "name": game.world.name, "width": game.world.width, "height": game.world.height,
            "level": game.world.level, "entityCount": game.world.entities.len(),
            "dark": game.world.dark,
            "entrance": {"x": game.world.entrance.x, "y": game.world.entrance.y},
            "exit": {"x": game.world.exit.x, "y": game.world.exit.y},
        },
        "player": {
            "x": player.pos.x, "y": player.pos.y,
            "previousX": player.previous_pos.x, "previousY": player.previous_pos.y,
            "vx": player.vel.x, "vy": player.vel.y, "state": format!("{:?}", player.state),
            "grounded": player.grounded, "sprite": player.sprite,
            "health": player.health, "stun": player.stun, "invincible": player.invincible,
            "bombs": player.bombs, "ropes": player.ropes,
            "dist_to_nearest_light_source": player.data.get("dist_to_nearest_light_source"),
        },
        "rendered": {
            "x": rendered.x, "y": rendered.y, "screenX": screen_x, "screenY": screen_y,
            "previousX": drawn_player.previous_pos.x, "previousY": drawn_player.previous_pos.y,
            "currentX": drawn_player.pos.x, "currentY": drawn_player.pos.y,
            "sprite": drawn_player.sprite, "frame": drawn_player.animation,
        },
        "camera": {
            "x": presentation.camera.x, "y": presentation.camera.y,
            "previousX": presentation.previous_camera.x, "previousY": presentation.previous_camera.y,
            "renderedX": camera.x, "renderedY": camera.y,
            "authoritativeX": game.camera.x, "authoritativeY": game.camera.y,
        },
    });
    // Keep the existing large macro unchanged; add diagnostics separately so
    // both native cfg(test) and Wasm stay within the crate's recursion limit.
    snapshot["simulationView"] = serde_json::to_value(game.simulation_view)
        .expect("validated simulation view has finite serializable dimensions");
    snapshot["simulationViewRect"] =
        serde_json::json!({"x": view.x, "y": view.y, "w": view.w, "h": view.h});
    snapshot["actorSnapshotLimit"] = 64.into();
    snapshot["actorCounts"] =
        serde_json::json!({"authoritative": actor_count, "draw": draw_actor_count});
    snapshot["actors"] = serde_json::Value::Array(actors);
    snapshot["drawActors"] = serde_json::Value::Array(draw_actors);
    snapshot
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SourceHostControl {
    Suicide,
    Quit,
    Editor,
    CustomLevels,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PausePortAction {
    Cheats,
    MenuKey(KeyCode),
}

impl SourceHostControl {
    fn stops_all_music(self) -> bool {
        matches!(self, Self::Editor | Self::CustomLevels)
    }
}
fn source_host_control(
    screen: Screen,
    game: Option<&Game>,
    key: KeyCode,
) -> Option<SourceHostControl> {
    // The application title screen has no Classic room equivalent. Retain F3
    // there as a convenient custom-level shortcut. In the live rTitle hub,
    // Classic's F3 event opens rLoadLevel as well.
    if screen == Screen::Title {
        return match key {
            KeyCode::F2 => Some(SourceHostControl::Editor),
            KeyCode::F3 => Some(SourceHostControl::CustomLevels),
            _ => None,
        };
    }
    if screen == Screen::Pause {
        return match key {
            KeyCode::F1 if game.is_some_and(|game| game.player.health > 0.0 && game.is_level()) => {
                Some(SourceHostControl::Suicide)
            }
            KeyCode::F10 => Some(SourceHostControl::Quit),
            _ => None,
        };
    }
    if screen == Screen::Playing && game.is_some_and(|game| game.world.name == "rTitle") {
        return match key {
            KeyCode::F2 => Some(SourceHostControl::Editor),
            KeyCode::F3 => Some(SourceHostControl::CustomLevels),
            _ => None,
        };
    }
    None
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SourcePausedControl {
    Blocked,
    Suicide,
    Quit,
    Resume,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PauseMenuAction {
    Resume,
    Settings,
    Editor,
    Title,
    Cheats,
}

fn cheats_return_screen(from: Screen) -> Screen {
    match from {
        Screen::Playing | Screen::Pause => from,
        _ => Screen::Pause,
    }
}

fn pause_menu_action(
    selection: usize,
    editor_play: bool,
    game: Option<&mut Game>,
) -> PauseMenuAction {
    match selection {
        0 => PauseMenuAction::Resume,
        1 => PauseMenuAction::Settings,
        2 if editor_play => PauseMenuAction::Editor,
        2 => {
            if let Some(game) = game {
                game.flags.insert("reset_run_on_hub".into());
            }
            PauseMenuAction::Title
        }
        3 if editor_play => PauseMenuAction::Title,
        _ => PauseMenuAction::Cheats,
    }
}

// Focus return must not discard a fresh ModifiersChanged event. Winit's web
// focus callback does not resend modifiers; blur clears them separately.
fn clear_control_on_focus_loss(control: &mut bool, focused: bool) {
    if !focused {
        *control = false;
    }
}

fn clear_control_for_browser_lifecycle_suspension(control: &mut bool) {
    clear_control_on_focus_loss(control, false);
}

// oScreen Begin Step permits Start to pause a living, active Player even
// while its exit sprite is animating. Only Animation End removes that Player
// and enters the later cinematic room; active=false is its gameplay variable.
fn ending_uses_cinematic_controls(game: &Game) -> bool {
    let living_exit = game.ending.as_ref().is_some_and(|ending| {
        ending.stage == spelunky_core::ending::EndingStage::Exit
            && game.player.engine_active
            && game.player.state != spelunky_core::PlayerState::Dead
            && game.player.is_exiting()
    });
    game.state == RunState::Ending && !living_exit
}

fn configured_pause_key(
    bindings: &std::collections::BTreeMap<String, String>,
    key: KeyCode,
) -> bool {
    key == KeyCode::Escape
        || bindings.get("pause").is_some_and(|keys| {
            keys.split(',')
                .any(|name| name.trim() == format!("{key:?}"))
        })
}

fn configured_gameplay_binding(
    input: &InputState,
    bindings: &std::collections::BTreeMap<String, String>,
    key: KeyCode,
) -> bool {
    [
        "left", "right", "up", "down", "run", "jump", "attack", "bomb", "rope", "flare", "cycle",
        "pay",
    ]
    .into_iter()
    .any(|action| input.action_key(action, key))
        || configured_pause_key(bindings, key)
}

fn queue_paused_host_key(screen: Screen, key: KeyCode, pending: &mut Vec<KeyCode>) -> bool {
    if screen == Screen::Pause && matches!(key, KeyCode::F1 | KeyCode::F10) {
        pending.push(key);
        true
    } else {
        false
    }
}

fn queue_paused_cheats_key(screen: Screen, pending: &mut Vec<PausePortAction>) -> bool {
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

fn queue_paused_menu_key(screen: Screen, key: KeyCode, pending: &mut Vec<PausePortAction>) -> bool {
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

fn take_ready_paused_host_keys(
    screen: Screen,
    input: &InputState,
    controller_step: &SourceControllerStep,
    keyboard_start_pending: bool,
    pending: &mut Vec<KeyCode>,
) -> Vec<KeyCode> {
    if screen != Screen::Pause {
        pending.clear();
        return Vec::new();
    }
    if pause_source_control_pending(input, controller_step, keyboard_start_pending) {
        return Vec::new();
    }
    std::mem::take(pending)
}

fn take_ready_paused_port_actions(
    screen: Screen,
    input: &InputState,
    controller_step: &SourceControllerStep,
    keyboard_start_pending: bool,
    pending: &mut Vec<PausePortAction>,
) -> Vec<PausePortAction> {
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
fn source_pause_control_precedes_hardcoded_key(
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

fn suppress_pause_menu_screen_transition_edges(
    buttons: &mut Vec<UiButton>,
    input: &InputState,
    controller_step: &SourceControllerStep,
    keyboard_start_pending: bool,
) {
    let keyboard_edges = input.pending_keyboard_source_edges();
    let controller_edges = input.pending_source_tick_controller_edges();
    let source_control_pending = keyboard_start_pending
        || controller_step.has_pending_pause_action()
        || keyboard_edges.bomb_pressed
        || keyboard_edges.rope_pressed
        || controller_edges.bomb_pressed
        || controller_edges.rope_pressed
        || controller_edges.start_pressed;

    if source_control_pending {
        // Classic resolves its pause Begin Step actions before the host's
        // additional menu. Confirm/Cancel can leave Pause and clear the source
        // edge, so defer those edges until the source control gets its tick.
        buttons.retain(|button| !matches!(button, UiButton::Confirm | UiButton::Cancel));
    }
}

fn source_keyboard_pause_requested(
    game: Option<&Game>,
    key: KeyCode,
    bindings: &std::collections::BTreeMap<String, String>,
) -> bool {
    configured_pause_key(bindings, key)
        && game
            .is_none_or(|game| spelunky_core::opening::source_pause_allowed(game.opening.as_ref()))
}

fn take_playing_pause_request(input: &spelunky_core::InputFrame, pending: &mut bool) -> bool {
    let start = std::mem::take(pending);
    start && !input.bomb_pressed && !input.rope_pressed
}

fn source_controller_pause_requested(game: Option<&Game>, button: UiButton) -> bool {
    button == UiButton::Pause
        && game
            .is_none_or(|game| spelunky_core::opening::source_pause_allowed(game.opening.as_ref()))
}

fn source_confirm_key(screen: Screen, input: &InputState, key: KeyCode) -> KeyCode {
    // oTitle/oEnd* accept checkAttackPressed() as well as Enter/Escape.
    if matches!(screen, Screen::Title | Screen::Finished) && input.action_key("attack", key) {
        KeyCode::Enter
    } else {
        key
    }
}

fn source_menu_attack_binding(screen: Screen, input: &InputState, key: KeyCode) -> bool {
    // The port's F4 fullscreen and F7 profiler shortcuts must yield to the
    // source Attack action where the title and end menus use it as confirm.
    matches!(screen, Screen::Title | Screen::Finished) && input.action_key("attack", key)
}

fn menu_confirm_requested(screen: Screen, key: KeyCode) -> bool {
    // The port title menu fronts Classic's title room. Direct selection
    // confirmation is Enter; Attack/Start map to Enter before this point.
    // Escape's separate authored route is handled by `title_menu_action`.
    if screen == Screen::Title {
        key == KeyCode::Enter
    } else if screen == Screen::Finished {
        // The Classic end screens accept Enter, Escape, Attack and Start.
        // Escape is routed separately; jump keys do not confirm here.
        key == KeyCode::Enter
    } else if screen == Screen::Pause {
        // Keep gameplay Jump aliases from selecting Resume/Title in the
        // port's pause menu. Classic uses Start/Escape to resume there.
        key == KeyCode::Enter
    } else {
        matches!(key, KeyCode::Enter | KeyCode::Space | KeyCode::KeyZ)
    }
}
fn menu_escape_routes_back(screen: Screen) -> bool {
    screen != Screen::Title
}
fn source_paused_control(
    game: Option<&Game>,
    input: &spelunky_core::InputFrame,
    start: bool,
) -> Option<SourcePausedControl> {
    if input.bomb_pressed {
        Some(
            if game.is_some_and(|game| game.player.health > 0.0 && game.is_level()) {
                SourcePausedControl::Suicide
            } else {
                SourcePausedControl::Blocked
            },
        )
    } else if input.rope_pressed {
        Some(SourcePausedControl::Quit)
    } else if start {
        Some(SourcePausedControl::Resume)
    } else {
        None
    }
}
fn source_pause_summary(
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
fn apply_source_pause_suicide(game: &mut Game) -> bool {
    game.player.vel = spelunky_core::Vec2::new(if game.player.facing < 0 { -3. } else { 3. }, -6.);
    game.player.health = -99.0;
    let stop_music = !game.player.equipment.contains("Ankh");
    if stop_music {
        game.flags.insert("source_music_stopped".into());
    }
    stop_music
}
fn apply_source_suicide(game: &mut Game) {
    game.player.vel = spelunky_core::Vec2::new(if game.player.facing < 0 { -3. } else { 3. }, -6.);
    game.player.health = -99.0;
    game.flags.insert("source_music_stopped".into());
}
fn source_music_input_active(screen: Screen, game: Option<&Game>) -> bool {
    matches!(
        screen,
        Screen::Playing
            | Screen::Finished
            | Screen::Title
            | Screen::Records
            | Screen::Stats
            | Screen::Donation
    ) && game.is_some_and(spelunky_core::music::has_active_game)
}
fn take_source_music(game: &mut Game, session: &mut SourceMusicState) -> Vec<SourceMusicCommand> {
    let commands = game.source_music.take_commands();
    *session = game.source_music.session_state();
    commands
}
fn mark_source_custom_level_entry(game: &mut Game) {
    game.flags.remove("editor_test");
    game.flags.remove("custom");
    game.flags.remove("custom_level");
    game.flags.retain(|flag| !flag.starts_with("custom_level:"));
    // Classic's oTitle F3 handler resets the selector context before it enters
    // rLoadLevel. The host keeps rTitle's Game alive behind Screen::Custom,
    // so preserve that source global explicitly.
    game.data.insert("currLevel".into(), 1.0);
    game.flags.insert("source_music_stopped".into());
    game.flags.insert("source_load_level_menu".into());
}
fn supported_source_frequency(hz: i64) -> Result<u32, i64> {
    u32::try_from(hz).ok().filter(|hz| *hz > 0).ok_or(hz)
}
fn consume_source_music(audio: &mut Audio, session: &mut SourceMusicState, game: &mut Game) {
    for command in take_source_music(game, session) {
        match command {
            SourceMusicCommand::Play {
                name,
                looping,
                if_idle,
            } => audio.source_music(&name, looping, if_idle),
            SourceMusicCommand::StopAll => audio.stop_all_music(),
            SourceMusicCommand::Frequency { name, hz } => {
                // Raw signed intent remains in session.frequencies. Unsupported
                // requests retain the last valid backend rate; no clamp/wrap.
                if let Ok(hz) = supported_source_frequency(hz) {
                    audio.set_source_music_frequency(&name, hz);
                }
            }
        }
    }
}
fn resume_room_music(game: &mut Game) {
    game.flags.remove("source_music_stopped");
}
fn prepare_source_selector_return(game: &mut Game) -> bool {
    if !game.flags.remove("source_load_level_menu") {
        return false;
    }
    game.flags.retain(|flag| !flag.starts_with("title_start:"));
    game.flags.insert("title_start:2".into());
    resume_room_music(game);
    true
}
#[cfg(test)]
fn stop_music_immediately(game: &Game, music: &str) -> bool {
    music.is_empty()
        && (game.state == RunState::Dead
            || game.ending.is_some()
            || game.opening.is_some()
            || game.flags.contains("hub")
            || game.flags.contains("source_music_stopped"))
}
/// Source Room Create starts level music before the destination's first Step.
/// Reset here too, because host polling can start a stored resource before the
/// core's first-tick reset event is dispatched.
#[cfg(test)]
fn initial_level_music_frequency(game: &Game, music: &str) -> Option<u32> {
    (game.is_level()
        && game.level_tick == 0
        && game.opening.is_none()
        && game.ending.is_none()
        && !music.is_empty())
    .then_some(44_100)
}
#[cfg(test)]
fn game_music_request(game: &Game) -> (&'static str, bool) {
    (
        game_music(game),
        game.ending
            .as_ref()
            .is_none_or(|ending| ending.music_looping),
    )
}
#[cfg(test)]
fn game_music(game: &Game) -> &'static str {
    if let Some(ending) = &game.ending {
        return match ending.music.as_str() {
            "musVictory" => "victory",
            "musCredits" => "credits",
            "musTitle" => "title",
            "musBoss" => "boss",
            _ => "",
        };
    }
    if let Some(opening) = &game.opening {
        return if opening.kind == spelunky_core::opening::OpeningKind::Title && opening.can_pause {
            "title"
        } else {
            ""
        };
    }
    if game.flags.contains("source_music_stopped") {
        return "";
    }
    if game.flags.contains("hub") {
        return if game.flags.contains("hub_title") {
            "title"
        } else if ["hub_sun", "hub_moon", "hub_stars"]
            .iter()
            .any(|flag| game.flags.contains(*flag))
            && game.level_tick >= 100
            && game.state != RunState::Dead
        {
            "boss"
        } else {
            ""
        };
    }
    if game.state == RunState::Dead {
        ""
    } else if game.state == RunState::Won {
        "victory"
    } else if game.flags.contains("custom") || game.flags.contains("custom_level") {
        // rLoadLevel's selected music does not change campaign area rules.
        // startMusic recognizes these four codes; all other values use Cave.
        match game.data.get("custom_music").copied() {
            Some(1.) => "lush",
            Some(2.) => "ice",
            Some(3.) => "temple",
            Some(4.) if game.player.data.get("active") == Some(&0.0) => "",
            Some(4.) => "boss",
            _ => "cave",
        }
    } else {
        match game.world.area {
            Area::Mines => "cave",
            Area::Jungle => "lush",
            Area::Ice => "ice",
            Area::Temple => "temple",
            // startMusic waits for Olmec Alarm 5 to restore player control.
            Area::Boss if game.player.data.get("active") == Some(&0.0) => "",
            Area::Boss => "boss",
        }
    }
}
fn hydrate_run(game: &mut Game, data: &crate::storage::SaveData) {
    game.lifetime_stats = data.lifetime_stats.clone();
    donation_ui::hydrate(game, &data.tunnel_remaining);
    game.flags.extend(
        data.unlocks
            .iter()
            .filter(|flag| persistent_flag(flag))
            .cloned(),
    );
    if data.first_time {
        game.flags.insert("first_time".into());
    }
    let character = spelunky_core::characters::selected(game);
    spelunky_core::characters::apply(game, character);
}
fn tunnel_progress(game: &Game) -> std::collections::BTreeMap<String, u32> {
    let mut progress = donation_ui::progress(game);
    // Store source max+1 markers for every stage; tunnel3 maps to tunnel1 in
    // Classic after tunnel2 has been completed.
    for (stage, maximum) in [(1, 100_000), (2, 200_000), (3, 300_000)] {
        let key = format!("tunnel{stage}_remaining");
        if game.data.get(&key) == Some(&f64::from(maximum + 1)) {
            progress.insert(key, maximum + 1);
        }
    }
    progress
}
#[derive(Default)]
struct TunnelSessionState {
    progress: std::collections::BTreeMap<String, u32>,
    shortcuts: std::collections::BTreeSet<String>,
}
fn tunnel_session_state(game: &Game) -> TunnelSessionState {
    TunnelSessionState {
        progress: tunnel_progress(game),
        shortcuts: game
            .flags
            .iter()
            .filter(|flag| flag.starts_with("shortcut_"))
            .cloned()
            .collect(),
    }
}
fn carry_tunnel_session_state(session: TunnelSessionState, next: &mut Game) {
    for (key, value) in session.progress {
        next.data.insert(key, f64::from(value));
    }
    next.flags.extend(session.shortcuts);
}
fn hydrate_run_with_session(
    game: &mut Game,
    data: &crate::storage::SaveData,
    session: Option<TunnelSessionState>,
) {
    hydrate_run(game, data);
    if let Some(session) = session {
        carry_tunnel_session_state(session, game);
    }
}
fn new_shortcut_game(
    seed: u32,
    rules: spelunky_core::RulesPreset,
    music: SourceMusicState,
    graphics_high: bool,
    save: &crate::storage::SaveData,
    session: Option<TunnelSessionState>,
    level: u32,
) -> Game {
    // The title shortcut menu stands in for the authored xSHORTCUT exits.
    // Enter the selected destination from a clean source shell so level 1
    // cannot consume generation RNG or publish run history first.
    let mut game = Game::shell_with_music(seed, rules, music);
    game.set_graphics_high(graphics_high);
    hydrate_run_with_session(&mut game, save, session);
    game.start_from_title_shortcut(level);
    game
}
fn editor_preview_context(game: &Game) -> spelunky_core::editor::preview::PreviewContext {
    spelunky_core::editor::preview::PreviewContext {
        city_of_gold: game.flags.contains("city_of_gold") || game.flags.contains("cityOfGold"),
        treasure_vision: game.player.has("Spectacles") || game.player.has("UdjatEye"),
    }
}

fn fresh_editor_for_game(game: Option<&Game>) -> EditorUi {
    let context = game.map(editor_preview_context).unwrap_or_default();
    let rng = game
        .map(|game| game.rng.clone())
        .unwrap_or_else(|| spelunky_core::Rng::new_canonical(0));
    EditorUi::with_source_rng(context, rng)
}

fn editor_palette_progress(
    unlocks: &std::collections::BTreeSet<String>,
) -> spelunky_core::editor::EditorPaletteProgress {
    spelunky_core::editor::EditorPaletteProgress::from_shortcuts(
        unlocks.contains("shortcut_5"),
        unlocks.contains("shortcut_9"),
        unlocks.contains("shortcut_13"),
    )
}

fn effective_shortcut_unlocks(
    unlocks: &std::collections::BTreeSet<String>,
    game: Option<&Game>,
) -> std::collections::BTreeSet<String> {
    let mut current = unlocks.clone();
    if let Some(game) = game {
        current.extend(
            game.flags
                .iter()
                .filter(|flag| flag.starts_with("shortcut_"))
                .cloned(),
        );
    }
    current
}

fn editor_palette_progress_for_game(
    unlocks: &std::collections::BTreeSet<String>,
    game: Option<&Game>,
) -> spelunky_core::editor::EditorPaletteProgress {
    editor_palette_progress(&effective_shortcut_unlocks(unlocks, game))
}

fn complete_editor_save(
    editor: &mut EditorUi,
    name: &str,
    result: Result<(), String>,
) -> EditorCommand {
    match result {
        Ok(()) => {
            editor.message(format!("SAVED {name}"));
            editor.saved()
        }
        Err(error) => {
            editor.message(error);
            EditorCommand::None
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn complete_native_editor_save(
    editor: &mut EditorUi,
    name: &str,
    profile_result: Result<(), String>,
) -> EditorCommand {
    match profile_result {
        Ok(()) => complete_editor_save(editor, name, Ok(())),
        Err(error) => {
            // The native `.lvl` file was already written successfully. Classic
            // proceeds with EXIT/NEW after closing that file; profile storage
            // is auxiliary on native and must not strand the editor draft.
            editor.message(format!("SAVED {name}; PROFILE SAVE FAILED: {error}"));
            editor.saved()
        }
    }
}

fn open_editor_level_name(
    editor: &mut EditorUi,
    catalog: &std::collections::BTreeMap<String, String>,
    name: &str,
) {
    // Classic lowercases the entered level name, then appends `.lvl`. Keeping
    // an entered `.lvl` in the key is significant: it refers to `name.lvl.lvl`.
    let name = name.to_ascii_lowercase();
    let key = crate::editor_io::canonical_level_target_key(&name);
    let filename = format!("{name}.lvl");
    if let Some(source) = catalog.get(&key) {
        open_editor_level_contents(editor, &name, source);
        return;
    }

    // The Classic editor keeps its initial blank 40x32 grid when no matching
    // file opens, then enters EDIT under the requested filename.
    let blank = spelunky_core::level::Level::default().to_text();
    match editor.load(&filename, &blank) {
        Ok(()) => editor.message(format!("NEW {}", editor.level_name())),
        Err(error) => {
            editor.message(error);
            editor.begin_open_level_name(name.to_owned());
        }
    }
}

fn open_editor_level_contents(editor: &mut EditorUi, name: &str, source: &str) {
    let filename = format!("{}.lvl", name.to_ascii_lowercase());
    if let Err(error) = editor.load(&filename, source) {
        editor.message(format!("INVALID LEVEL: {error}"));
        editor.begin_open_level_name(name.to_ascii_lowercase());
    }
}

fn prepare_editor_return(game: &mut Game) {
    game.flags.retain(|flag| !flag.starts_with("title_start:"));
    game.flags.insert("title_start:2".into());
}

fn apply_editor_water_check(game: &mut Game, pending: bool) {
    if pending {
        game.flags.insert("check_water".into());
        game.flags.insert("checkWater".into());
        // F5 constructs a fresh World, while Classic carries global.checkWater
        // into oGame's first Step. The core's fluid pass is driven by this bit.
        game.world.fluid_dirty = true;
    }
}

fn capture_lifetime_stats(game: &Game, data: &mut crate::storage::SaveData) -> bool {
    if data.lifetime_stats == game.lifetime_stats {
        return false;
    }
    data.lifetime_stats = game.lifetime_stats.clone();
    true
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SessionExitAction {
    CloseApplication,
    ShowBrowserEndCard,
}
fn session_exit_action(is_browser: bool) -> SessionExitAction {
    if is_browser {
        SessionExitAction::ShowBrowserEndCard
    } else {
        SessionExitAction::CloseApplication
    }
}
fn browser_frame_is_needed(ended: bool, focused: bool, occluded: bool) -> bool {
    !ended && focused && !occluded
}
fn finish_title_credits(
    game: &mut Option<Game>,
    data: &mut crate::storage::SaveData,
    exit_requested: &mut bool,
) {
    if let Some(game) = game.as_ref() {
        capture_lifetime_stats(game, data);
    }
    if let Some(game) = game.as_mut() {
        game.flags.remove("app_exit_requested");
    }
    *exit_requested = true;
}
fn snapshot_exit_stats(game: Option<&Game>, data: &mut crate::storage::SaveData) -> bool {
    game.is_some_and(|game| capture_lifetime_stats(game, data))
}
fn apply_classic_stats_import(
    data: &mut crate::storage::SaveData,
    game: Option<&mut Game>,
    report: &str,
) -> Result<(), String> {
    data.import_classic_stats_report(report)?;
    if let Some(game) = game {
        game.lifetime_stats = data.lifetime_stats.clone();
    }
    Ok(())
}
fn consume_highscores_reset(game: &mut Game, data: &mut crate::storage::SaveData) -> bool {
    if !game.flags.remove("highscores_clear_requested") {
        return false;
    }
    data.records.clear();
    data.challenge_records.clear();
    data.source_highscores = crate::storage::SourceHighscores::default();
    data.unlocks.retain(|flag| {
        !flag.starts_with("unlock_")
            && !flag.starts_with("trophy_")
            && !flag.starts_with("shortcut_")
    });
    data.tunnel_remaining = std::collections::BTreeMap::from([
        ("tunnel1_remaining".into(), 100_001),
        ("tunnel2_remaining".into(), 200_001),
    ]);
    game.flags.retain(|flag| !flag.starts_with("shortcut_"));
    game.data.insert("tunnel1_remaining".into(), 100_001.);
    game.data.insert("tunnel2_remaining".into(), 200_001.);
    game.data.remove("tunnel3_remaining");
    true
}
fn profile_source_highscores(data: &crate::storage::SaveData) -> crate::storage::SourceHighscores {
    let mut highscores = data.source_highscores;
    for record in &data.records {
        highscores.include(record.score, record.kills, record.rescues);
    }
    highscores
}
fn commit_campaign_source_highscores(data: &mut crate::storage::SaveData, record: &Record) {
    data.source_highscores
        .include(record.score, record.kills, record.rescues);
}
fn refresh_profile_score_unlocks(data: &mut crate::storage::SaveData) -> bool {
    let highscores = profile_source_highscores(data);
    let best_time = data
        .records
        .iter()
        .filter(|record| record.won && record.fastest_eligible)
        .map(Record::elapsed_seconds)
        .min()
        .map(|seconds| seconds as f64);
    let previous = data.unlocks.clone();
    data.unlocks.extend(spelunky_core::hub::record_unlocks(
        highscores.money,
        best_time,
        highscores.kills,
        highscores.saves,
    ));
    data.unlocks != previous
}
fn record_improvements(
    record: &Record,
    records: &[Record],
    source_highscores: crate::storage::SourceHighscores,
) -> std::collections::BTreeSet<String> {
    let previous: Vec<_> = records.iter().collect();
    let mut flags = std::collections::BTreeSet::new();
    for (name, current, best) in [
        (
            "new_money",
            record.score,
            source_highscores
                .money
                .max(previous.iter().map(|old| old.score).max().unwrap_or(0)),
        ),
        (
            "new_kills",
            record.kills,
            source_highscores
                .kills
                .max(previous.iter().map(|old| old.kills).max().unwrap_or(0)),
        ),
        (
            "new_saves",
            record.rescues,
            source_highscores
                .saves
                .max(previous.iter().map(|old| old.rescues).max().unwrap_or(0)),
        ),
    ] {
        if current > best {
            flags.insert(name.into());
        }
    }
    let best_time = previous
        .iter()
        .filter(|old| old.won && old.fastest_eligible)
        .map(|old| old.elapsed_seconds())
        .min()
        .unwrap_or(0);
    if record.won
        && record.fastest_eligible
        && (best_time == 0 || record.elapsed_seconds() < best_time)
    {
        flags.insert("new_time".into());
    }
    flags
}
fn consume_onboarding(game: &mut Game, data: &mut crate::storage::SaveData) {
    if game.flags.remove("onboarding_consumed") {
        data.first_time = false;
    }
}
fn source_elapsed_ms(game: &Game) -> u64 {
    game.source_elapsed_ms()
}

fn controller_menu_key(screen: Screen, button: UiButton, capturing: bool) -> Option<KeyCode> {
    if capturing {
        return None;
    }
    if matches!(screen, Screen::Title | Screen::Finished) && button == UiButton::Pause {
        // Classic's title and end-screen Steps treat Start as activation.
        // Confirm the selected row instead of interpreting Start as back.
        return Some(KeyCode::Enter);
    }
    if screen == Screen::Title && button == UiButton::Cancel {
        // Classic's title Step polls Attack and Start; it has no East/Cancel
        // action. Do not turn that button into a menu confirmation.
        return None;
    }
    if screen == Screen::Pause && button == UiButton::Cancel {
        // The Classic paused controller handler has no East/Cancel action.
        // Resume is bound to Start/Pause, so Jump must not dismiss the menu.
        return None;
    }
    if screen == Screen::Custom && button == UiButton::Pause {
        // Classic's custom-level load button accepts both Start and Attack.
        return Some(KeyCode::Enter);
    }
    if screen == Screen::Editor && button == UiButton::Confirm {
        // Classic starts its editor test level from checkAttackPressed().
        return Some(KeyCode::F5);
    }
    Some(match button {
        UiButton::Up => KeyCode::ArrowUp,
        UiButton::Down => KeyCode::ArrowDown,
        UiButton::Left => KeyCode::ArrowLeft,
        UiButton::Right => KeyCode::ArrowRight,
        UiButton::Confirm => KeyCode::Enter,
        UiButton::Cancel | UiButton::Pause => KeyCode::Escape,
    })
}

fn source_editor_key(
    input: &InputState,
    editor: &EditorUi,
    key: KeyCode,
    _control: bool,
    cursor: [f32; 2],
) -> KeyCode {
    if editor.can_playtest_action()
        && source_editor_pointer_in_view(cursor)
        && input.action_key("attack", key)
    {
        // Classic's editor Step checks the configured Attack edge.
        KeyCode::F5
    } else {
        key
    }
}

fn source_editor_attack_key(
    input: &InputState,
    editor: &EditorUi,
    key: KeyCode,
    cursor: [f32; 2],
) -> bool {
    editor.can_playtest_action()
        && source_editor_pointer_in_view(cursor)
        && input.action_key("attack", key)
}

fn source_editor_key_event(
    editor: &mut EditorUi,
    key: KeyCode,
    text_value: Option<&str>,
) -> EditorCommand {
    match key {
        // These Classic key events have direct editor effects. Other keys
        // reach the configured Attack check without invoking a port shortcut.
        KeyCode::KeyA
        | KeyCode::KeyE
        | KeyCode::KeyN
        | KeyCode::KeyS
        | KeyCode::KeyY
        | KeyCode::Digit1
        | KeyCode::Digit2
        | KeyCode::Digit3
        | KeyCode::Digit4
        | KeyCode::Escape => editor.key(key, text_value, false),
        _ => EditorCommand::None,
    }
}

fn source_editor_key_before_port_shortcut(
    input: &InputState,
    editor: &EditorUi,
    key: KeyCode,
    control: bool,
    cursor: [f32; 2],
) -> KeyCode {
    if matches!(key, KeyCode::KeyN | KeyCode::KeyM | KeyCode::KeyL)
        && !control
        && editor.can_playtest_action()
        && source_editor_pointer_in_view(cursor)
        && input.action_key("attack", key)
    {
        // These port-only shortcuts correspond to no-op Classic editor key
        // events in EDIT, so the configured Attack check wins before them.
        KeyCode::F5
    } else {
        key
    }
}

fn source_editor_pointer_in_view(cursor: [f32; 2]) -> bool {
    // The inverse viewport projection stores coordinates as f32. Ignore one
    // logical-view ULP at its edges so an exact physical boundary cannot round
    // a few millionths into the source's strict interior test.
    const EDGE_EPSILON: f32 = f32::EPSILON * 320.0;
    cursor[0] > EDGE_EPSILON
        && cursor[0] < 320.0 - EDGE_EPSILON
        && cursor[1] > EDGE_EPSILON
        && cursor[1] < 240.0 - EDGE_EPSILON
}

fn source_editor_controller_edge_allowed(button: UiButton, cursor: [f32; 2]) -> bool {
    button != UiButton::Confirm || source_editor_pointer_in_view(cursor)
}

fn settings_controller_frame<B: Copy + Into<crate::controller::Binding>>(
    ui: &mut SettingsUi,
    settings: &mut crate::storage::Settings,
    physical: &[B],
    menu: &mut Vec<UiButton>,
) -> bool {
    let capture = ui.awaiting_controller_binding();
    let awaiting = ui.awaiting_binding();
    let mut changed = false;
    if capture {
        for &binding in physical {
            if ui.controller(binding, settings) == SettingsCommand::Changed {
                changed = true;
                break;
            }
        }
    }
    // Controller navigation never masquerades as physical keyboard input.
    // Suppress the completing capture too, even after the wizard closes.
    if awaiting {
        menu.clear();
    }
    if ui.take_controller_menu_edge_suppression() {
        menu.clear();
    }
    changed
}

fn donation_controller_cancel_requested(edge_pending: bool, input: &InputState) -> bool {
    edge_pending && input.controller_ui_held(UiButton::Cancel)
}

fn settings_browser_direction_frame(
    ui: &mut SettingsUi,
    settings: &mut crate::storage::Settings,
    controls: &[crate::controller::BrowserGamepadControl],
    menu: &mut Vec<UiButton>,
) -> bool {
    let capture = ui.awaiting_direction_binding();
    let mut changed = false;
    if capture {
        for &control in controls {
            if ui.controller_direction(control, settings) == SettingsCommand::Changed {
                changed = true;
                break;
            }
        }
    }
    if capture || ui.awaiting_binding() {
        menu.clear();
    }
    changed
}

fn apply_cinematic_start(input: &mut spelunky_core::InputFrame, pending: &mut bool) {
    input.start_pressed |= std::mem::take(pending);
}
fn apply_credits_keyboard_skip(input: &mut spelunky_core::InputFrame, pending: &mut bool) {
    input.credits_keyboard_skip_pressed |= std::mem::take(pending);
}
fn source_start_key(key: KeyCode, allow_enter: bool) -> bool {
    key == KeyCode::Escape || (allow_enter && key == KeyCode::Enter)
}
fn source_ending_start_key(key: KeyCode, game: &Game) -> bool {
    let allow_enter = !game
        .ending
        .as_ref()
        .is_some_and(|ending| ending.stage == spelunky_core::ending::EndingStage::Transition);
    source_start_key(key, allow_enter)
}
fn source_credits_skip_key(key: KeyCode) -> bool {
    matches!(key, KeyCode::Enter | KeyCode::Escape)
}
fn source_game_over_hint(game: &Game, editor_play: bool, attack: &str) -> String {
    let destination = if editor_play || game.flags.contains("editor_test") {
        "TO EDIT LEVEL."
    } else if game.flags.contains("custom") {
        "TO LOAD ANOTHER LEVEL."
    } else {
        "FOR HIGH SCORES."
    };
    format!("PRESS {attack} {destination}")
}

fn source_game_over_hint_for_input(game: &Game, editor_play: bool, input: &InputState) -> String {
    source_game_over_hint(game, editor_play, &input.source_action_label("attack"))
}

fn campaign_record(game: &Game) -> Option<Record> {
    if ["custom", "hub", "cheats_used", "scores_disabled"]
        .iter()
        .any(|flag| game.flags.contains(*flag))
    {
        return None;
    }
    let won = game.ending.as_ref().is_some_and(|ending| {
        ending.kind == spelunky_core::ending::EndingKind::Campaign && ending.record_ready
    });
    if game.state != RunState::Dead && !won {
        return None;
    }
    let source_stats = game.death_stats_snapshot;
    let (score, kills, rescues) = source_stats.map_or_else(
        || {
            (
                game.player.money,
                game.data.get("kills").copied().unwrap_or(0.).max(0.) as u32,
                game.data.get("damsels").copied().unwrap_or(0.).max(0.) as u32,
            )
        },
        |snapshot| (snapshot.money, snapshot.kills, snapshot.saves),
    );
    Some(Record {
        seed: game.seed,
        rng_algorithm: game.rng.algorithm(),
        simulation_version: game.simulation_version(),
        rules: game.rules,
        score,
        level: game
            .ending
            .as_ref()
            .map(|ending| ending.completed_level)
            .unwrap_or(game.world.level),
        ticks: game.tick,
        elapsed_ms: Some(source_elapsed_ms(game)),
        fastest_eligible: !game
            .ending
            .as_ref()
            .map(|ending| ending.shortcut_used)
            .unwrap_or_else(|| game.flags.contains("used_shortcut")),
        won,
        kills,
        rescues,
    })
}

fn retry_hub(game: &Game) -> spelunky_core::hub::HubKind {
    use spelunky_core::hub::HubKind;
    if game.flags.contains("hub_sun") {
        HubKind::Sun
    } else if game.flags.contains("hub_moon") {
        HubKind::Moon
    } else if game.flags.contains("hub_stars") {
        HubKind::Stars
    } else if game.flags.contains("hub_scores") {
        HubKind::Scores
    } else {
        HubKind::Title
    }
}

fn prepare_challenge_scores(game: &mut Game) {
    let start = match retry_hub(game) {
        spelunky_core::hub::HubKind::Sun => 1,
        spelunky_core::hub::HubKind::Moon => 2,
        spelunky_core::hub::HubKind::Stars => 3,
        _ => 0,
    };
    game.flags.retain(|flag| !flag.starts_with("scores_start:"));
    game.flags.insert(format!("scores_start:{start}"));
}

fn runtime_level(level: &spelunky_core::level::Level) -> spelunky_core::level::Level {
    // Keep raw `leadsTo` text: Classic compares it case-sensitively with
    // `global.prevCustomLevel` when choosing the return entrance. Resolve the
    // destination through the canonical catalog key only after that lookup.
    level.clone()
}
/// Start custom play from a clean engine state; Classic loads the authored
/// room directly and never generates a campaign room first.
fn new_custom_game(
    seed: u32,
    rules: spelunky_core::RulesPreset,
    session: &SourceMusicState,
    graphics_high: bool,
) -> Game {
    let mut game = Game::shell_with_music(seed, rules, session.session_state());
    game.set_graphics_high(graphics_high);
    game
}
fn load_custom(game: &mut Game, level: &spelunky_core::level::Level, name: &str, previous: &str) {
    game.load_custom(&runtime_level(level), &runtime_level_name(name), previous);
    set_custom_previous_level(game, &runtime_level_name(name).to_ascii_uppercase());
}
fn load_custom_catalog(
    game: &mut Game,
    level: &spelunky_core::level::Level,
    name: &str,
    previous: &str,
) {
    game.load_custom(
        &runtime_level(level),
        &runtime_custom_level_name(name),
        previous,
    );
    // The Classic level selector uppercases the selected filename stem. Keep
    // an embedded `.lvl` in names such as `room.lvl` (`room.lvl.lvl` on disk),
    // because linked rooms compare this value verbatim when selecting the
    // return entrance.
    set_custom_previous_level(game, &runtime_custom_level_name(name).to_ascii_uppercase());
}
fn continue_custom(
    game: &mut Game,
    level: &spelunky_core::level::Level,
    name: &str,
    previous: &str,
) {
    game.continue_custom(&runtime_level(level), &runtime_level_name(name), previous);
    set_custom_previous_level(game, name);
}
fn continue_custom_target(
    game: &mut Game,
    level: &spelunky_core::level::Level,
    name: &str,
    previous: &str,
) {
    game.continue_custom(
        &runtime_level(level),
        &runtime_custom_level_name(name),
        previous,
    );
    // Linked loads use the authored target's original spelling verbatim.
    set_custom_previous_level(game, name);
}
fn set_custom_previous_level(game: &mut Game, name: &str) {
    const PREFIX: &str = "custom_previous_level:";
    game.flags.retain(|flag| !flag.starts_with(PREFIX));
    game.flags.insert(format!("{PREFIX}{name}"));
}
/// Resolve a continuation from the current native directory, while retaining
/// imported levels when no native file has shadowed that key.
#[cfg(not(target_arch = "wasm32"))]
fn refresh_native_custom_target(
    directory: &std::path::Path,
    target: &str,
    paths: &mut std::collections::BTreeMap<String, std::path::PathBuf>,
    levels: &mut std::collections::BTreeMap<String, String>,
    unreadable: &mut std::collections::BTreeSet<String>,
) -> Result<(), String> {
    let key = crate::editor_io::canonical_level_target_key(target);
    let resolved = match crate::editor_io::resolve_native_level_target(directory, target) {
        Ok(resolved) => resolved,
        Err(error) => {
            // Never continue with stale native room contents when the index
            // cannot establish whether the previously indexed file exists.
            if paths.contains_key(&key) {
                levels.remove(&key);
                unreadable.insert(key.clone());
            }
            return Err(error);
        }
    };
    if let Some(path) = resolved {
        paths.insert(key.clone(), path.clone());
        match crate::editor_io::read_native_level_contents(&path) {
            Ok(contents) => {
                levels.insert(key.clone(), contents);
                unreadable.remove(&key);
            }
            Err(_) => {
                levels.remove(&key);
                unreadable.insert(key.clone());
            }
        }
    } else if paths.remove(&key).is_some() {
        levels.remove(&key);
        unreadable.insert(key);
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
enum CustomExit {
    Editor,
    Finished,
    Continued,
    Invalid { target: String, reason: String },
}
fn custom_exit(
    game: &mut Game,
    levels: &std::collections::BTreeMap<String, String>,
    editor_play: bool,
) -> CustomExit {
    // Source oPlayer1 Animation end returns testLevel sessions directly to
    // the editor before ordinary custom-room linking and transition rewards.
    if editor_play {
        return CustomExit::Editor;
    }
    let target = game
        .flags
        .iter()
        .find_map(|flag| flag.strip_prefix("custom_level:"))
        .or_else(|| {
            game.flags
                .iter()
                .find_map(|flag| flag.strip_prefix("default_next_custom:"))
        })
        .unwrap_or("")
        .to_owned();
    if target.is_empty() || !crate::editor_io::valid_level_target_path(&target) {
        game.finish_custom_transition();
        spelunky_core::ending::begin_custom(game);
        return CustomExit::Finished;
    }
    let Some(source) = custom_level_source(levels, &target) else {
        // Source scrLoadLevel treats a missing continuation as the end of an
        // active adventure. Initial imports still report missing/invalid files.
        game.finish_custom_transition();
        spelunky_core::ending::begin_custom(game);
        return CustomExit::Finished;
    };
    let level = match spelunky_core::level::Level::parse_for_linked_load(source) {
        Ok(level) => level,
        Err(reason) => return CustomExit::Invalid { target, reason },
    };
    let previous = game
        .flags
        .iter()
        .find_map(|flag| flag.strip_prefix("custom_previous_level:"))
        .map(str::to_owned)
        .or_else(|| {
            game.ending
                .as_ref()
                .filter(|ending| ending.kind == spelunky_core::ending::EndingKind::Transition)
                .map(|ending| ending.completed_name.clone())
        })
        .unwrap_or_else(|| game.world.name.clone());
    continue_custom_target(game, &level, &target, &previous);
    CustomExit::Continued
}
fn capture_challenge_records(
    game: &Game,
    records: &mut std::collections::BTreeMap<String, u32>,
) -> bool {
    let mut changed = false;
    if game.flags.contains("hub")
        && game.flags.contains("hub_challenge_finished")
        && !game.flags.contains("scores_disabled")
        && !game.flags.contains("cheats_used")
    {
        for key in ["mini1", "mini2", "mini3"] {
            if let Some(value) = game.data.get(key).filter(|value| value.is_finite()) {
                let score = value.clamp(0., 99.) as u32;
                match records.get_mut(key) {
                    Some(best) if score > *best => {
                        *best = score;
                        changed = true;
                    }
                    Some(_) => {}
                    None => {
                        records.insert(key.into(), score);
                        changed = true;
                    }
                }
            }
        }
    }
    changed
}
fn commit_source_highscore_update(game: &mut Game, data: &mut crate::storage::SaveData) -> bool {
    if !game.flags.remove("source_highscore_update_pending")
        || game.flags.contains("scores_disabled")
        || game.flags.contains("cheats_used")
    {
        return false;
    }

    let previous = profile_source_highscores(data);
    let lethal_stats = (game.state == RunState::Dead)
        .then_some(game.death_stats_snapshot)
        .flatten();
    let (money, kills, saves) = lethal_stats.map_or_else(
        || {
            (
                game.player.money,
                game.data.get("kills").copied().unwrap_or(0.).max(0.) as u32,
                game.data.get("damsels").copied().unwrap_or(0.).max(0.) as u32,
            )
        },
        |snapshot| (snapshot.money, snapshot.kills, snapshot.saves),
    );
    if money > previous.money {
        game.flags.insert("new_money".into());
    }
    if kills > previous.kills {
        game.flags.insert("new_kills".into());
    }
    if saves > previous.saves {
        game.flags.insert("new_saves".into());
    }

    let old_highscores = data.source_highscores;
    data.source_highscores.include(money, kills, saves);
    let mut changed = data.source_highscores != old_highscores;
    changed |= capture_challenge_records(game, &mut data.challenge_records);
    changed |= refresh_profile_score_unlocks(data);

    let old_tunnels = data.tunnel_remaining.clone();
    data.tunnel_remaining.extend(tunnel_progress(game));
    changed |= data.tunnel_remaining != old_tunnels;

    let old_unlocks = data.unlocks.clone();
    data.unlocks.extend(
        game.flags
            .iter()
            .filter(|flag| flag.starts_with("shortcut_"))
            .cloned(),
    );
    changed |= data.unlocks != old_unlocks;

    for (key, value) in [
        ("best_money", previous.money.max(money)),
        ("best_kills", previous.kills.max(kills)),
        ("best_saves", previous.saves.max(saves)),
    ] {
        game.data.insert(key.into(), f64::from(value));
    }
    changed
}
fn persistent_flag(value: &str) -> bool {
    value.starts_with("shortcut_")
        || value.starts_with("unlock_")
        || value.starts_with("character_")
        || value.starts_with("trophy_")
}
fn capture_live_persistent_unlocks(game: &Game, data: &mut crate::storage::SaveData) -> bool {
    if game.flags.contains("cheats_used") {
        return false;
    }
    let previous = data.unlocks.clone();
    data.unlocks.extend(
        game.flags
            .iter()
            .filter(|flag| persistent_flag(flag) && !flag.starts_with("shortcut_"))
            .cloned(),
    );
    data.unlocks != previous
}
fn truncate(value: &str, max: usize) -> String {
    value.chars().take(max).collect()
}
fn wrap_message(value: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in value.split('\n') {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
                lines.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            for letter in word.chars() {
                if line.chars().count() == width {
                    lines.push(std::mem::take(&mut line));
                }
                line.push(letter);
            }
        }
        lines.push(line);
    }
    if lines.len() > 22 {
        lines.truncate(22);
        lines[21] = "...".into();
    }
    lines
}
fn level_name(value: &str) -> String {
    crate::editor_io::canonical_level_key(value)
}
fn editor_level_key(value: &str) -> Result<String, String> {
    let filename = crate::editor_io::relative_level_filename(value)?;
    Ok(crate::editor_io::canonical_level_path_key(&filename))
}
fn canonical_imported_level_sources(
    files: Vec<(String, String)>,
) -> Result<std::collections::BTreeMap<String, String>, String> {
    let mut levels = std::collections::BTreeMap::new();
    for (path, contents) in files {
        let key = crate::editor_io::imported_level_key(&path)
            .map_err(|error| format!("INVALID LEVEL PATH {path}: {error}"))?;
        crate::editor_ui::EditorUi::validate_source(&contents)
            .map_err(|error| format!("INVALID LEVEL {path}: {error}"))?;
        if levels.insert(key.clone(), contents).is_some() {
            return Err(format!("DUPLICATE LEVEL PATH: {key}"));
        }
    }
    if levels.is_empty() {
        return Err("NO .LVL FILES FOUND IN THE SELECTED FOLDER".into());
    }
    Ok(levels)
}
fn runtime_level_name(value: &str) -> String {
    if value.contains('/') || value.contains('\\') {
        crate::editor_io::canonical_level_path_key(value)
    } else {
        level_name(value)
    }
}
fn runtime_custom_level_name(value: &str) -> String {
    crate::editor_io::canonical_level_target_key(value)
}
fn custom_level_source<'a>(
    levels: &'a std::collections::BTreeMap<String, String>,
    target: &str,
) -> Option<&'a str> {
    let key = runtime_custom_level_name(target);
    levels
        .get(target)
        .or_else(|| levels.get(&key))
        .or_else(|| {
            levels.iter().find_map(|(name, text)| {
                runtime_custom_level_name(name)
                    .eq_ignore_ascii_case(&key)
                    .then_some(text)
            })
        })
        .map(String::as_str)
}
/// Fold host-provided automatic entropy into the canonical seed domain.
/// This is a portable host policy, not the original runner's QPC randomize.
/// External deterministic seeds use the core's checked constructors instead.
fn fold_seed_entropy(entropy: u128) -> u32 {
    let bytes = entropy.to_le_bytes();
    bytes.chunks_exact(4).fold(0, |seed, word| {
        seed ^ u32::from_le_bytes(word.try_into().unwrap())
    })
}

fn wall_seed() -> u32 {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| fold_seed_entropy(d.as_nanos()))
            .unwrap_or(1)
    }
    #[cfg(target_arch = "wasm32")]
    {
        fold_seed_entropy(u128::from(js_sys::Date::now().to_bits()))
    }
}

#[cfg(target_arch = "wasm32")]
fn set_browser_start_status(error: Option<&str>) {
    let Some(status) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id("status"))
    else {
        return;
    };
    if let Some(error) = error {
        status.set_text_content(Some(error));
        let _ = status.remove_attribute("hidden");
        let _ = status.set_attribute("class", "error");
    } else {
        let _ = status.set_attribute("hidden", "");
        let _ = status.remove_attribute("class");
    }
}

#[cfg(target_arch = "wasm32")]
fn set_browser_ended_status() {
    let Some(status) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id("status"))
    else {
        return;
    };
    status.set_text_content(Some(
        "The game has ended. You may close or reload this tab.",
    ));
    let _ = status.remove_attribute("hidden");
    let _ = status.set_attribute("class", "ended");
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            #[cfg(target_arch = "wasm32")]
            self.resume_browser_lifecycle();
            return;
        }
        let attributes = Window::default_attributes()
            .with_title("Spelunky Classic - Rust")
            .with_fullscreen(startup_fullscreen_attribute(
                cfg!(target_arch = "wasm32"),
                self.store.data.settings.fullscreen,
            ));
        #[cfg(not(target_arch = "wasm32"))]
        let attributes = attributes.with_inner_size(winit::dpi::LogicalSize::new(960., 720.));
        #[cfg(target_arch = "wasm32")]
        let attributes = {
            use wasm_bindgen::JsCast;
            use winit::platform::web::WindowAttributesExtWebSys;
            let canvas = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.get_element_by_id("spelunky-canvas"))
                .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok());
            attributes.with_canvas(canvas).with_prevent_default(true)
        };
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                let error = error.to_string();
                #[cfg(target_arch = "wasm32")]
                set_browser_start_status(Some(&error));
                self.toast(error);
                event_loop.exit();
                return;
            }
        };
        // Classic hides the system pointer during startup and outside the
        // level editor's edit mode (`scrInit` and `oLevelEditor.Step`).
        self.system_cursor_visible = source_cursor_visible(self.screen, &self.editor);
        window.set_cursor_visible(self.system_cursor_visible);
        #[cfg(target_arch = "wasm32")]
        {
            use winit::platform::web::WindowExtWebSys;
            if let Some(canvas) = window.canvas() {
                match crate::browser_shortcuts::BrowserShortcutModifiers::new(canvas) {
                    Ok(observer) => self.browser_shortcuts = Some(observer),
                    Err(error) => self.toast(error),
                }
            }
        }
        self.window = Some(window.clone());
        #[cfg(target_arch = "wasm32")]
        {
            self.install_browser_fullscreen_listener();
            self.install_browser_focus_listener();
        }
        self.timing.reset(self.now());
        self.settings_changed();
        let atlas = match Atlas::load() {
            Ok(atlas) => atlas,
            Err(error) => {
                #[cfg(target_arch = "wasm32")]
                set_browser_start_status(Some(&error));
                self.toast(error);
                event_loop.exit();
                return;
            }
        };
        if let Some(proxy) = self.proxy.clone() {
            let task = async move {
                let result = Renderer::new(window, atlas.rgba(), atlas.width, atlas.height)
                    .await
                    .map(|renderer| (renderer, atlas));
                let _ = proxy.send_event(UserEvent::Ready(result));
            };
            #[cfg(not(target_arch = "wasm32"))]
            pollster::block_on(task);
            #[cfg(target_arch = "wasm32")]
            wasm_bindgen_futures::spawn_local(task);
        }
    }
    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        #[cfg(target_arch = "wasm32")]
        {
            // A persisted page is frozen before it can process ordinary
            // visibility events. Treat suspension as hidden and reconcile the
            // actual document state when Winit reports Resumed.
            // Winit may not deliver a ModifiersChanged release before this
            // callback, so retire the old modifier state here; a fresh modifier
            // event after resume remains authoritative.
            clear_control_for_browser_lifecycle_suspension(&mut self.control);
            self.occluded = true;
            self.reset_timing_for_suspension();
            self.apply_audio_policy();
        }
    }
    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Ready(Ok((mut renderer, atlas))) => {
                renderer.set_vsync(self.store.data.settings.vsync);
                if let Some(window) = &self.window {
                    let size = window.inner_size();
                    renderer.resize(size.width, size.height);
                }
                self.timing.reset(self.now());
                self.renderer = Some(renderer);
                self.atlas = Some(atlas);
                #[cfg(target_arch = "wasm32")]
                set_browser_start_status(None);
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            UserEvent::Ready(Err(error)) => {
                eprintln!("Graphics initialization failed: {error}");
                #[cfg(target_arch = "wasm32")]
                set_browser_start_status(Some(&error));
                event_loop.exit()
            }
            #[cfg(target_arch = "wasm32")]
            UserEvent::BrowserFullscreenChanged(fullscreen) => {
                if reconcile_fullscreen_preference(
                    &mut self.store.data.settings.fullscreen,
                    fullscreen,
                ) {
                    if let Err(error) = self.store.save() {
                        self.toast(error);
                    }
                }
                browser_fullscreen_succeeded();
            }
            #[cfg(target_arch = "wasm32")]
            UserEvent::BrowserWindowFocusChanged(focused) => self.set_focused(focused),
            #[cfg(target_arch = "wasm32")]
            UserEvent::Imported(name, text) => self.import_level(name, text),
            #[cfg(target_arch = "wasm32")]
            UserEvent::ImportedDirectory(files) => self.import_level_directory(files),
            #[cfg(target_arch = "wasm32")]
            UserEvent::ImportError(error) => {
                self.editor.message(error.clone());
                self.toast(error)
            }
            #[cfg(target_arch = "wasm32")]
            UserEvent::StatsImported(report) => self.import_classic_stats(&report),
            #[cfg(target_arch = "wasm32")]
            UserEvent::StatsImportError(error) => self.toast(error),
        }
    }
    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        // Winit emits LoopExiting for a non-persisted browser pagehide. That
        // path does not produce WindowEvent::CloseRequested, so flush the
        // latest source counters directly before the browser destroys WASM.
        if !self.exit_requested {
            self.exit_requested = true;
            self.persist_exit_state();
        }
    }
    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        if self.exit_requested {
            self.shutdown(event_loop);
            return;
        }
        if self
            .window
            .as_ref()
            .is_some_and(|window| window.id() != window_id)
        {
            return;
        }
        match event {
            WindowEvent::CloseRequested => self.shutdown(event_loop),
            WindowEvent::Resized(size) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.resize(size.width, size.height);
                }
                // A resize changes the editor's inverse projection even if
                // the mouse is stationary. End the old stroke before remapping.
                self.cancel_pointer_gestures();
                if let Some([x, y]) = self.cursor_physical {
                    self.cursor = logical_pointer(x, y, size.width, size.height);
                }
            }
            WindowEvent::Focused(focused) => self.set_focused(focused),
            WindowEvent::Occluded(occluded) => {
                let occlusion_changed = self.occluded != occluded;
                self.occluded = occluded;
                if occlusion_changed {
                    self.reset_timing_for_suspension();
                }
                self.apply_audio_policy();
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.control = modifiers.state().control_key()
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                if let PhysicalKey::Code(physical_key) = event.physical_key {
                    let key = classic_keyboard_key(&event.logical_key, physical_key);
                    let pressed = event.state == ElementState::Pressed;
                    // Winit can recreate held key-downs on focus gain. The
                    // matching focus loss already cleared input and reset timing;
                    // restoring an old Escape/Confirm must not resume play.
                    if is_synthetic && pressed {
                        return;
                    }
                    if pressed {
                        self.audio.unlock();
                    }
                    self.input.music_key(
                        key,
                        pressed,
                        event.repeat,
                        is_synthetic,
                        source_music_input_active(self.screen, self.game.as_ref()),
                    );
                    if matches!(
                        self.screen,
                        Screen::Playing | Screen::Donation | Screen::Pause
                    ) {
                        self.input.key(key, pressed, event.repeat);
                    }
                    if pressed && !event.repeat {
                        #[cfg(target_arch = "wasm32")]
                        let shortcut_control = self
                            .browser_shortcuts
                            .as_ref()
                            .and_then(|observer| observer.take(physical_key));
                        #[cfg(not(target_arch = "wasm32"))]
                        let shortcut_control = None;
                        self.key(key, event.text.as_deref(), shortcut_control);
                        if self.exit_requested {
                            self.shutdown(event_loop);
                            return;
                        }
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_physical = Some([position.x, position.y]);
                if let Some(window) = &self.window {
                    self.cursor = logical_pointer(
                        position.x,
                        position.y,
                        window.inner_size().width,
                        window.inner_size().height,
                    );
                    self.pointer();
                }
            }
            WindowEvent::CursorLeft { .. } => {
                self.window_cursor_left();
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let pressed = state == ElementState::Pressed;
                let was_left_pressed = self.mouse_left;
                if pressed {
                    self.audio.unlock();
                }
                match button {
                    MouseButton::Left => self.mouse_left = pressed,
                    MouseButton::Right => self.mouse_right = pressed,
                    _ => {}
                }
                self.pointer();
                if button == MouseButton::Left {
                    if pressed && !was_left_pressed {
                        self.pointer_press();
                    } else if !pressed && was_left_pressed {
                        self.pointer_release();
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } if self.screen == Screen::Editor => {
                let vertical = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(position) => position.y as f32,
                };
                self.editor.wheel(vertical);
            }
            #[cfg(not(target_arch = "wasm32"))]
            WindowEvent::DroppedFile(path) => {
                if self.screen == Screen::Stats {
                    match std::fs::read(&path) {
                        Ok(bytes) => {
                            let text = spelunky_core::level::decode_classic_text_bytes(&bytes)
                                .into_owned();
                            self.import_classic_stats(&text);
                        }
                        Err(error) => self.toast(format!("IMPORT FAILED: {error}")),
                    }
                } else {
                    match crate::editor_io::read_native_level_contents(&path) {
                        Ok(text) => self.import_level(path.to_string_lossy().into_owned(), text),
                        Err(error) => self.toast(format!("IMPORT FAILED: {error}")),
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                if !browser_frame_is_needed(self.browser_ended, self.focused, self.occluded) {
                    return;
                }
                let frame_started = self.now();
                #[cfg(target_arch = "wasm32")]
                if self.renderer.is_none() {
                    // Renderer initialization is asynchronous in the browser.
                    // Keep the source simulation frozen until the first renderer
                    // is ready instead of consuming startup time in hidden frames.
                    return;
                }
                #[cfg(target_arch = "wasm32")]
                if !self
                    .presentation_cadence
                    .ready(frame_started, self.store.data.settings.frame_cap)
                {
                    // Sample browser controllers at display cadence even when
                    // presentation is capped. InputState retains press/release
                    // and menu edges until the next rendered update consumes them.
                    if self.focused && !self.occluded {
                        self.input.update_gamepad();
                    }
                    // Leave timing and queued input untouched until presentation
                    // is due. about_to_wait schedules the next browser RAF.
                    return;
                }
                #[cfg(not(target_arch = "wasm32"))]
                if !crate::timing::presentation_deadline_reached(frame_started, self.next_frame) {
                    // Expose/resize events can request native redraws between
                    // scheduled presentation frames. Keep them from bypassing
                    // the user's cap; about_to_wait will request the due frame.
                    return;
                }
                let profile = self.profiler.enabled;
                let timer = Stamp::start(profile);
                self.update();
                let update_ms = Stamp::elapsed_ms(&timer);
                if self.exit_requested {
                    self.shutdown(event_loop);
                    return;
                }
                // Sample once after simulation; scene and diagnostics share this fraction.
                let alpha = self.timing.render_alpha(
                    self.now(),
                    simulation_clock_running(
                        self.screen,
                        self.focused,
                        self.occluded,
                        self.game.as_ref(),
                        self.audio.sfx_preload_ready(),
                    ),
                );
                let timer = Stamp::start(profile);
                let mut buffers = std::mem::take(&mut self.scene_buffers);
                self.draw(alpha, &mut buffers);
                let scene_ms = Stamp::elapsed_ms(&timer);
                let quad_count = buffers.quads.len();
                #[cfg(target_arch = "wasm32")]
                {
                    self.browser_render_sequence = self.browser_render_sequence.wrapping_add(1);
                    self.publish_test_snapshot(alpha);
                }
                if let Some(window) = &self.window {
                    window.pre_present_notify();
                }
                let result = self
                    .renderer
                    .as_mut()
                    .map(|r| r.render(&buffers.quads, [0.0, 0.0, 0.0, 1.0], profile));
                self.scene_buffers = buffers;
                let render_sample = result
                    .as_ref()
                    .and_then(|result| result.as_ref().ok())
                    .copied()
                    .unwrap_or_default();
                if profile {
                    self.profiler.record(
                        frame_started,
                        FrameSample {
                            update_ms,
                            scene_ms,
                            quads: quad_count,
                            render: render_sample,
                            ..FrameSample::default()
                        },
                    );
                }
                match result {
                    Some(Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated)) => {
                        if let (Some(renderer), Some(window)) = (&mut self.renderer, &self.window) {
                            let size = window.inner_size();
                            renderer.resize(size.width, size.height)
                        }
                    }
                    Some(Err(wgpu::SurfaceError::OutOfMemory)) => event_loop.exit(),
                    Some(Err(_)) => {}
                    _ => {}
                }
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let cap = self.store.data.settings.frame_cap;
                    self.next_frame = crate::timing::next_native_presentation_deadline(
                        frame_started,
                        self.next_frame,
                        self.next_frame_cap,
                        cap,
                    );
                    self.next_frame_cap = cap;
                }
            }
            _ => {}
        }
    }
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        #[cfg(target_arch = "wasm32")]
        {
            // Winit's web request_redraw is requestAnimationFrame. Keep one RAF
            // chain instead of polling browser tasks between display frames.
            event_loop.set_control_flow(ControlFlow::Wait);
            if !browser_frame_is_needed(self.browser_ended, self.focused, self.occluded) {
                return;
            }
            if let Some(window) = &self.window {
                window.request_redraw();
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let presentable = self.window.as_ref().is_some_and(|window| {
                let size = window.inner_size();
                native_window_is_presentable(self.focused, self.occluded, size.width, size.height)
            });
            if !presentable {
                // Classic freezes on focus loss. Do not keep requesting redraws
                // or rebuilding scenes when the native surface cannot be seen.
                // Focus/occlusion/resize events wake the loop and schedule the
                // next frame when the window becomes presentable again.
                event_loop.set_control_flow(ControlFlow::Wait);
                return;
            }
            let delay = (self.next_frame - self.now()).max(0.);
            if delay > 0. {
                event_loop.set_control_flow(ControlFlow::WaitUntil(
                    std::time::Instant::now() + std::time::Duration::from_secs_f64(delay),
                ));
            } else {
                event_loop.set_control_flow(ControlFlow::Poll);
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
        }
    }
}
fn offset_fixed_ui(quads: &mut [DrawQuad], origin: [f32; 2]) {
    for quad in quads {
        quad.rect[0] += origin[0];
        quad.rect[1] += origin[1];
    }
}

#[cfg(any(test, target_arch = "wasm32"))]
fn apply_viewport_snapshot(
    snapshot: &mut serde_json::Value,
    game: Option<&Game>,
    viewport: Viewport,
    pixel_snap: bool,
) {
    let [ui_x, ui_y] = viewport.ui_origin();
    snapshot["viewport"] = serde_json::json!({
        "surfaceWidth": viewport.surface_width,
        "surfaceHeight": viewport.surface_height,
        "logicalWidth": viewport.width,
        "logicalHeight": viewport.height,
        "scale": viewport.scale,
        "uiOriginX": ui_x,
        "uiOriginY": ui_y,
    });
    let Some(game) = game else { return };
    let Some(x) = snapshot["camera"]["renderedX"].as_f64() else {
        return;
    };
    let Some(y) = snapshot["camera"]["renderedY"].as_f64() else {
        return;
    };
    let presentation = game.presentation();
    let canonical_camera = spelunky_core::Vec2::new(x, y);
    let camera = if viewport.width != 320. || viewport.height != 240. {
        viewport.camera(
            canonical_camera,
            presentation.world.width as f64 * 16.,
            presentation.world.height as f64 * 16.,
        )
    } else {
        canonical_camera
    };
    snapshot["camera"]["renderedX"] = camera.x.into();
    snapshot["camera"]["renderedY"] = camera.y.into();
    for (coordinate, camera_position, key) in
        [("x", camera.x, "screenX"), ("y", camera.y, "screenY")]
    {
        if let Some(position) = snapshot["rendered"][coordinate].as_f64() {
            let projected = position - camera_position;
            snapshot["rendered"][key] = if pixel_snap {
                projected.round()
            } else {
                projected
            }
            .into();
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn toggle_browser_fullscreen() {
    use wasm_bindgen::{JsCast, JsValue};
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    let active = browser_fullscreen_active_for(&document);
    let (target, methods): (JsValue, &[&str]) = if active {
        (
            document.clone().into(),
            &["exitFullscreen", "webkitExitFullscreen"],
        )
    } else if let Some(root) = document.document_element() {
        (
            root.into(),
            &[
                "requestFullscreen",
                "webkitRequestFullscreen",
                "webkitRequestFullScreen",
            ],
        )
    } else {
        return;
    };
    // web-sys 0.3.91's generated fullscreen methods discard the DOM Promise.
    // Invoke the platform method directly to retain and handle its rejection.
    // The fullscreenchange event, rather than the request itself, updates the
    // saved setting so rejected requests cannot leave it out of sync.
    let result = call_browser_fullscreen_method(&target, methods);
    match result {
        Ok(value) => {
            if let Ok(promise) = value.dyn_into::<js_sys::Promise>() {
                wasm_bindgen_futures::spawn_local(async move {
                    if wasm_bindgen_futures::JsFuture::from(promise).await.is_err() {
                        browser_fullscreen_failed();
                    }
                    focus_browser_canvas();
                });
            } else {
                focus_browser_canvas();
            }
        }
        Err(_) => {
            browser_fullscreen_failed();
            focus_browser_canvas();
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn call_browser_fullscreen_method(
    target: &wasm_bindgen::JsValue,
    methods: &[&str],
) -> Result<wasm_bindgen::JsValue, wasm_bindgen::JsValue> {
    use wasm_bindgen::JsCast;
    for method in methods {
        let value = js_sys::Reflect::get(target, &(*method).into())?;
        if let Ok(function) = value.dyn_into::<js_sys::Function>() {
            return function.call0(target);
        }
    }
    Err(wasm_bindgen::JsValue::from_str(
        "Fullscreen API is unavailable",
    ))
}

#[cfg(target_arch = "wasm32")]
fn browser_fullscreen_active() -> bool {
    web_sys::window()
        .and_then(|window| window.document())
        .is_some_and(|document| browser_fullscreen_active_for(&document))
}

#[cfg(target_arch = "wasm32")]
fn browser_fullscreen_active_for(document: &web_sys::Document) -> bool {
    use wasm_bindgen::JsValue;
    if document.fullscreen_element().is_some() {
        return true;
    }
    let document: JsValue = document.clone().into();
    js_sys::Reflect::get(&document, &"webkitFullscreenElement".into())
        .is_ok_and(|element| !element.is_null() && !element.is_undefined())
}

#[cfg(target_arch = "wasm32")]
fn browser_fullscreen_failed() {
    const MESSAGE: &str = "Could not change fullscreen. Use your browser's fullscreen controls.";
    if let Some(status) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id("fullscreen-status"))
    {
        status.set_text_content(Some(MESSAGE));
        let _ = status.remove_attribute("hidden");
    }
}

#[cfg(target_arch = "wasm32")]
fn browser_fullscreen_succeeded() {
    if let Some(status) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id("fullscreen-status"))
    {
        let _ = status.set_attribute("hidden", "");
        let _ = status.remove_attribute("class");
        status.set_text_content(None);
    }
}

#[cfg(target_arch = "wasm32")]
fn focus_browser_canvas() {
    use wasm_bindgen::JsCast;
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    if document.has_focus().unwrap_or(false) {
        if let Some(canvas) = document
            .get_element_by_id("spelunky-canvas")
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = canvas.focus();
        }
    }
}

fn logical_pointer(x: f64, y: f64, width: u32, height: u32) -> [f32; 2] {
    Viewport::from_surface(width, height).logical_pointer(x, y)
}

fn reconcile_fullscreen_preference(saved: &mut bool, actual: bool) -> bool {
    let changed = *saved != actual;
    *saved = actual;
    changed
}

/// Classic starts fullscreen. Browsers require a user gesture, so web startup
/// leaves the canvas in its already full-viewport layout and defers API entry.
fn startup_fullscreen_attribute(
    browser_requires_gesture: bool,
    saved_preference: bool,
) -> Option<Fullscreen> {
    if browser_requires_gesture {
        None
    } else {
        fullscreen_attribute(saved_preference)
    }
}

fn fullscreen_attribute(saved_preference: bool) -> Option<Fullscreen> {
    saved_preference.then_some(Fullscreen::Borderless(None))
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "moon_timeout_host_tests.rs"]
mod moon_timeout_host_tests;

#[cfg(test)]
mod source_message_lifecycle_tests {
    use super::*;
    use spelunky_core::{InputFrame, RulesPreset, SourceMessage, Vec2, World};

    fn step_with_host_dialogue(
        game: &mut Game,
        source: &mut Option<SourceMessage>,
        drawn: &mut Option<SourceMessage>,
        bare: &mut String,
        until: &mut f64,
        simulated: &mut bool,
    ) {
        step_with_host_dialogue_input(
            game,
            source,
            drawn,
            bare,
            until,
            simulated,
            &InputFrame::default(),
        );
    }

    fn step_with_host_dialogue_input(
        game: &mut Game,
        source: &mut Option<SourceMessage>,
        drawn: &mut Option<SourceMessage>,
        bare: &mut String,
        until: &mut f64,
        simulated: &mut bool,
        input: &InputFrame,
    ) {
        let mut begin_message = source.clone();
        game.step(input);
        for event in &game.events {
            match event {
                GameEvent::Dialogue(message) => {
                    replace_source_dialogue(bare, until, simulated, source, message);
                }
                GameEvent::ClearSourceDialogue => {
                    clear_source_dialogue_on_transition(source, drawn);
                    begin_message = None;
                }
                _ => {}
            }
        }
        *drawn = begin_source_message(game, begin_message.as_ref());
    }

    #[test]
    fn room_transition_retires_live_and_captured_dialogue() {
        let mut source = Some(SourceMessage {
            first: "OLD SOURCE".into(),
            second: "OLD SECOND".into(),
            ticks: 200,
        });
        let mut drawn = source.clone();
        clear_source_dialogue_on_transition(&mut source, &mut drawn);
        assert!(source.is_none());
        assert!(drawn.is_none());
    }

    #[test]
    fn real_sign_dialogue_stays_gone_after_transition_while_source_timer_remains_live() {
        let mut game = Game::shell(31, RulesPreset::Classic);
        game.world = World::new(20, 15, Area::Mines, 1);
        game.world.name = "rLevel".into();
        game.player.pos = Vec2::new(40., 40.);
        game.player.previous_pos = game.player.pos;
        let sign_id = game.world.spawn("oMsgSign", Vec2::new(32., 32.));
        let sign = game.world.entity_mut(sign_id).unwrap();
        sign.text.insert("message".into(), "OLD ROOM SIGN".into());
        sign.text.insert("message2".into(), "SECOND LINE".into());

        let mut source = None;
        let mut drawn = None;
        let mut bare = String::new();
        let mut until = 0.;
        let mut simulated = false;
        step_with_host_dialogue(
            &mut game,
            &mut source,
            &mut drawn,
            &mut bare,
            &mut until,
            &mut simulated,
        );
        let old_message = source.clone().expect("real sign collision emits Dialogue");
        assert_eq!(old_message.first, "OLD ROOM SIGN");
        assert_eq!(old_message.second, "SECOND LINE");
        game.world.entity_mut(sign_id).unwrap().alive = false;

        step_with_host_dialogue(
            &mut game,
            &mut source,
            &mut drawn,
            &mut bare,
            &mut until,
            &mut simulated,
        );
        assert_eq!(drawn.as_ref(), Some(&old_message));
        assert!(game.data["message_timer"] > 0.);

        // This is the dialogue clear followed by Game::next_level performed
        // by App::transition when the source transition room completes.
        clear_source_dialogue_on_transition(&mut source, &mut drawn);
        game.next_level();
        assert!(
            game.data["message_timer"] > 0.,
            "source keeps this global timer"
        );
        assert!(source.is_none());
        assert!(drawn.is_none());

        step_with_host_dialogue(
            &mut game,
            &mut source,
            &mut drawn,
            &mut bare,
            &mut until,
            &mut simulated,
        );
        assert!(
            game.data["message_timer"] > 0.,
            "timer is still live in the new room"
        );
        assert!(
            source.is_none(),
            "no old host string can be restored from the timer"
        );
        assert!(
            drawn.is_none(),
            "no stale source text is eligible to render"
        );
        assert!(bare.is_empty(), "Dialogue retired the bare-toast copy");
        assert!(
            game.events
                .iter()
                .all(|event| !matches!(event, GameEvent::Dialogue(_)))
        );
        assert!(simulated);
    }

    #[test]
    fn sign_dialogue_clears_at_the_authored_tally_room_creation_boundary() {
        use spelunky_core::ending::{EndingKind, EndingStage};

        let mut game = Game::shell(32, RulesPreset::Classic);
        game.world = World::new(20, 15, Area::Mines, 1);
        game.world.name = "rLevel".into();
        for x in 0..game.world.width {
            game.world.set_tile(x, 3, "oTemple");
        }
        game.player.pos = Vec2::new(40., 40.);
        game.player.previous_pos = game.player.pos;
        game.player.grounded = true;
        game.player.state = spelunky_core::PlayerState::Standing;
        let sign = game.world.spawn("oMsgSign", Vec2::new(32., 32.));
        let sign = game.world.entity_mut(sign).unwrap();
        sign.text.insert("message".into(), "OLD ROOM SIGN".into());
        sign.text.insert("message2".into(), "SECOND LINE".into());

        let mut source = None;
        let mut drawn = None;
        let mut bare = String::new();
        let mut until = 0.;
        let mut simulated = false;
        step_with_host_dialogue(
            &mut game,
            &mut source,
            &mut drawn,
            &mut bare,
            &mut until,
            &mut simulated,
        );
        let old_message = source.clone().expect("real sign collision emits Dialogue");
        step_with_host_dialogue(
            &mut game,
            &mut source,
            &mut drawn,
            &mut bare,
            &mut until,
            &mut simulated,
        );
        assert_eq!(drawn.as_ref(), Some(&old_message));
        game.world
            .entities
            .iter_mut()
            .find(|entity| entity.object == "oMsgSign")
            .unwrap()
            .alive = false;
        game.world.spawn("oExit", Vec2::new(32., 32.));

        step_with_host_dialogue_input(
            &mut game,
            &mut source,
            &mut drawn,
            &mut bare,
            &mut until,
            &mut simulated,
            &InputFrame {
                up: true,
                ..Default::default()
            },
        );
        assert_eq!(game.ending.as_ref().unwrap().stage, EndingStage::Exit);
        assert_eq!(game.ending.as_ref().unwrap().kind, EndingKind::Transition);
        assert_eq!(source.as_ref(), Some(&old_message));
        assert_eq!(drawn.as_ref(), Some(&old_message));

        for _ in 0..100 {
            if game.ending.as_ref().unwrap().stage != EndingStage::Exit {
                break;
            }
            step_with_host_dialogue(
                &mut game,
                &mut source,
                &mut drawn,
                &mut bare,
                &mut until,
                &mut simulated,
            );
        }
        assert_eq!(game.world.name, "rTransition1");
        assert_eq!(game.ending.as_ref().unwrap().stage, EndingStage::Transition);
        assert!(game.data["message_timer"] > 0.);
        assert!(
            game.events
                .iter()
                .any(|event| matches!(event, GameEvent::ClearSourceDialogue)),
            "oTransition Create must clear both source strings on room entry"
        );
        assert!(source.is_none());
        assert!(drawn.is_none());
    }

    #[test]
    fn dialogue_permanently_retires_live_wall_clock_toast_and_both_old_lines() {
        let mut bare = "OLD MODERN TOAST".to_string();
        let mut until = 10_000.;
        let mut simulated = false;
        let mut logical = Some(SourceMessage {
            first: "OLD SOURCE".into(),
            second: "OLD SECOND".into(),
            ticks: 200,
        });
        let incoming = SourceMessage {
            first: "I'M OUT OF ARROWS!".into(),
            second: String::new(),
            ticks: 80,
        };
        replace_source_dialogue(
            &mut bare,
            &mut until,
            &mut simulated,
            &mut logical,
            &incoming,
        );
        assert!(bare.is_empty());
        assert_eq!(until, 0.);
        assert!(simulated);
        assert_eq!(logical.as_ref(), Some(&incoming));
        // Expiry cannot expose any previous bare string, regardless of wall time.
        for now in [0., 1., 9_999.] {
            assert!(!(!bare.is_empty() && now < until));
        }
    }
    #[test]
    fn real_pickup_freezes_begin_text_final_frame_pause_and_inert_scene_reads() {
        for dark in [false, true] {
            let mut game = Game::shell(29, RulesPreset::Classic);
            game.world = World::new(42, 18, Area::Mines, 1);
            game.world.name = "rLevel".into();
            game.world.dark = dark;
            for x in 0..42 {
                game.world.set_tile(x, 8, "oHardBlock");
            }
            game.player.pos = Vec2::new(72., 120.);
            game.player.previous_pos = game.player.pos;
            game.player.grounded = true;
            game.player.state = spelunky_core::PlayerState::Standing;
            let id = game.spawn("oSpectacles", Vec2::new(73., 120.));
            let item = game.world.entity_mut(id).unwrap();
            item.data.insert("cost".into(), 0.);
            item.data.insert("forSale".into(), 0.);
            game.step(&InputFrame {
                down: true,
                attack: true,
                attack_pressed: true,
                ..Default::default()
            });
            let message = game
                .events
                .iter()
                .find_map(|e| {
                    if let GameEvent::Dialogue(m) = e {
                        Some(m.clone())
                    } else {
                        None
                    }
                })
                .expect("REAL_PICKUP_DIALOGUE");
            assert!(
                begin_source_message(&game, None).is_none(),
                "SOURCE_REFRESH_PRECEDES_NEW_PRODUCER"
            );
            let atlas = Atlas::load().unwrap();
            for _ in 0..if dark { 120 } else { 60 } {
                game.step(&InputFrame::default());
                let frozen = begin_source_message(&game, Some(&message)).unwrap();
                assert_eq!(frozen, message);
            }
            assert_eq!(game.data["message_timer"], 0.);
            assert_eq!(game.presentation().data["source_message_begin_timer"], 1.);
            let frozen = begin_source_message(&game, Some(&message)).unwrap();
            let hash = game.state_hash();
            let rng = game.rng.clone().next_u64();
            let mut expected = Vec::new();
            scene::source_message(&mut expected, &atlas, &frozen.first, &frozen.second, false);
            assert!(!expected.is_empty());
            // Pause/focus freezes this same captured frame; no Game.step/clock advance.
            for alpha in [0., 0.25, 0.5, 0.75, 1.] {
                let mut quads = scene::game_scene(&game, alpha, false, &atlas);
                let count = quads.len();
                scene::source_message(&mut quads, &atlas, &frozen.first, &frozen.second, false);
                assert_eq!(quads.len() - count, expected.len());
                for (actual, expected) in quads[count..].iter().zip(&expected) {
                    assert_eq!(actual.rect, expected.rect);
                    assert_eq!(actual.uv, expected.uv);
                    assert_eq!(actual.color, expected.color);
                    assert_eq!(actual.rotation, expected.rotation);
                    assert_eq!(actual.pivot, expected.pivot);
                    assert_eq!(actual.blend, expected.blend);
                }
            }
            assert_eq!(game.state_hash(), hash);
            assert_eq!(game.rng.clone().next_u64(), rng);
            game.step(&InputFrame::default());
            assert!(begin_source_message(&game, Some(&message)).is_none());
        }
    }
}

#[cfg(test)]
mod typed_source_message_tests {
    use super::*;
    #[test]
    fn modern_notice_during_source_lifetime_never_becomes_or_clears_source_dialogue() {
        let source = spelunky_core::SourceMessage {
            first: "SOURCE".into(),
            second: "SECOND".into(),
            ticks: 80,
        };
        let mut logical = Some(source.clone());
        let mut bare = String::new();
        let mut until = 0.;
        let mut simulated = true;
        replace_host_toast(&mut bare, &mut until, &mut simulated, "MODERN NOTICE", 15.);
        assert_eq!(logical.as_ref(), Some(&source));
        assert_eq!(bare, "MODERN NOTICE");
        assert_eq!(until, 15.);
        assert!(!simulated);
        let replacement = spelunky_core::SourceMessage {
            first: String::new(),
            second: "NEW SECOND".into(),
            ticks: 200,
        };
        replace_source_dialogue(
            &mut bare,
            &mut until,
            &mut simulated,
            &mut logical,
            &replacement,
        );
        assert_eq!(logical.as_ref(), Some(&replacement));
        assert!(bare.is_empty());
        assert_eq!(until, 0.);
        assert!(simulated);
    }
}

#[cfg(test)]
mod message_compass_phase_tests {
    use super::*;
    use spelunky_core::{InputFrame, RulesPreset, Vec2, World};
    #[test]
    fn natural_pickup_final_begin_message_uses_small_compass_after_global_expiry() {
        let atlas = Atlas::load().unwrap();
        let small = atlas.sprite("sCompassSmallLR", 0.).unwrap().uv;
        let large = atlas.sprite("sCompassLR", 0.).unwrap().uv;
        for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
            for dark in [false, true] {
                let mut game = Game::shell(29, rules);
                game.world = World::new(42, 30, Area::Mines, 1);
                game.world.name = "rLevel".into();
                game.world.dark = dark;
                game.world.exit = Vec2::new(600., 400.);
                for x in 0..42 {
                    game.world.set_tile(x, 8, "oHardBlock");
                }
                game.player.pos = Vec2::new(72., 120.);
                game.player.previous_pos = game.player.pos;
                game.player.grounded = true;
                game.player.state = spelunky_core::PlayerState::Standing;
                game.player.equipment.insert("Compass".into());
                let id = game.spawn("oSpectacles", Vec2::new(73., 120.));
                let item = game.world.entity_mut(id).unwrap();
                item.data.insert("cost".into(), 0.);
                item.data.insert("forSale".into(), 0.);
                game.step(&InputFrame {
                    down: true,
                    attack: true,
                    attack_pressed: true,
                    ..Default::default()
                });
                let message = game
                    .events
                    .iter()
                    .find_map(|e| {
                        if let GameEvent::Dialogue(m) = e {
                            Some(m.clone())
                        } else {
                            None
                        }
                    })
                    .expect("REAL_PICKUP_DIALOGUE");
                assert_eq!(game.presentation().data["source_message_begin_timer"], 0.);
                assert!(begin_source_message(&game, None).is_none());
                let first = scene::game_scene(&game, 0.5, false, &atlas);
                let first_uses_large =
                    first.iter().any(|q| q.uv == large) && !first.iter().any(|q| q.uv == small);
                for _ in 0..if dark { 120 } else { 60 } {
                    game.step(&InputFrame::default());
                }
                assert_eq!(game.data["message_timer"], 0.);
                assert_eq!(game.presentation().data["source_message_begin_timer"], 1.);
                let drawn =
                    begin_source_message(&game, Some(&message)).expect("FINAL_BEGIN_TEXT_VISIBLE");
                let live = game.state_hash();
                let draw = game.presentation().state_hash();
                let rng = game.rng.clone().next_u64();
                for alpha in [0., 0.125, 0.5, 0.875, 1.] {
                    let mut quads = scene::game_scene(&game, alpha, false, &atlas);
                    assert_eq!(
                        quads.iter().filter(|q| q.uv == small).count(),
                        1,
                        "FINAL_BEGIN_ONE_COMPASS_SMALL_AFTER_GLOBAL_ZERO"
                    );
                    assert!(!quads.iter().any(|q| q.uv == large));
                    let count = quads.len();
                    scene::source_message(&mut quads, &atlas, &drawn.first, &drawn.second, false);
                    assert!(quads.len() > count, "REAL_FINAL_BEGIN_TEXT_QUADS");
                }
                assert!(first_uses_large, "BEGIN_ZERO_PRECEDES_PICKUP_PRODUCER");
                assert_eq!(game.state_hash(), live);
                assert_eq!(game.presentation().state_hash(), draw);
                assert_eq!(game.rng.clone().next_u64(), rng);
                game.step(&InputFrame::default());
                assert_eq!(game.presentation().data["source_message_begin_timer"], 0.);
                assert!(begin_source_message(&game, Some(&message)).is_none());
                let quads = scene::game_scene(&game, 0.5, false, &atlas);
                assert_eq!(quads.iter().filter(|q| q.uv == large).count(), 1);
                assert!(!quads.iter().any(|q| q.uv == small));
            }
        }
    }
}

#[cfg(test)]
#[path = "host_living_exit_pause_tests.rs"]
mod living_exit_pause_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod native_window_scheduling_tests {
    use super::native_window_is_presentable;

    #[test]
    fn hidden_or_zero_sized_native_window_does_not_schedule_frames() {
        assert!(native_window_is_presentable(true, false, 1280, 720));
        assert!(!native_window_is_presentable(false, false, 1280, 720));
        assert!(!native_window_is_presentable(true, true, 1280, 720));
        assert!(!native_window_is_presentable(true, false, 0, 720));
        assert!(!native_window_is_presentable(true, false, 1280, 0));
    }
}
