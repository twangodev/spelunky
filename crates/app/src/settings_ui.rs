//! Settings menu state; the host persists changes and applies platform options.

use std::borrow::Cow;

use spelunky_core::RulesPreset;
use winit::keyboard::KeyCode;

use crate::{
    atlas::Atlas,
    controller,
    input::{CLASSIC_KEY_ORDER, saved_keyboard_binding_label},
    renderer::DrawQuad,
    scene,
    storage::{Settings, classic_volume},
};

const ROWS: &[SettingsRow] = &[
    SettingsRow::Rules,
    SettingsRow::PixelSnap,
    SettingsRow::Volume(VolumeSlider::Music),
    SettingsRow::Volume(VolumeSlider::Effects),
    #[cfg(target_arch = "wasm32")]
    SettingsRow::BrowserPresentation,
    #[cfg(not(target_arch = "wasm32"))]
    SettingsRow::Vsync,
    SettingsRow::FrameCap,
    SettingsRow::Fullscreen,
    SettingsRow::DownToRun,
    SettingsRow::ControllerInput,
    SettingsRow::GraphicsDetail,
    SettingsRow::KeyBinding("left", "MOVE LEFT"),
    SettingsRow::KeyBinding("right", "MOVE RIGHT"),
    SettingsRow::KeyBinding("up", "CLIMB UP"),
    SettingsRow::KeyBinding("down", "CLIMB DOWN"),
    SettingsRow::KeyBinding("jump", "JUMP"),
    SettingsRow::KeyBinding("attack", "ATTACK / THROW"),
    SettingsRow::KeyBinding("cycle", "CYCLE ITEM"),
    SettingsRow::KeyBinding("bomb", "BOMB"),
    SettingsRow::KeyBinding("rope", "ROPE"),
    SettingsRow::KeyBinding("flare", "FLARE"),
    SettingsRow::KeyBinding("pay", "PAY"),
    SettingsRow::KeyBinding("run", "RUN"),
    SettingsRow::KeyBinding("pause", "PAUSE"),
    SettingsRow::ConfigureController,
    #[cfg(target_arch = "wasm32")]
    SettingsRow::CalibrateDirections,
    SettingsRow::RestoreDefaults,
    SettingsRow::Back,
];
const VISIBLE: usize = 11;
const CAPS: [Option<u32>; 5] = [None, Some(60), Some(120), Some(144), Some(240)];
const WHITE: [f32; 4] = [0.94, 0.95, 0.98, 1.0];
const GOLD: [f32; 4] = [1.0, 0.81, 0.32, 1.0];
const MUTED: [f32; 4] = [0.68, 0.74, 0.82, 1.0];
const ROW_X: f32 = 14.0;
const ROW_WIDTH: f32 = 292.0;
const ROW_TOP: f32 = 39.0;
const ROW_HEIGHT: f32 = 12.0;
const ROW_STEP: f32 = 14.0;
const VOLUME_TRACK_X: f32 = 210.0;
const VOLUME_TRACK_WIDTH: f32 = 86.0;
const BROWSER_DIRECTIONS: [&str; 4] = ["LEFT", "RIGHT", "UP", "DOWN"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsCommand {
    None,
    Changed,
    Back,
    Fullscreen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsAudioAction {
    PreviewCave,
    StopAllMusic,
}

#[derive(Clone, Copy)]
pub(crate) struct SettingsRuntime {
    pub fullscreen: bool,
    pub controller_enabled: bool,
    pub controller_connected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettingsRow {
    Rules,
    PixelSnap,
    Volume(VolumeSlider),
    #[cfg(target_arch = "wasm32")]
    BrowserPresentation,
    #[cfg(not(target_arch = "wasm32"))]
    Vsync,
    FrameCap,
    Fullscreen,
    DownToRun,
    ControllerInput,
    GraphicsDetail,
    KeyBinding(&'static str, &'static str),
    ConfigureController,
    #[cfg(target_arch = "wasm32")]
    CalibrateDirections,
    RestoreDefaults,
    Back,
}

impl SettingsRow {
    fn activates_on_release(self) -> bool {
        match self {
            Self::KeyBinding(..)
            | Self::ConfigureController
            | Self::RestoreDefaults
            | Self::Back => true,
            #[cfg(target_arch = "wasm32")]
            Self::CalibrateDirections => true,
            _ => false,
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Self::Rules => "RULES APPLY WHEN STARTING A NEW RUN.",
            Self::PixelSnap => "OFF: SMOOTH MOTION. ON: PIXEL SNAPPING.",
            Self::Volume(_) => "CLICK / DRAG TRACK OR USE LEFT / RIGHT.",
            #[cfg(target_arch = "wasm32")]
            Self::BrowserPresentation => "BROWSER PRESENTATION CONTROLS FRAME PACING.",
            #[cfg(not(target_arch = "wasm32"))]
            Self::Vsync => "SYNC TO DISPLAY REFRESH WHEN AVAILABLE.",
            Self::FrameCap => "BROWSER FRAME TIMING FOLLOWS THE DISPLAY.",
            Self::Fullscreen => "ENTER: TOGGLE FULLSCREEN.",
            Self::DownToRun => "HOLD DOWN WHILE MOVING TO RUN.",
            Self::ControllerInput => "ENABLES CONTROLLER GAMEPLAY AND MENU INPUT.",
            Self::GraphicsDetail => "LOW REDUCES SOURCE-GATED DECORATION AND EFFECTS.",
            Self::KeyBinding(..) => "ENTER: REPLACE KEYS FOR THIS ACTION.",
            Self::ConfigureController => "ENTER: CONFIGURE CONTROLLER BUTTONS.",
            #[cfg(target_arch = "wasm32")]
            Self::CalibrateDirections => "UNMAPPED WEB PADS ONLY. STANDARD PADS KEEP DEFAULTS.",
            Self::RestoreDefaults => "RESTORES SETTINGS. RECORDS ARE PRESERVED.",
            Self::Back => "RETURN TO THE PREVIOUS MENU.",
        }
    }

    fn display(self, settings: &Settings, runtime: SettingsRuntime) -> (&'static str, String) {
        let on = |value| if value { "ON" } else { "OFF" }.to_owned();
        match self {
            Self::Rules => ("RULES", format!("{:?}", settings.rules)),
            Self::PixelSnap => ("PIXEL SNAP", on(settings.pixel_snap)),
            Self::Volume(slider) => (
                slider.label(),
                format!("{}%", classic_volume_percent(slider.volume(settings))),
            ),
            #[cfg(target_arch = "wasm32")]
            Self::BrowserPresentation => ("PRESENTATION", "BROWSER".into()),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Vsync => ("VSYNC", on(settings.vsync)),
            Self::FrameCap => (
                "FRAME CAP",
                settings
                    .frame_cap
                    .map_or("UNLIMITED".into(), |cap| cap.to_string()),
            ),
            Self::Fullscreen => ("FULLSCREEN", on(runtime.fullscreen)),
            Self::DownToRun => ("DOWN TO RUN", on(settings.down_to_run)),
            Self::ControllerInput => ("GAMEPAD INPUT", on(runtime.controller_enabled)),
            Self::GraphicsDetail => (
                "GRAPHICS DETAIL",
                if settings.graphics_high {
                    "HIGH"
                } else {
                    "LOW"
                }
                .into(),
            ),
            Self::KeyBinding(action, label) => {
                let value = settings.bindings.get(action).map_or("", String::as_str);
                let value = if value.is_empty() {
                    "UNBOUND".into()
                } else {
                    saved_keyboard_binding_label(value).into()
                };
                (label, value)
            }
            Self::ConfigureController => ("CONFIGURE CONTROLLER", "ENTER".into()),
            #[cfg(target_arch = "wasm32")]
            Self::CalibrateDirections => ("CALIBRATE GAMEPAD DIRECTIONS", "ENTER".into()),
            Self::RestoreDefaults => ("RESTORE DEFAULTS", "ENTER".into()),
            Self::Back => ("BACK", "ENTER".into()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VolumeSlider {
    Music,
    Effects,
}

impl VolumeSlider {
    fn label(self) -> &'static str {
        match self {
            Self::Music => "MUSIC",
            Self::Effects => "EFFECTS",
        }
    }

    fn volume(self, settings: &Settings) -> f32 {
        match self {
            Self::Music => settings.music_volume,
            Self::Effects => settings.effects_volume,
        }
    }

    fn volume_mut(self, settings: &mut Settings) -> &mut f32 {
        match self {
            Self::Music => &mut settings.music_volume,
            Self::Effects => &mut settings.effects_volume,
        }
    }

    fn set_from_pointer(self, x: f32, settings: &mut Settings) -> SettingsCommand {
        let progress = ((x - VOLUME_TRACK_X) / VOLUME_TRACK_WIDTH).clamp(0.0, 1.0);
        // The source handle spans x=8..144, using floor(x / 8) for levels 1..18.
        let level = 1 + (progress * (classic_volume::MAX_LEVEL - 1) as f32).floor() as i32;
        let target = classic_volume::value_from_level(level as f32);
        let value = self.volume_mut(settings);
        if (*value - target).abs() < f32::EPSILON {
            return SettingsCommand::None;
        }
        *value = target;
        SettingsCommand::Changed
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum BindingCapture {
    #[default]
    Inactive,
    Keyboard {
        action: &'static str,
        unsupported_key: bool,
    },
    Controller(usize),
    BrowserDirection(usize),
}

impl BindingCapture {
    fn keyboard(action: &'static str) -> Self {
        Self::Keyboard {
            action,
            unsupported_key: false,
        }
    }

    fn next_gamepad_control(self) -> Self {
        match self {
            Self::Controller(index) if index + 1 < controller::ACTIONS.len() => {
                Self::Controller(index + 1)
            }
            Self::BrowserDirection(index) if index + 1 < BROWSER_DIRECTIONS.len() => {
                Self::BrowserDirection(index + 1)
            }
            Self::Controller(_) | Self::BrowserDirection(_) => Self::Inactive,
            _ => self,
        }
    }
}

struct GamepadCapturePrompt {
    title: &'static str,
    control: &'static str,
    current: Cow<'static, str>,
    step: usize,
    total_steps: usize,
    input_hint: &'static str,
    release_hint: &'static str,
}

#[derive(Default)]
pub struct SettingsUi {
    selected: usize,
    capture: BindingCapture,
    suppress_controller_menu_edges: bool,
    volume_drag: Option<VolumeSlider>,
    audio_action: Option<SettingsAudioAction>,
    music_preview_focus: bool,
    pointer_left_down: bool,
    music_preview_stop_pending: bool,
    effects_preview_focus: bool,
    effects_preview_alarm: Option<u8>,
    pointer_activation: Option<usize>,
}

impl SettingsUi {
    pub fn new() -> Self {
        Self::default()
    }

    fn selected_row(&self) -> SettingsRow {
        ROWS[self.selected]
    }

    pub fn awaiting_binding(&self) -> bool {
        self.capture != BindingCapture::Inactive
    }

    pub fn awaiting_controller_binding(&self) -> bool {
        matches!(self.capture, BindingCapture::Controller(_))
    }

    pub fn awaiting_direction_binding(&self) -> bool {
        matches!(self.capture, BindingCapture::BrowserDirection(_))
    }

    pub fn take_controller_menu_edge_suppression(&mut self) -> bool {
        std::mem::take(&mut self.suppress_controller_menu_edges)
    }

    pub fn controller_state_row_selected(&self) -> bool {
        matches!(
            self.selected_row(),
            SettingsRow::ControllerInput | SettingsRow::RestoreDefaults
        )
    }

    pub fn key_with_runtime_controller(
        &mut self,
        key: KeyCode,
        settings: &mut Settings,
        controller_enabled: bool,
    ) -> SettingsCommand {
        if self.selected_row() == SettingsRow::ControllerInput
            && matches!(
                key,
                KeyCode::ArrowLeft
                    | KeyCode::ArrowRight
                    | KeyCode::Enter
                    | KeyCode::NumpadEnter
                    | KeyCode::Space
            )
        {
            // Classic changes the session global shown by the row. Preserve
            // the saved preference until the user actually toggles it.
            settings.controller_enabled = controller_enabled;
        }
        self.key(key, settings)
    }

    /// Activate a clicked row. Source checkboxes react to mouse press,
    /// setup buttons wait for an inside release, and sliders track while held.
    pub fn pointer_press(&mut self, x: f32, y: f32, settings: &mut Settings) -> SettingsCommand {
        if self.awaiting_binding() {
            return SettingsCommand::None;
        }
        self.pointer_left_down = true;
        self.pointer_activation = None;
        // A new mouse-down keeps a focused Classic slider in its held branch
        // until the next Step instead of taking the release/stop branch.
        if self.music_preview_focus {
            self.music_preview_stop_pending = false;
        }
        let Some(index) = settings_row_at(self.selected, x, y) else {
            return SettingsCommand::None;
        };
        let slot = index - visible_start(self.selected);
        let row = ROWS[index];
        if row.activates_on_release() {
            // Classic key/gamepad setup buttons and oOKButton wait for an
            // inside release; Mouse Leave cancels their pressed state. Keep
            // the current list window until release, otherwise selecting a
            // row near the bottom scrolls it away from the pointer.
            self.pointer_activation = Some(index);
            return SettingsCommand::None;
        }
        self.selected = index;
        if let SettingsRow::Volume(slider) = row {
            let track_y = ROW_TOP + slot as f32 * ROW_STEP + 9.0;
            if !(VOLUME_TRACK_X..=VOLUME_TRACK_X + VOLUME_TRACK_WIDTH).contains(&x)
                || !(track_y..track_y + 2.0).contains(&y)
            {
                return SettingsCommand::None;
            }
            self.volume_drag = Some(slider);
            match slider {
                VolumeSlider::Music => {
                    self.music_preview_focus = true;
                    self.music_preview_stop_pending = false;
                    self.audio_action = Some(SettingsAudioAction::PreviewCave);
                }
                VolumeSlider::Effects => {
                    // oSlider2 plays sndJump one simulation step after a click.
                    self.effects_preview_focus = true;
                    self.effects_preview_alarm = Some(1);
                }
            }
            return slider.set_from_pointer(x, settings);
        }
        self.adjust(settings, 1, true)
    }

    pub fn pointer_press_with_runtime_controller(
        &mut self,
        x: f32,
        y: f32,
        settings: &mut Settings,
        controller_enabled: bool,
    ) -> SettingsCommand {
        if self.awaiting_binding() {
            return SettingsCommand::None;
        }
        if settings_row_at(self.selected, x, y)
            .is_some_and(|index| ROWS[index] == SettingsRow::ControllerInput)
        {
            settings.controller_enabled = controller_enabled;
        }
        self.pointer_press(x, y, settings)
    }

    /// Update a source-style volume slider while the left mouse button is held.
    pub fn pointer_move(
        &mut self,
        x: f32,
        y: f32,
        left_down: bool,
        settings: &mut Settings,
    ) -> SettingsCommand {
        self.pointer_left_down = left_down;
        if left_down
            && self
                .pointer_activation
                .is_some_and(|index| settings_row_at(self.selected, x, y) != Some(index))
        {
            self.pointer_activation = None;
        }
        if left_down {
            self.music_preview_stop_pending = false;
        } else if self.music_preview_focus {
            self.music_preview_stop_pending = true;
        }
        let Some(slider) = self.volume_drag else {
            return SettingsCommand::None;
        };
        if !left_down {
            self.volume_drag = None;
            return SettingsCommand::None;
        }
        slider.set_from_pointer(x, settings)
    }

    /// Finish source-style setup and OK button clicks on an inside release.
    /// Moving outside the row or leaving the window first cancels activation.
    pub fn pointer_release(&mut self, x: f32, y: f32, settings: &mut Settings) -> SettingsCommand {
        self.pointer_left_down = false;
        let Some(index) = self.pointer_activation.take() else {
            return SettingsCommand::None;
        };
        if settings_row_at(self.selected, x, y) != Some(index) {
            return SettingsCommand::None;
        }
        self.selected = index;
        self.adjust(settings, 1, true)
    }

    /// Match the source Mouse Leave handlers for setup and OK buttons.
    pub fn pointer_leave(&mut self) {
        self.pointer_activation = None;
    }

    pub fn cancel_pointer(&mut self) {
        if self.music_preview_focus || self.volume_drag == Some(VolumeSlider::Music) {
            self.audio_action = Some(SettingsAudioAction::StopAllMusic);
        }
        self.music_preview_focus = false;
        self.pointer_left_down = false;
        self.music_preview_stop_pending = false;
        self.volume_drag = None;
        self.pointer_activation = None;
        self.effects_preview_focus = false;
        self.effects_preview_alarm = None;
    }

    pub fn take_audio_action(&mut self) -> Option<SettingsAudioAction> {
        self.audio_action.take()
    }

    /// Run the source music-slider Step once for each settings simulation tick.
    pub fn tick_music_preview(&mut self) -> bool {
        if !self.music_preview_stop_pending || self.pointer_left_down {
            return false;
        }
        self.music_preview_stop_pending = false;
        self.music_preview_focus = false;
        self.audio_action = Some(SettingsAudioAction::StopAllMusic);
        true
    }

    /// Advance the Classic effects-slider preview alarm by one game step.
    /// Alarm events run before the slider Step event, so a release observed
    /// since the preceding tick still permits a due preview before focus clears.
    pub fn tick_effects_preview(&mut self) -> bool {
        let play = match self.effects_preview_alarm {
            Some(remaining) if remaining > 1 => {
                self.effects_preview_alarm = Some(remaining - 1);
                false
            }
            Some(_) if self.effects_preview_focus => {
                self.effects_preview_alarm = Some(20);
                true
            }
            Some(_) => {
                self.effects_preview_alarm = None;
                false
            }
            None => false,
        };
        self.effects_preview_focus = self.volume_drag == Some(VolumeSlider::Effects);
        play
    }

    pub fn controller(
        &mut self,
        binding: impl Into<controller::Binding>,
        settings: &mut Settings,
    ) -> SettingsCommand {
        let binding = binding.into();
        let BindingCapture::Controller(index) = self.capture else {
            return SettingsCommand::None;
        };
        let (action, _, _) = controller::ACTIONS[index];
        settings
            .controller_bindings
            .insert(action.into(), binding.name().into());
        self.capture = self.capture.next_gamepad_control();
        SettingsCommand::Changed
    }

    pub fn controller_direction(
        &mut self,
        control: controller::BrowserGamepadControl,
        settings: &mut Settings,
    ) -> SettingsCommand {
        let BindingCapture::BrowserDirection(index) = self.capture else {
            return SettingsCommand::None;
        };
        settings.browser_direction_bindings.set(index, control);
        self.capture = self.capture.next_gamepad_control();
        SettingsCommand::Changed
    }

    #[cfg_attr(not(any(test, target_arch = "wasm32")), allow(dead_code))]
    pub fn begin_browser_direction_calibration(&mut self) {
        self.start_capture(BindingCapture::BrowserDirection(0));
    }

    fn start_capture(&mut self, capture: BindingCapture) {
        self.capture = capture;
        self.pointer_activation = None;
    }

    pub fn key(&mut self, key: KeyCode, settings: &mut Settings) -> SettingsCommand {
        match self.capture {
            BindingCapture::Inactive => {}
            BindingCapture::Keyboard { action, .. } => {
                return self.capture_keyboard_binding(action, key, settings);
            }
            BindingCapture::Controller(_) | BindingCapture::BrowserDirection(_) => {
                if key == KeyCode::Escape {
                    let was_controller = self.awaiting_controller_binding();
                    self.capture = self.capture.next_gamepad_control();
                    if was_controller && !self.awaiting_binding() {
                        // Classic consumes menu edges on the same Step that Escape
                        // skips the final controller slot. The host polls after
                        // the key event, so suppress its upcoming Start/Confirm.
                        self.suppress_controller_menu_edges = true;
                    }
                }
                return SettingsCommand::None;
            }
        }
        match key {
            KeyCode::Escape => SettingsCommand::Back,
            KeyCode::ArrowUp => {
                self.selected = (self.selected + ROWS.len() - 1) % ROWS.len();
                SettingsCommand::None
            }
            KeyCode::ArrowDown => {
                self.selected = (self.selected + 1) % ROWS.len();
                SettingsCommand::None
            }
            KeyCode::ArrowLeft => self.adjust(settings, -1, false),
            KeyCode::ArrowRight => self.adjust(settings, 1, false),
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
                self.adjust(settings, 1, true)
            }
            _ => SettingsCommand::None,
        }
    }

    fn capture_keyboard_binding(
        &mut self,
        action: &'static str,
        key: KeyCode,
        settings: &mut Settings,
    ) -> SettingsCommand {
        if key == KeyCode::Escape {
            self.capture = BindingCapture::Inactive;
            // Skipping follows Classic's capture order, which differs from the
            // visible row order. The port's Pause row has no Classic slot.
            let next_action = CLASSIC_KEY_ORDER
                .iter()
                .position(|key| *key == action)
                .and_then(|index| CLASSIC_KEY_ORDER.get(index + 1));
            if let Some(&next_action) = next_action {
                self.selected = key_binding_row(next_action);
                self.capture = BindingCapture::keyboard(next_action);
            }
            return SettingsCommand::None;
        }
        // Backspace and Delete are valid Classic bindings.
        if !crate::input::supported_key(key) {
            self.capture = BindingCapture::Keyboard {
                action,
                unsupported_key: true,
            };
            return SettingsCommand::None;
        }
        let value = crate::input::classic_key_binding_value(key);
        settings.bindings.insert(action.into(), value);
        self.capture = BindingCapture::Inactive;
        SettingsCommand::Changed
    }

    fn adjust(
        &mut self,
        settings: &mut Settings,
        direction: i32,
        confirm: bool,
    ) -> SettingsCommand {
        let row = self.selected_row();
        // Fullscreen needs keyboard confirmation and activates on mouse-down.
        if !confirm && (row == SettingsRow::Fullscreen || row.activates_on_release()) {
            return SettingsCommand::None;
        }
        match row {
            SettingsRow::Rules => {
                settings.rules = match settings.rules {
                    RulesPreset::Classic => RulesPreset::Assisted,
                    RulesPreset::Assisted => RulesPreset::Classic,
                };
            }
            SettingsRow::PixelSnap => settings.pixel_snap = !settings.pixel_snap,
            SettingsRow::Volume(slider) => {
                let value = slider.volume_mut(settings);
                *value = volume_step(*value, direction);
            }
            #[cfg(target_arch = "wasm32")]
            SettingsRow::BrowserPresentation => return SettingsCommand::None,
            #[cfg(not(target_arch = "wasm32"))]
            SettingsRow::Vsync => settings.vsync = !settings.vsync,
            SettingsRow::FrameCap => {
                let index = CAPS.iter().position(|cap| *cap == settings.frame_cap);
                let next = index.map_or(0, |index| {
                    (index as i32 + direction).rem_euclid(CAPS.len() as i32) as usize
                });
                settings.frame_cap = CAPS[next];
            }
            SettingsRow::Fullscreen => return SettingsCommand::Fullscreen,
            SettingsRow::DownToRun => settings.down_to_run = !settings.down_to_run,
            SettingsRow::ControllerInput => {
                settings.controller_enabled = !settings.controller_enabled
            }
            SettingsRow::GraphicsDetail => settings.graphics_high = !settings.graphics_high,
            SettingsRow::KeyBinding(action, _) => {
                self.start_capture(BindingCapture::keyboard(action));
                return SettingsCommand::None;
            }
            SettingsRow::ConfigureController => {
                self.start_capture(BindingCapture::Controller(0));
                return SettingsCommand::None;
            }
            #[cfg(target_arch = "wasm32")]
            SettingsRow::CalibrateDirections => {
                self.begin_browser_direction_calibration();
                return SettingsCommand::None;
            }
            SettingsRow::RestoreDefaults => *settings = Settings::default(),
            SettingsRow::Back => return SettingsCommand::Back,
        }
        SettingsCommand::Changed
    }

    pub(crate) fn draw(
        &self,
        atlas: &Atlas,
        quads: &mut Vec<DrawQuad>,
        settings: &Settings,
        runtime: SettingsRuntime,
    ) {
        scene::rect(quads, [0.0, 0.0, 320.0, 240.0], [0.01, 0.02, 0.04, 0.95]);
        scene::rect(quads, [8.0, 8.0, 304.0, 224.0], [0.05, 0.07, 0.11, 1.0]);
        scene::text(quads, atlas, "SETTINGS", 18.0, 18.0, 1.0, GOLD);
        scene::text(
            quads,
            atlas,
            &format!("{} / {}", self.selected + 1, ROWS.len()),
            242.0,
            20.0,
            0.75,
            MUTED,
        );
        let start = visible_start(self.selected);
        for (slot, &row) in ROWS[start..start + VISIBLE].iter().enumerate() {
            let y = 42.0 + slot as f32 * ROW_STEP;
            let selected = start + slot == self.selected;
            if selected {
                scene::rect(quads, [14.0, y - 3.0, 292.0, 12.0], [0.2, 0.22, 0.29, 1.0]);
            }
            let (label, value) = row.display(settings, runtime);
            let value = if selected && matches!(self.capture, BindingCapture::Keyboard { .. }) {
                "PRESS A KEY...".into()
            } else {
                value
            };
            let color = if selected { GOLD } else { WHITE };
            scene::text(quads, atlas, label, 20.0, y, 0.75, color);
            scene::text(quads, atlas, &short(&value, 25), 150.0, y, 0.75, color);
            if let SettingsRow::Volume(slider) = row {
                scene::rect(
                    quads,
                    [VOLUME_TRACK_X, y + 6.0, VOLUME_TRACK_WIDTH, 2.0],
                    [0.20, 0.24, 0.31, 1.0],
                );
                scene::rect(
                    quads,
                    [
                        VOLUME_TRACK_X,
                        y + 6.0,
                        VOLUME_TRACK_WIDTH * classic_volume_progress(slider.volume(settings)),
                        2.0,
                    ],
                    if selected { GOLD } else { MUTED },
                );
            }
        }
        scene::text(
            quads,
            atlas,
            self.selected_row().hint(),
            18.0,
            199.0,
            0.75,
            MUTED,
        );
        let (primary_hint, secondary_hint, primary_color) = match self.capture {
            BindingCapture::Keyboard {
                unsupported_key, ..
            } => (
                if unsupported_key {
                    "UNSUPPORTED KEY. TRY ANOTHER."
                } else {
                    "PRESS A KEY. ESC: KEEP SAME."
                },
                "ESC KEEPS THIS KEY AND SKIPS TO THE NEXT SLOT.",
                GOLD,
            ),
            _ => (
                "UP / DOWN: SELECT. LEFT / RIGHT: CHANGE.",
                "CLICK: ACTIVATE. ENTER: CHOOSE. ESC: BACK.",
                MUTED,
            ),
        };
        scene::text(quads, atlas, primary_hint, 18.0, 211.0, 0.75, primary_color);
        scene::text(quads, atlas, secondary_hint, 18.0, 223.0, 0.75, MUTED);

        let prompt = match self.capture {
            BindingCapture::Controller(index) => {
                let (action, control, default) = controller::ACTIONS[index];
                let current = settings
                    .controller_bindings
                    .get(action)
                    .and_then(|value| controller::parse_binding(value))
                    .unwrap_or(controller::Binding::Button(default));
                GamepadCapturePrompt {
                    title: "PRESS BUTTON FOR",
                    control,
                    current: current.label().into(),
                    step: index + 1,
                    total_steps: controller::ACTIONS.len(),
                    input_hint: "ESC TO KEEP SAME",
                    release_hint: "RELEASE ALL CONTROLS BEFORE NEXT BUTTON.",
                }
            }
            BindingCapture::BrowserDirection(index) => GamepadCapturePrompt {
                title: "MOVE INPUT FOR",
                control: BROWSER_DIRECTIONS[index],
                current: settings
                    .browser_direction_bindings
                    .get(index)
                    .map_or(Cow::Borrowed("UNBOUND"), |control| {
                        Cow::Owned(control.label())
                    }),
                step: index + 1,
                total_steps: BROWSER_DIRECTIONS.len(),
                input_hint: "MOVE ONE DIRECTION. ESC TO KEEP.",
                release_hint: "RELEASE ALL CONTROLS BEFORE NEXT DIRECTION.",
            },
            _ => return,
        };
        scene::rect(quads, [20.0, 66.0, 280.0, 112.0], [0.02, 0.03, 0.06, 1.0]);
        scene::text(quads, atlas, prompt.title, 32.0, 78.0, 1.0, GOLD);
        scene::text(quads, atlas, prompt.control, 32.0, 96.0, 1.0, WHITE);
        scene::text(
            quads,
            atlas,
            &format!(
                "{} / {}   CURRENT: {}",
                prompt.step, prompt.total_steps, prompt.current
            ),
            32.0,
            116.0,
            0.75,
            MUTED,
        );
        scene::text(quads, atlas, prompt.input_hint, 32.0, 138.0, 0.75, WHITE);
        scene::text(quads, atlas, prompt.release_hint, 32.0, 158.0, 0.75, MUTED);
        if !runtime.controller_connected {
            // Classic oJoyConfig checks joystick_exists(1) for this warning.
            scene::text(
                quads,
                atlas,
                "NO GAMEPAD FOUND!",
                32.0,
                171.0,
                0.75,
                [1.0, 0.0, 0.0, 1.0],
            );
        }
    }
}

fn visible_start(selected: usize) -> usize {
    selected
        .saturating_sub(VISIBLE / 2)
        .min(ROWS.len() - VISIBLE)
}

fn settings_row_at(selected: usize, x: f32, y: f32) -> Option<usize> {
    if !(ROW_X..ROW_X + ROW_WIDTH).contains(&x) || y < ROW_TOP {
        return None;
    }
    let slot = ((y - ROW_TOP) / ROW_STEP) as usize;
    let row_top = ROW_TOP + slot as f32 * ROW_STEP;
    if slot >= VISIBLE || y >= row_top + ROW_HEIGHT {
        return None;
    }
    Some(visible_start(selected) + slot)
}

fn key_binding_row(action: &str) -> usize {
    ROWS.iter()
        .position(
            |row| matches!(row, SettingsRow::KeyBinding(candidate, _) if *candidate == action),
        )
        .expect("keyboard actions have visible settings rows")
}

fn volume_step(value: f32, direction: i32) -> f32 {
    if value <= 0.0 && direction < 0 {
        return 0.0;
    }
    let level = (classic_volume_level(value) + direction).clamp(0, classic_volume::MAX_LEVEL);
    classic_volume::value_from_level(level as f32)
}

fn classic_volume_level(value: f32) -> i32 {
    if value <= 0.0 {
        return 0;
    }
    (classic_volume::level_from_value(value.clamp(classic_volume::FLOOR, 1.0)).round() as i32)
        .clamp(0, classic_volume::MAX_LEVEL)
}

fn classic_volume_progress(value: f32) -> f32 {
    classic_volume_level(value) as f32 / classic_volume::MAX_LEVEL as f32
}

fn classic_volume_percent(value: f32) -> u32 {
    (value.clamp(0.0, 1.0) * 100.0).round() as u32
}

fn short(value: &str, length: usize) -> String {
    if value.chars().count() <= length {
        value.into()
    } else {
        format!("{}...", value.chars().take(length - 3).collect::<String>())
    }
}

// Share real row positions with host navigation tests without exposing a
// production API or skipping ordinary menu key handling.
#[cfg(test)]
pub(crate) mod test_rows {
    use super::{ROWS, SettingsRow};

    macro_rules! row_index {
        ($pattern:pat) => {{
            let mut index = 0;
            while !matches!(ROWS[index], $pattern) {
                index += 1;
            }
            index
        }};
    }

    pub(crate) const FIRST_BINDING: usize = row_index!(SettingsRow::KeyBinding(..));
    pub(crate) const CONFIGURE_CONTROLLER: usize = row_index!(SettingsRow::ConfigureController);
}

#[cfg(test)]
mod tests {
    use super::test_rows::{CONFIGURE_CONTROLLER, FIRST_BINDING};
    use super::*;

    fn row_index(row: SettingsRow) -> usize {
        ROWS.iter().position(|&candidate| candidate == row).unwrap()
    }

    fn row(row: SettingsRow, settings: &Settings) -> (&'static str, String) {
        row.display(settings, runtime(settings))
    }

    fn runtime(settings: &Settings) -> SettingsRuntime {
        SettingsRuntime {
            fullscreen: settings.fullscreen,
            controller_enabled: settings.controller_enabled,
            controller_connected: true,
        }
    }

    fn enter_controller_wizard(menu: &mut SettingsUi, settings: &mut Settings) {
        for _ in 0..CONFIGURE_CONTROLLER {
            assert_eq!(
                menu.key(KeyCode::ArrowDown, settings),
                SettingsCommand::None
            );
        }
        assert_eq!(menu.key(KeyCode::Enter, settings), SettingsCommand::None);
        assert!(menu.awaiting_controller_binding());
        assert!(menu.awaiting_binding());
    }

    #[test]
    fn controller_wizard_captures_defaults_in_source_order_and_returns_to_menu() {
        let mut menu = SettingsUi::new();
        let mut settings = Settings::default();
        let keyboard = settings.bindings.clone();
        let defaults = settings.controller_bindings.clone();
        enter_controller_wizard(&mut menu, &mut settings);
        for (index, (action, _, button)) in crate::controller::ACTIONS.iter().enumerate() {
            assert_eq!(
                menu.controller(*button, &mut settings),
                SettingsCommand::Changed
            );
            assert_eq!(
                settings.controller_bindings[*action],
                crate::controller::Binding::Button(*button).name()
            );
            assert_eq!(
                menu.awaiting_controller_binding(),
                index + 1 < crate::controller::ACTIONS.len()
            );
        }
        assert!(!menu.awaiting_binding());
        assert_eq!(settings.controller_bindings, defaults);
        assert_eq!(settings.bindings, keyboard);
        settings.controller_bindings.clear();
        menu.key(KeyCode::ArrowDown, &mut settings);
        assert_eq!(
            menu.key(KeyCode::Enter, &mut settings),
            SettingsCommand::Changed
        );
        assert_eq!(settings.controller_bindings, defaults);
        menu.key(KeyCode::ArrowDown, &mut settings);
        assert_eq!(
            menu.key(KeyCode::Enter, &mut settings),
            SettingsCommand::Back
        );
    }

    #[test]
    fn controller_wizard_keeps_native_trigger_axis_distinct_from_trigger_button() {
        let mut menu = SettingsUi {
            capture: BindingCapture::Controller(0),
            ..SettingsUi::default()
        };
        let mut settings = Settings::default();
        assert_eq!(
            menu.controller(
                crate::controller::Binding::TriggerAxis(crate::controller::TriggerAxis::Left),
                &mut settings,
            ),
            SettingsCommand::Changed
        );
        assert_eq!(settings.controller_bindings["jump"], "LeftTriggerAxis");
        assert_eq!(
            crate::controller::parse_binding(&settings.controller_bindings["jump"]),
            Some(crate::controller::Binding::TriggerAxis(
                crate::controller::TriggerAxis::Left
            ))
        );
        assert_eq!(
            crate::controller::Binding::Button(crate::controller::Button::LeftTrigger).name(),
            "LeftTriggerButton"
        );
    }

    #[test]
    fn controller_wizard_shows_source_warning_only_without_a_connected_gamepad() {
        let atlas = Atlas::load().unwrap();
        let mut menu = SettingsUi::new();
        let mut settings = Settings::default();
        enter_controller_wizard(&mut menu, &mut settings);
        let warning = atlas
            .sprite("sFontSmall", ('N' as u32 - 32) as f64)
            .unwrap();

        let mut without_gamepad = Vec::new();
        menu.draw(
            &atlas,
            &mut without_gamepad,
            &settings,
            SettingsRuntime {
                controller_connected: false,
                ..runtime(&settings)
            },
        );
        let warning_glyphs: Vec<_> = without_gamepad
            .iter()
            .filter(|quad| quad.rect[1] == 171.0 && quad.color == [1.0, 0.0, 0.0, 1.0])
            .collect();
        assert_eq!(warning_glyphs.len(), "NO GAMEPAD FOUND!".len());
        assert!(warning_glyphs.iter().any(|quad| quad.uv == warning.uv));

        let mut with_gamepad = Vec::new();
        menu.draw(&atlas, &mut with_gamepad, &settings, runtime(&settings));
        assert!(
            !with_gamepad
                .iter()
                .any(|quad| quad.rect[1] == 171.0 && quad.color == [1.0, 0.0, 0.0, 1.0])
        );
    }

    #[test]
    fn browser_direction_wizard_captures_four_raw_controls_and_escape_keeps_current() {
        let mut menu = SettingsUi::new();
        let mut settings = Settings::default();
        menu.begin_browser_direction_calibration();
        let controls = [
            crate::controller::BrowserGamepadControl::Axis {
                index: 2,
                positive: false,
            },
            crate::controller::BrowserGamepadControl::Axis {
                index: 2,
                positive: true,
            },
            crate::controller::BrowserGamepadControl::Button { index: 17 },
            crate::controller::BrowserGamepadControl::Button { index: 18 },
        ];
        for (index, control) in controls.into_iter().enumerate() {
            assert!(menu.awaiting_binding() && menu.awaiting_direction_binding());
            assert_eq!(
                menu.controller_direction(control, &mut settings),
                SettingsCommand::Changed
            );
            assert_eq!(
                menu.awaiting_direction_binding(),
                index + 1 < controls.len()
            );
        }
        assert_eq!(
            settings.browser_direction_bindings.get(0),
            Some(controls[0])
        );
        assert_eq!(
            settings.browser_direction_bindings.get(1),
            Some(controls[1])
        );
        assert_eq!(
            settings.browser_direction_bindings.get(2),
            Some(controls[2])
        );
        assert_eq!(
            settings.browser_direction_bindings.get(3),
            Some(controls[3])
        );

        menu.begin_browser_direction_calibration();
        assert_eq!(
            menu.key(KeyCode::Escape, &mut settings),
            SettingsCommand::None
        );
        assert_eq!(menu.capture, BindingCapture::BrowserDirection(1));
        assert_eq!(
            settings.browser_direction_bindings.get(0),
            Some(controls[0])
        );
    }

    #[test]
    fn controller_input_toggle_starts_off_and_changes_the_saved_setting() {
        let mut menu = SettingsUi::new();
        let mut settings = Settings::default();
        assert!(!settings.controller_enabled);
        assert_eq!(
            row(SettingsRow::ControllerInput, &settings),
            ("GAMEPAD INPUT", "OFF".to_owned())
        );

        for _ in 0..row_index(SettingsRow::ControllerInput) {
            assert_eq!(
                menu.key(KeyCode::ArrowDown, &mut settings),
                SettingsCommand::None
            );
        }
        assert_eq!(
            menu.key(KeyCode::Enter, &mut settings),
            SettingsCommand::Changed
        );
        assert!(settings.controller_enabled);
        assert_eq!(row(SettingsRow::ControllerInput, &settings).1, "ON");
        assert_eq!(
            menu.key(KeyCode::ArrowLeft, &mut settings),
            SettingsCommand::Changed
        );
        assert!(!settings.controller_enabled);
        assert_eq!(row(SettingsRow::ControllerInput, &settings).1, "OFF");
    }

    #[test]
    fn runtime_controller_startup_state_preserves_saved_preference_until_changed() {
        let mut menu = SettingsUi::new();
        let mut settings = Settings::default();
        settings.controller_enabled = true;
        let session_enabled = false;

        menu.key_with_runtime_controller(KeyCode::ArrowRight, &mut settings, session_enabled);
        assert!(
            settings.controller_enabled,
            "ordinary settings edits preserve the saved preference"
        );

        for _ in 0..row_index(SettingsRow::ControllerInput) {
            menu.key_with_runtime_controller(KeyCode::ArrowDown, &mut settings, session_enabled);
        }
        assert!(menu.controller_state_row_selected());
        assert_eq!(
            menu.key_with_runtime_controller(KeyCode::Enter, &mut settings, session_enabled),
            SettingsCommand::Changed
        );
        assert!(
            settings.controller_enabled,
            "the row toggles from the displayed session state"
        );

        assert_eq!(
            menu.key_with_runtime_controller(KeyCode::ArrowRight, &mut settings, true),
            SettingsCommand::Changed
        );
        assert!(!settings.controller_enabled);
        assert!(menu.controller_state_row_selected());
    }

    #[test]
    fn controller_wizard_ignores_keyboard_and_escape_keeps_each_saved_mapping() {
        let mut menu = SettingsUi::new();
        let mut settings = Settings::default();
        let original = settings.controller_bindings.clone();
        let keyboard = settings.bindings.clone();
        enter_controller_wizard(&mut menu, &mut settings);
        for index in 0..crate::controller::ACTIONS.len() {
            for key in [
                KeyCode::Enter,
                KeyCode::NumpadEnter,
                KeyCode::Space,
                KeyCode::ArrowUp,
                KeyCode::ArrowDown,
                KeyCode::ArrowLeft,
                KeyCode::ArrowRight,
                KeyCode::Delete,
                KeyCode::Backspace,
                KeyCode::KeyA,
                KeyCode::F4,
            ] {
                assert_eq!(menu.key(key, &mut settings), SettingsCommand::None);
                assert_eq!(menu.capture, BindingCapture::Controller(index));
            }
            assert_eq!(
                menu.key(KeyCode::Escape, &mut settings),
                SettingsCommand::None
            );
            assert_eq!(
                menu.awaiting_controller_binding(),
                index + 1 < crate::controller::ACTIONS.len()
            );
            assert_eq!(settings.controller_bindings, original);
            assert_eq!(settings.bindings, keyboard);
        }
        assert!(!menu.awaiting_binding());
        assert!(menu.take_controller_menu_edge_suppression());
        assert!(!menu.take_controller_menu_edge_suppression());
        assert_eq!(
            menu.key(KeyCode::Escape, &mut settings),
            SettingsCommand::Back
        );
    }

    #[test]
    fn controller_wizard_accepts_duplicates_and_ignores_buttons_outside_capture() {
        let mut menu = SettingsUi::new();
        let mut settings = Settings::default();
        let button = crate::controller::ACTIONS[0].2;
        let original = settings.controller_bindings.clone();
        assert_eq!(
            menu.controller(button, &mut settings),
            SettingsCommand::None
        );
        assert_eq!(settings.controller_bindings, original);
        enter_controller_wizard(&mut menu, &mut settings);
        for (action, _, _) in crate::controller::ACTIONS.iter().take(2) {
            assert_eq!(
                menu.controller(button, &mut settings),
                SettingsCommand::Changed
            );
            assert_eq!(
                settings.controller_bindings[*action],
                crate::controller::Binding::Button(button).name()
            );
        }
        for _ in 2..crate::controller::ACTIONS.len() {
            menu.key(KeyCode::Escape, &mut settings);
        }
        assert!(!menu.awaiting_binding());
        let saved = settings.controller_bindings.clone();
        assert_eq!(
            menu.controller(button, &mut settings),
            SettingsCommand::None
        );
        assert_eq!(settings.controller_bindings, saved);
        assert_eq!(
            row(SettingsRow::ConfigureController, &settings).0,
            "CONFIGURE CONTROLLER"
        );
        assert_eq!(
            row(SettingsRow::RestoreDefaults, &settings).0,
            "RESTORE DEFAULTS"
        );
        assert_eq!(row(SettingsRow::Back, &settings).0, "BACK");
    }

    #[test]
    // Classic's oKeyConfig Key any key event excludes only vk_escape; its
    // control capture can therefore bind Backspace and Delete as gameplay keys.
    fn bindings_match_classic_capture_for_backspace_and_delete() {
        let mut menu = SettingsUi::new();
        let mut settings = Settings::default();
        for (index, &row) in ROWS.iter().enumerate() {
            let SettingsRow::KeyBinding(action, _) = row else {
                continue;
            };
            menu.selected = index;
            assert_eq!(
                menu.key(KeyCode::Enter, &mut settings),
                SettingsCommand::None
            );
            assert!(menu.awaiting_binding());
            assert_eq!(
                menu.key(KeyCode::F35, &mut settings),
                SettingsCommand::Changed
            );
            assert!(!menu.awaiting_binding());
            assert_eq!(settings.bindings[action], "F35");
            menu.key(KeyCode::Enter, &mut settings);
            assert_eq!(
                menu.key(KeyCode::ArrowUp, &mut settings),
                SettingsCommand::Changed
            );
            assert_eq!(settings.bindings[action], "ArrowUp");
            assert!(!menu.awaiting_binding());
            menu.key(KeyCode::Enter, &mut settings);
            assert_eq!(
                menu.key(KeyCode::Backspace, &mut settings),
                SettingsCommand::Changed
            );
            assert_eq!(settings.bindings[action], "Backspace");
            let mut input = crate::input::InputState::default();
            input.set_bindings(&settings.bindings);
            assert!(crate::input::supported_key(KeyCode::Backspace));
            if action != "pause" {
                assert!(input.action_key(action, KeyCode::Backspace));
            }
            menu.key(KeyCode::Enter, &mut settings);
            assert_eq!(
                menu.key(KeyCode::Delete, &mut settings),
                SettingsCommand::Changed
            );
            assert_eq!(settings.bindings[action], "Delete");
            let mut input = crate::input::InputState::default();
            input.set_bindings(&settings.bindings);
            assert!(crate::input::supported_key(KeyCode::Delete));
            if action != "pause" {
                assert!(input.action_key(action, KeyCode::Delete));
            }
        }
        let mut save = crate::storage::SaveData::default();
        save.settings = settings;
        let reopened = crate::storage::SaveData::from_json(&save.to_json().unwrap()).unwrap();
        for &row in ROWS {
            if let SettingsRow::KeyBinding(action, _) = row {
                assert_eq!(reopened.settings.bindings[action], "Delete");
            }
        }
        save.settings
            .bindings
            .insert("attack".into(), "Backspace".into());
        let reopened = crate::storage::SaveData::from_json(&save.to_json().unwrap()).unwrap();
        assert_eq!(reopened.settings.bindings["attack"], "Backspace");
    }

    #[test]
    // Classic oKeyConfig increments `status` after every Key any key event,
    // including Escape; Escape skips the current assignment without changing it.
    fn escape_skips_unchanged_classic_binding_and_advances_capture_status() {
        let mut menu = SettingsUi::new();
        let mut settings = Settings::default();

        for (index, action) in CLASSIC_KEY_ORDER.iter().enumerate() {
            if index == 0 {
                menu.selected = key_binding_row(action);
                menu.key(KeyCode::Enter, &mut settings);
            }
            let old = settings.bindings[*action].clone();
            assert_eq!(
                menu.key(KeyCode::Escape, &mut settings),
                SettingsCommand::None
            );
            assert_eq!(settings.bindings[*action], old);
            if let Some(&next_action) = CLASSIC_KEY_ORDER.get(index + 1) {
                assert_eq!(menu.selected, key_binding_row(next_action));
                assert_eq!(menu.capture, BindingCapture::keyboard(next_action));
            } else {
                assert!(!menu.awaiting_binding());
            }
        }
    }

    #[test]
    fn rebinding_up_changes_the_classic_door_control() {
        let mut menu = SettingsUi::new();
        let mut settings = Settings::default();
        menu.selected = key_binding_row("up");

        assert_eq!(
            menu.key(KeyCode::Enter, &mut settings),
            SettingsCommand::None
        );
        assert_eq!(
            menu.key(KeyCode::KeyI, &mut settings),
            SettingsCommand::Changed
        );
        assert_eq!(settings.bindings["up"], "KeyI");
        assert!(!settings.bindings.contains_key("exit"));

        let mut input = crate::input::InputState::default();
        input.set_bindings(&settings.bindings);
        input.key(KeyCode::ArrowUp, true, false);
        let stale_key = input.take_tick();
        assert!(!stale_key.up);
        input.key(KeyCode::ArrowUp, false, false);
        input.key(KeyCode::KeyI, true, false);
        let rebound_key = input.take_tick();
        assert!(rebound_key.up && rebound_key.up_pressed);
    }

    #[test]
    fn capturing_a_modifier_binds_both_physical_sides() {
        for (value, label) in [
            (" ShiftRight, ShiftLeft, ShiftRight ", "SHIFT"),
            ("ControlRight", "CTRL"),
            ("AltRight,AltRight", "ALT"),
            ("shiftLeft", "shiftLeft"),
            ("ShiftLeft,AltRight", "ShiftLeft,AltRight"),
            ("ShiftLeft,,ShiftRight", "ShiftLeft,,ShiftRight"),
        ] {
            assert_eq!(saved_keyboard_binding_label(value), label);
        }

        for (action, captured, expected) in [
            ("jump", KeyCode::ShiftLeft, "ShiftLeft,ShiftRight"),
            ("attack", KeyCode::ControlRight, "ControlLeft,ControlRight"),
            ("bomb", KeyCode::AltLeft, "AltLeft,AltRight"),
        ] {
            let mut menu = SettingsUi::new();
            let mut settings = Settings::default();
            menu.selected = key_binding_row(action);
            assert_eq!(
                menu.key(KeyCode::Enter, &mut settings),
                SettingsCommand::None
            );
            assert_eq!(menu.key(captured, &mut settings), SettingsCommand::Changed);
            assert_eq!(settings.bindings[action], expected);
            assert_eq!(
                row(menu.selected_row(), &settings).1,
                match expected {
                    "ShiftLeft,ShiftRight" => "SHIFT",
                    "ControlLeft,ControlRight" => "CTRL",
                    _ => "ALT",
                }
            );
        }
    }

    #[test]
    fn presentation_options_and_volume_limits_are_selectable() {
        let mut menu = SettingsUi::new();
        let mut settings = Settings::default();
        menu.key(KeyCode::ArrowRight, &mut settings);
        assert_eq!(settings.rules, RulesPreset::Assisted);
        menu.selected = row_index(SettingsRow::PixelSnap);
        menu.key(KeyCode::Enter, &mut settings);
        assert!(settings.pixel_snap);
        menu.selected = row_index(SettingsRow::Volume(VolumeSlider::Music));
        for _ in 0..20 {
            menu.key(KeyCode::ArrowRight, &mut settings);
        }
        assert_eq!(settings.music_volume, 1.0);
        for _ in 0..20 {
            menu.key(KeyCode::ArrowLeft, &mut settings);
        }
        assert_eq!(classic_volume_level(settings.music_volume), 0);
        assert_eq!(settings.music_volume, classic_volume::FLOOR);
        menu.selected = row_index(SettingsRow::FrameCap);
        for cap in CAPS.into_iter().cycle().skip(1).take(5) {
            menu.key(KeyCode::ArrowRight, &mut settings);
            assert_eq!(settings.frame_cap, cap);
        }
        menu.selected = row_index(SettingsRow::Fullscreen);
        assert_eq!(
            menu.key(KeyCode::ArrowRight, &mut settings),
            SettingsCommand::None
        );
        assert_eq!(
            menu.key(KeyCode::Enter, &mut settings),
            SettingsCommand::Fullscreen
        );
    }

    #[test]
    fn source_volume_levels_round_trip_and_report_slider_progress() {
        assert_eq!(classic_volume_level(Settings::default().music_volume), 15);
        assert_eq!(classic_volume_percent(Settings::default().music_volume), 87);
        assert_eq!(
            classic_volume_progress(Settings::default().music_volume),
            15.0 / 18.0
        );
        assert_eq!(
            row(
                SettingsRow::Volume(VolumeSlider::Music),
                &Settings::default()
            )
            .1,
            "87%"
        );
        for level in 0..=classic_volume::MAX_LEVEL {
            let value = classic_volume::value_from_level(level as f32);
            assert_eq!(classic_volume_level(value), level);
            assert_eq!(classic_volume_progress(value), level as f32 / 18.0);
        }

        let mut settings = Settings::default();
        let mut menu = SettingsUi::new();
        menu.selected = row_index(SettingsRow::Volume(VolumeSlider::Music));
        let music_track_y = ROW_TOP + 2.0 * ROW_STEP + 9.0;
        menu.pointer_press(VOLUME_TRACK_X, music_track_y, &mut settings);
        assert_eq!(classic_volume_level(settings.music_volume), 1);
        menu.pointer_move(VOLUME_TRACK_X, music_track_y, false, &mut settings);
        menu.take_audio_action();

        menu.key(KeyCode::ArrowRight, &mut settings);
        assert_eq!(classic_volume_level(settings.music_volume), 2);
        menu.key(KeyCode::ArrowLeft, &mut settings);
        assert_eq!(classic_volume_level(settings.music_volume), 1);
    }

    #[test]
    fn fullscreen_row_reports_the_actual_display_state() {
        let mut settings = Settings::default();
        let mut actual = runtime(&settings);
        actual.fullscreen = false;
        assert_eq!(
            SettingsRow::Fullscreen.display(&settings, actual),
            ("FULLSCREEN", "OFF".to_owned())
        );
        actual.fullscreen = true;
        assert_eq!(
            SettingsRow::Fullscreen.display(&settings, actual),
            ("FULLSCREEN", "ON".to_owned())
        );
        settings.fullscreen = false;
        assert_eq!(
            SettingsRow::Fullscreen.display(&settings, actual),
            ("FULLSCREEN", "ON".to_owned()),
            "the browser's user-gesture gate can defer the saved preference"
        );
    }

    #[test]
    fn pointer_clicks_hit_visible_rows_and_match_the_settings_actions() {
        let mut menu = SettingsUi::new();
        let mut settings = Settings::default();

        assert_eq!(
            menu.pointer_press(100.0, 55.0, &mut settings),
            SettingsCommand::Changed
        );
        assert!(settings.pixel_snap);
        assert_eq!(
            menu.pointer_press(10.0, 55.0, &mut settings),
            SettingsCommand::None
        );
        assert_eq!(
            menu.pointer_press(100.0, 52.0, &mut settings),
            SettingsCommand::None
        );

        assert_eq!(
            menu.pointer_press(100.0, 123.0 + 3.0, &mut settings),
            SettingsCommand::Fullscreen
        );
        menu.selected = row_index(SettingsRow::Back);
        let back_y = ROW_TOP + (VISIBLE - 1) as f32 * ROW_STEP + 3.0;
        assert_eq!(
            menu.pointer_press(100.0, back_y, &mut settings),
            SettingsCommand::None
        );
        assert_eq!(
            menu.pointer_release(100.0, back_y, &mut settings),
            SettingsCommand::Back
        );
    }

    #[test]
    fn setup_and_back_rows_require_an_inside_release_and_cancel_after_drag_out() {
        let mut settings = Settings::default();
        let back = row_index(SettingsRow::Back);
        for index in [FIRST_BINDING, CONFIGURE_CONTROLLER, back] {
            let mut menu = SettingsUi::new();
            menu.selected = index;
            let slot = index - visible_start(index);
            let y = ROW_TOP + slot as f32 * ROW_STEP + 3.0;

            assert_eq!(
                menu.pointer_press(100.0, y, &mut settings),
                SettingsCommand::None,
                "row {index} remains armed until release"
            );
            assert_eq!(
                menu.pointer_move(310.0, y, true, &mut settings),
                SettingsCommand::None,
                "dragging outside row {index} cancels the press"
            );
            assert_eq!(
                menu.pointer_move(100.0, y, true, &mut settings),
                SettingsCommand::None,
                "re-entering row {index} does not re-arm it"
            );
            assert_eq!(
                menu.pointer_release(100.0, y, &mut settings),
                SettingsCommand::None,
                "release after leaving row {index} is inert"
            );
            assert!(!menu.awaiting_binding());

            assert_eq!(
                menu.pointer_press(100.0, y, &mut settings),
                SettingsCommand::None
            );
            assert_eq!(
                menu.pointer_move(100.0, y, false, &mut settings),
                SettingsCommand::None,
                "the host updates pointer state before delivering release"
            );
            let released = menu.pointer_release(100.0, y, &mut settings);
            if index == back {
                assert_eq!(released, SettingsCommand::Back);
                assert!(!menu.awaiting_binding());
            } else {
                assert_eq!(released, SettingsCommand::None);
                assert!(menu.awaiting_binding(), "row {index} starts capture");
                assert_eq!(
                    menu.awaiting_controller_binding(),
                    index == CONFIGURE_CONTROLLER
                );
            }
        }
    }

    #[test]
    fn bottom_visible_setup_row_does_not_scroll_away_before_release() {
        let mut menu = SettingsUi::new();
        let mut settings = Settings::default();
        let index = FIRST_BINDING;
        let y = ROW_TOP + (index - visible_start(menu.selected)) as f32 * ROW_STEP + 3.0;

        assert_eq!(settings_row_at(menu.selected, 100.0, y), Some(index));
        assert_eq!(
            menu.pointer_press(100.0, y, &mut settings),
            SettingsCommand::None
        );
        assert_eq!(
            visible_start(menu.selected),
            0,
            "hold the initial row window"
        );
        assert_eq!(
            menu.pointer_release(100.0, y, &mut settings),
            SettingsCommand::None
        );
        assert_eq!(menu.selected, index);
        assert!(menu.awaiting_binding(), "activate the clicked key row");
    }

    #[test]
    fn music_slider_stops_preview_on_the_next_source_step_after_release() {
        let mut menu = SettingsUi::new();
        let mut settings = Settings::default();
        let music_label_y = ROW_TOP + 2.0 * ROW_STEP + 3.0;
        let music_track_y = ROW_TOP + 2.0 * ROW_STEP + 9.0;

        assert_eq!(
            menu.pointer_press(100.0, music_label_y, &mut settings),
            SettingsCommand::None
        );
        assert_eq!(
            menu.pointer_press(253.0, music_label_y, &mut settings),
            SettingsCommand::None
        );
        assert_eq!(settings.music_volume, Settings::default().music_volume);
        assert_eq!(
            menu.pointer_press(253.0, music_track_y, &mut settings),
            SettingsCommand::Changed
        );
        assert_eq!(classic_volume_level(settings.music_volume), 9);
        assert_eq!(classic_volume_percent(settings.music_volume), 60);
        assert_eq!(
            menu.take_audio_action(),
            Some(SettingsAudioAction::PreviewCave)
        );
        assert_eq!(
            menu.pointer_move(296.0, music_track_y, true, &mut settings),
            SettingsCommand::Changed
        );
        assert_eq!(settings.music_volume, 1.0);
        assert_eq!(
            menu.pointer_move(210.0, music_track_y, false, &mut settings),
            SettingsCommand::None
        );
        assert_eq!(
            menu.take_audio_action(),
            None,
            "release is only an input edge"
        );
        assert!(menu.tick_music_preview());
        assert_eq!(
            menu.take_audio_action(),
            Some(SettingsAudioAction::StopAllMusic)
        );
        assert!(!menu.tick_music_preview());
        assert_eq!(
            menu.pointer_move(210.0, music_track_y, true, &mut settings),
            SettingsCommand::None
        );
        assert_eq!(settings.music_volume, 1.0);
    }

    #[test]
    fn effects_slider_plays_jump_preview_on_source_alarm_cadence_until_release() {
        let mut menu = SettingsUi::new();
        let mut settings = Settings::default();
        let effects_track_y = ROW_TOP + 3.0 * ROW_STEP + 9.0;

        assert_eq!(
            menu.pointer_press(253.0, effects_track_y, &mut settings),
            SettingsCommand::Changed
        );
        assert_eq!(menu.take_audio_action(), None);
        assert!(
            menu.tick_effects_preview(),
            "source alarm starts at one step"
        );
        for _ in 0..19 {
            assert!(!menu.tick_effects_preview());
        }
        assert!(
            menu.tick_effects_preview(),
            "source alarm rearms for 20 steps"
        );

        assert_eq!(
            menu.pointer_move(253.0, effects_track_y, false, &mut settings),
            SettingsCommand::None
        );
        for _ in 0..20 {
            assert!(!menu.tick_effects_preview());
        }
        assert!(!menu.tick_effects_preview());
        assert!(!menu.tick_effects_preview(), "released slider stays quiet");
    }

    #[test]
    fn repressed_music_slider_cancels_pending_source_step_stop() {
        let mut menu = SettingsUi::new();
        let mut settings = Settings::default();
        let music_track_y = ROW_TOP + 2.0 * ROW_STEP + 9.0;

        menu.pointer_press(253.0, music_track_y, &mut settings);
        assert_eq!(
            menu.take_audio_action(),
            Some(SettingsAudioAction::PreviewCave)
        );
        menu.pointer_move(253.0, music_track_y, false, &mut settings);
        assert_eq!(menu.take_audio_action(), None);

        menu.pointer_press(253.0, music_track_y, &mut settings);
        assert!(!menu.tick_music_preview(), "mouse is held at the next Step");
        assert_eq!(
            menu.take_audio_action(),
            Some(SettingsAudioAction::PreviewCave)
        );

        menu.pointer_move(253.0, music_track_y, false, &mut settings);
        assert!(menu.tick_music_preview());
        assert_eq!(
            menu.take_audio_action(),
            Some(SettingsAudioAction::StopAllMusic)
        );
    }

    #[test]
    fn pointer_does_not_interrupt_keyboard_or_controller_binding_capture() {
        let mut menu = SettingsUi::new();
        let mut settings = Settings::default();
        let keyboard_row = key_binding_row("pause");
        menu.selected = keyboard_row;
        let controller_row_y =
            ROW_TOP + (CONFIGURE_CONTROLLER - visible_start(keyboard_row)) as f32 * ROW_STEP + 1.0;
        assert_eq!(
            menu.pointer_press(100.0, controller_row_y, &mut settings),
            SettingsCommand::None
        );
        assert_eq!(menu.pointer_activation, Some(CONFIGURE_CONTROLLER));
        assert_eq!(
            menu.key(KeyCode::Enter, &mut settings),
            SettingsCommand::None
        );
        assert_eq!(
            menu.pointer_release(100.0, controller_row_y, &mut settings),
            SettingsCommand::None
        );
        assert_eq!(menu.selected, keyboard_row);
        assert!(!menu.awaiting_controller_binding());
        assert!(menu.awaiting_binding());
        assert_eq!(
            menu.pointer_press(100.0, 55.0, &mut settings),
            SettingsCommand::None
        );
        assert!(menu.awaiting_binding());

        assert_eq!(
            menu.key(KeyCode::F4, &mut settings),
            SettingsCommand::Changed
        );
        menu.selected = CONFIGURE_CONTROLLER;
        assert_eq!(
            menu.key(KeyCode::Enter, &mut settings),
            SettingsCommand::None
        );
        assert!(menu.awaiting_controller_binding());
        assert_eq!(
            menu.pointer_press(100.0, 55.0, &mut settings),
            SettingsCommand::None
        );
        assert!(menu.awaiting_controller_binding());
    }

    #[test]
    fn navigation_wraps_and_restore_only_replaces_settings() {
        let mut menu = SettingsUi::new();
        let mut settings = Settings::default();
        menu.key(KeyCode::ArrowUp, &mut settings);
        assert_eq!(menu.selected_row(), SettingsRow::Back);
        assert_eq!(
            menu.key(KeyCode::Enter, &mut settings),
            SettingsCommand::Back
        );
        menu.key(KeyCode::ArrowDown, &mut settings);
        assert_eq!(menu.selected_row(), SettingsRow::Rules);
        settings.music_volume = 0.0;
        settings.bindings.clear();
        menu.selected = row_index(SettingsRow::RestoreDefaults);
        assert_eq!(
            menu.key(KeyCode::Enter, &mut settings),
            SettingsCommand::Changed
        );
        assert_eq!(settings.music_volume, Settings::default().music_volume);
        assert_eq!(settings.bindings, Settings::default().bindings);
    }

    #[test]
    fn down_to_run_toggle_and_restore_preserve_action_binding_rows() {
        let mut menu = SettingsUi::new();
        let mut settings = Settings::default();
        menu.selected = row_index(SettingsRow::DownToRun);
        assert_eq!(
            row(SettingsRow::DownToRun, &settings),
            ("DOWN TO RUN", "ON".to_owned())
        );
        assert_eq!(
            menu.key(KeyCode::ArrowRight, &mut settings),
            SettingsCommand::Changed
        );
        assert!(!settings.down_to_run);
        assert_eq!(
            row(SettingsRow::DownToRun, &settings),
            ("DOWN TO RUN", "OFF".to_owned())
        );
        assert_eq!(
            menu.key(KeyCode::Enter, &mut settings),
            SettingsCommand::Changed
        );
        assert!(settings.down_to_run);
        assert_eq!(row(ROWS[FIRST_BINDING], &settings).0, "MOVE LEFT");
        settings.down_to_run = false;
        menu.selected = row_index(SettingsRow::RestoreDefaults);
        menu.key(KeyCode::Enter, &mut settings);
        assert!(settings.down_to_run);
    }

    #[test]
    fn classic_graphics_detail_toggle_exposes_high_and_low_source_modes() {
        let mut menu = SettingsUi::new();
        let mut settings = Settings::default();
        assert!(settings.graphics_high);
        assert_eq!(
            row(SettingsRow::GraphicsDetail, &settings),
            ("GRAPHICS DETAIL", "HIGH".to_owned())
        );

        menu.selected = row_index(SettingsRow::GraphicsDetail);
        assert_eq!(
            menu.key(KeyCode::Enter, &mut settings),
            SettingsCommand::Changed
        );
        assert!(!settings.graphics_high);
        assert_eq!(row(SettingsRow::GraphicsDetail, &settings).1, "LOW");
        assert_eq!(
            menu.key(KeyCode::ArrowLeft, &mut settings),
            SettingsCommand::Changed
        );
        assert!(settings.graphics_high);
        assert_eq!(row(SettingsRow::GraphicsDetail, &settings).1, "HIGH");
    }
}
