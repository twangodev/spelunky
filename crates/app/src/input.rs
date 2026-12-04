//! Keyboard/controller state and tick-consumed button edges.

use crate::controller::{self, Button as ControllerButton};
use spelunky_core::InputFrame;
use std::collections::{BTreeMap, HashSet};
use winit::keyboard::{Key, KeyCode};

#[cfg(any(test, target_arch = "wasm32"))]
mod browser;
#[cfg(not(target_arch = "wasm32"))]
mod native;
mod trigger;

const DEAD_ZONE: f32 = 0.25;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum UiButton {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Cancel,
    Pause,
}

impl UiButton {
    const ALL: [Self; 7] = [
        Self::Up,
        Self::Down,
        Self::Left,
        Self::Right,
        Self::Confirm,
        Self::Cancel,
        Self::Pause,
    ];
    const DIRECTION_MASK: u8 =
        Self::Up.mask() | Self::Down.mask() | Self::Left.mask() | Self::Right.mask();

    const fn mask(self) -> u8 {
        1 << self as u8
    }

    fn press_allowed(self, directions: u8) -> bool {
        let bit = self.mask();
        bit & Self::DIRECTION_MASK == 0 || bit & directions != 0
    }
}

#[derive(Debug, Clone, Copy)]
#[repr(u8)]
enum Action {
    Left,
    Right,
    Up,
    Down,
    Run,
    Jump,
    Attack,
    Bomb,
    Rope,
    Flare,
    Cycle,
    Pay,
}

const ACTIONS: [(Action, &str, KeyCode); 12] = [
    (Action::Left, "left", KeyCode::ArrowLeft),
    (Action::Right, "right", KeyCode::ArrowRight),
    (Action::Up, "up", KeyCode::ArrowUp),
    (Action::Down, "down", KeyCode::ArrowDown),
    (Action::Run, "run", KeyCode::ShiftLeft),
    (Action::Jump, "jump", KeyCode::KeyZ),
    (Action::Attack, "attack", KeyCode::KeyX),
    (Action::Bomb, "bomb", KeyCode::KeyA),
    (Action::Rope, "rope", KeyCode::KeyS),
    (Action::Flare, "flare", KeyCode::KeyF),
    (Action::Cycle, "cycle", KeyCode::KeyC),
    (Action::Pay, "pay", KeyCode::KeyP),
];

/// The order in both the Classic key wizard and its saved `keys.cfg` file.
pub(crate) const CLASSIC_KEY_ORDER: [&str; 12] = [
    "up", "down", "left", "right", "jump", "attack", "cycle", "run", "bomb", "rope", "flare", "pay",
];

impl Action {
    fn direction_press_allowed(self, allowed: u8) -> bool {
        let direction = match self {
            Self::Up => UiButton::Up,
            Self::Down => UiButton::Down,
            Self::Left => UiButton::Left,
            Self::Right => UiButton::Right,
            _ => return true,
        };
        direction.press_allowed(allowed)
    }
}

#[derive(Default, Clone, Copy)]
struct Actions(u16);

impl Actions {
    fn set(&mut self, action: Action, pressed: bool) {
        if pressed {
            self.0 |= 1 << action as u8;
        }
    }
    fn has(self, action: Action) -> bool {
        self.0 & (1 << action as u8) != 0
    }

    fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
}

#[derive(Clone, Copy)]
struct ActionTransition {
    held: Actions,
    pressed: Actions,
    released: Actions,
}

impl ActionTransition {
    fn between(previous: Actions, held: Actions, allowed_directions: u8) -> Self {
        let mut blocked_directions = Actions::default();
        for action in [Action::Left, Action::Right, Action::Up, Action::Down] {
            blocked_directions.set(action, !action.direction_press_allowed(allowed_directions));
        }
        // A diagonal still holds both directions, but suppresses their presses and
        // releases any previously held cardinal direction.
        let admitted = held.without(blocked_directions);
        Self {
            held,
            pressed: admitted.without(previous),
            released: previous.without(admitted),
        }
    }

    fn merge(self, other: Self) -> Self {
        Self {
            held: self.held.union(other.held),
            pressed: self.pressed.union(other.pressed),
            released: self.released.union(other.released),
        }
    }

    fn accumulate(self, frame: &mut InputFrame) {
        let Self {
            held,
            pressed,
            released,
        } = self;
        frame.left = held.has(Action::Left);
        frame.right = held.has(Action::Right);
        frame.up = held.has(Action::Up);
        frame.down = held.has(Action::Down);
        frame.run = held.has(Action::Run);
        frame.jump = held.has(Action::Jump);
        frame.attack = held.has(Action::Attack);

        frame.left_released |= released.has(Action::Left);
        frame.right_released |= released.has(Action::Right);
        frame.up_pressed |= pressed.has(Action::Up);
        frame.down_pressed |= pressed.has(Action::Down);
        frame.jump_pressed |= pressed.has(Action::Jump);
        frame.jump_released |= released.has(Action::Jump);
        frame.attack_pressed |= pressed.has(Action::Attack);
        frame.attack_released |= released.has(Action::Attack);
        frame.bomb_pressed |= pressed.has(Action::Bomb);
        frame.rope_pressed |= pressed.has(Action::Rope);
        frame.flare_pressed |= pressed.has(Action::Flare);
        frame.cycle_pressed |= pressed.has(Action::Cycle);
        frame.pay_pressed |= pressed.has(Action::Pay);
    }
}

#[derive(Default)]
enum StrokeLatch {
    #[default]
    Armed,
    AwaitingNeutral,
}

impl StrokeLatch {
    fn after_sample(active: bool) -> Self {
        if active {
            Self::AwaitingNeutral
        } else {
            Self::Armed
        }
    }

    fn observe(&mut self, active: bool) -> bool {
        let was_armed = matches!(self, Self::Armed);
        *self = Self::after_sample(active);
        active && was_armed
    }
}

#[derive(Clone, Copy, Default)]
struct ControllerButtons {
    physical: u32,
    trigger_axes: [bool; 2],
}

impl ControllerButtons {
    #[cfg(any(test, target_arch = "wasm32"))]
    fn is_neutral(self) -> bool {
        self.physical == 0 && self.trigger_axes == [false; 2]
    }

    fn first_binding(self) -> Option<controller::Binding> {
        use controller::{Binding, TriggerAxis};

        // Classic scans numbered buttons before the left and right Z inputs.
        controller::ALL
            .into_iter()
            .find(|button| self.physical & button.mask() != 0)
            .map(Binding::Button)
            .or_else(|| {
                [TriggerAxis::Left, TriggerAxis::Right]
                    .into_iter()
                    .zip(self.trigger_axes)
                    .find_map(|(axis, pressed)| pressed.then_some(Binding::TriggerAxis(axis)))
            })
    }
}

#[derive(Clone, Copy, Default)]
struct ControllerSample {
    buttons: ControllerButtons,
    directions: ControllerDirections,
}

#[derive(Clone, Copy, Default)]
struct ControllerDirections {
    left: bool,
    right: bool,
    up: bool,
    down: bool,
}

impl ControllerDirections {
    fn with_stick(self, horizontal: f32, vertical: f32) -> Self {
        Self {
            left: self.left || horizontal < -DEAD_ZONE,
            right: self.right || horizontal > DEAD_ZONE,
            up: self.up || vertical > DEAD_ZONE,
            down: self.down || vertical < -DEAD_ZONE,
        }
    }
}

impl From<[bool; 4]> for ControllerDirections {
    fn from([left, right, up, down]: [bool; 4]) -> Self {
        Self {
            left,
            right,
            up,
            down,
        }
    }
}

/// Binding values are comma-separated Classic key names. Letter names refer
/// to the character on the active keyboard layout; other keys keep their
/// stable winit `KeyCode` identity.
pub fn default_bindings() -> BTreeMap<String, String> {
    ACTIONS
        .into_iter()
        .map(|(_, name, key)| (name.into(), classic_key_binding_value(key)))
        // Pause is saved with the other keys and handled by the host.
        .chain([("pause".into(), classic_key_binding_value(KeyCode::Escape))])
        .collect()
}

/// Whether a captured key can round-trip through saved bindings.
pub fn supported_key(key: KeyCode) -> bool {
    parse_key(&format!("{key:?}")).is_some()
}

const LETTER_KEYS: [KeyCode; 26] = [
    KeyCode::KeyA,
    KeyCode::KeyB,
    KeyCode::KeyC,
    KeyCode::KeyD,
    KeyCode::KeyE,
    KeyCode::KeyF,
    KeyCode::KeyG,
    KeyCode::KeyH,
    KeyCode::KeyI,
    KeyCode::KeyJ,
    KeyCode::KeyK,
    KeyCode::KeyL,
    KeyCode::KeyM,
    KeyCode::KeyN,
    KeyCode::KeyO,
    KeyCode::KeyP,
    KeyCode::KeyQ,
    KeyCode::KeyR,
    KeyCode::KeyS,
    KeyCode::KeyT,
    KeyCode::KeyU,
    KeyCode::KeyV,
    KeyCode::KeyW,
    KeyCode::KeyX,
    KeyCode::KeyY,
    KeyCode::KeyZ,
];
const DIGIT_KEYS: [KeyCode; 10] = [
    KeyCode::Digit0,
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];

/// Classic's `ord('A')` through `ord('Z')` bindings refer to the letter
/// produced by the active layout. Winit's `KeyCode` is a physical position,
/// so use the logical key for letters and retain the physical code for keys
/// whose Classic code is layout-independent (including digits and controls).
pub(crate) fn classic_keyboard_key(logical_key: &Key, physical_key: KeyCode) -> KeyCode {
    let Key::Character(character) = logical_key else {
        return physical_key;
    };
    let mut characters = character.chars();
    let Some(character) = characters.next() else {
        return physical_key;
    };
    if characters.next().is_some() || !character.is_ascii_alphabetic() {
        return physical_key;
    }

    LETTER_KEYS[usize::from(character.to_ascii_uppercase() as u8 - b'A')]
}

pub(crate) fn classic_filename_key(key: KeyCode) -> Option<char> {
    match key {
        KeyCode::Space => Some(' '),
        KeyCode::Period => Some('.'),
        KeyCode::Slash => Some('?'),
        _ => LETTER_KEYS
            .iter()
            .position(|&letter| letter == key)
            .map(|index| char::from(b'A' + index as u8))
            .or_else(|| {
                DIGIT_KEYS
                    .iter()
                    .position(|&digit| digit == key)
                    .map(|index| char::from(b'0' + index as u8))
            }),
    }
}

struct ClassicModifier {
    keys: [KeyCode; 2],
    saved_names: [&'static str; 2],
    label: &'static str,
}

// Classic treats both physical sides of these modifiers as one virtual key.
static CLASSIC_MODIFIERS: [ClassicModifier; 3] = [
    ClassicModifier {
        keys: [KeyCode::ShiftLeft, KeyCode::ShiftRight],
        saved_names: ["ShiftLeft", "ShiftRight"],
        label: "SHIFT",
    },
    ClassicModifier {
        keys: [KeyCode::ControlLeft, KeyCode::ControlRight],
        saved_names: ["ControlLeft", "ControlRight"],
        label: "CTRL",
    },
    ClassicModifier {
        keys: [KeyCode::AltLeft, KeyCode::AltRight],
        saved_names: ["AltLeft", "AltRight"],
        label: "ALT",
    },
];

fn classic_modifier(key: KeyCode) -> Option<&'static ClassicModifier> {
    CLASSIC_MODIFIERS
        .iter()
        .find(|modifier| modifier.keys.contains(&key))
}

pub(crate) fn classic_key_binding_value(key: KeyCode) -> String {
    classic_modifier(key).map_or_else(
        || format!("{key:?}"),
        |modifier| modifier.saved_names.join(","),
    )
}

pub(crate) fn saved_keyboard_binding_label(value: &str) -> &str {
    CLASSIC_MODIFIERS
        .iter()
        .find(|modifier| {
            value
                .split(',')
                .all(|name| modifier.saved_names.contains(&name.trim()))
        })
        .map_or(value, |modifier| modifier.label)
}

fn key_alternatives(key: &KeyCode) -> &[KeyCode] {
    classic_modifier(*key).map_or(std::slice::from_ref(key), |modifier| &modifier.keys)
}

fn keyboard_bindings(overrides: &BTreeMap<String, String>) -> BTreeMap<String, Vec<KeyCode>> {
    ACTIONS
        .into_iter()
        .map(|(_, name, default)| {
            let keys = overrides
                .get(name)
                .and_then(|value| {
                    let mut keys = Vec::new();
                    for key in value.split(',').filter_map(|key| parse_key(key.trim())) {
                        for &alternative in key_alternatives(&key) {
                            if !keys.contains(&alternative) {
                                keys.push(alternative);
                            }
                        }
                    }
                    (value.trim().is_empty() || !keys.is_empty()).then_some(keys)
                })
                .unwrap_or_else(|| key_alternatives(&default).to_vec());
            (name.into(), keys)
        })
        .collect()
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SourceScreenActionEdges {
    pub bomb_pressed: bool,
    pub rope_pressed: bool,
    pub start_pressed: bool,
}

fn merge_input_frames(mut keyboard: InputFrame, controller: InputFrame) -> InputFrame {
    keyboard.left |= controller.left;
    keyboard.right |= controller.right;
    keyboard.left_released |= controller.left_released;
    keyboard.right_released |= controller.right_released;
    keyboard.up |= controller.up;
    keyboard.up_pressed |= controller.up_pressed;
    keyboard.down |= controller.down;
    keyboard.down_pressed |= controller.down_pressed;
    keyboard.run |= controller.run;
    keyboard.jump |= controller.jump;
    keyboard.jump_pressed |= controller.jump_pressed;
    keyboard.jump_released |= controller.jump_released;
    keyboard.attack |= controller.attack;
    keyboard.attack_pressed |= controller.attack_pressed;
    keyboard.attack_released |= controller.attack_released;
    keyboard.start_pressed |= controller.start_pressed;
    keyboard.credits_keyboard_skip_pressed |= controller.credits_keyboard_skip_pressed;
    keyboard.music_pressed |= controller.music_pressed;
    keyboard.bomb_pressed |= controller.bomb_pressed;
    keyboard.rope_pressed |= controller.rope_pressed;
    keyboard.flare_pressed |= controller.flare_pressed;
    keyboard.cycle_pressed |= controller.cycle_pressed;
    keyboard.pay_pressed |= controller.pay_pressed;
    keyboard
}

pub struct InputState {
    keys: HashSet<KeyCode>,
    bindings: BTreeMap<String, Vec<KeyCode>>,
    gamepad_actions: Actions,
    controller_enabled: bool,
    controller_initialized: bool,
    pending_startup_controller_sample: Option<(Actions, u8, u8)>,
    controller_bindings: BTreeMap<&'static str, controller::Binding>,
    gamepad_available: bool,
    primary_gamepad_connected: bool,
    #[cfg(any(test, target_arch = "wasm32"))]
    controller_activity_stroke: StrokeLatch,
    #[cfg(any(test, target_arch = "wasm32"))]
    controller_activity_pending: bool,
    controller_capture_sample: ControllerButtons,
    source_controller_capture_stroke: StrokeLatch,
    browser_direction_bindings: controller::BrowserDirectionBindings,
    #[cfg(any(test, target_arch = "wasm32"))]
    browser_direction_stroke: StrokeLatch,
    browser_direction_pending: Option<controller::BrowserGamepadControl>,
    blocked_gamepad_actions: Actions,
    keyboard_held: Actions,
    gamepad_held: Actions,
    frame: InputFrame,
    keyboard_frame: InputFrame,
    source_gamepad_held: Actions,
    source_gamepad_start_held: bool,
    source_gamepad_frame: InputFrame,
    gamepad_ui: u8,
    // Cardinal joystick directions before Classic's diagonal holds are added.
    gamepad_direction_press_allowed: u8,
    blocked_gamepad_ui: u8,
    ui_edges: Vec<UiButton>,
    #[cfg(not(target_arch = "wasm32"))]
    native_controller: native::NativeController,
}

impl Default for InputState {
    fn default() -> Self {
        Self {
            keys: HashSet::new(),
            bindings: keyboard_bindings(&BTreeMap::new()),
            gamepad_actions: Actions::default(),
            controller_enabled: false,
            controller_initialized: false,
            pending_startup_controller_sample: None,
            controller_bindings: controller::resolved_bindings(&BTreeMap::new()).collect(),
            gamepad_available: false,
            primary_gamepad_connected: false,
            #[cfg(any(test, target_arch = "wasm32"))]
            controller_activity_stroke: StrokeLatch::default(),
            #[cfg(any(test, target_arch = "wasm32"))]
            controller_activity_pending: false,
            controller_capture_sample: ControllerButtons::default(),
            source_controller_capture_stroke: StrokeLatch::default(),
            browser_direction_bindings: controller::BrowserDirectionBindings::default(),
            #[cfg(any(test, target_arch = "wasm32"))]
            browser_direction_stroke: StrokeLatch::default(),
            browser_direction_pending: None,
            blocked_gamepad_actions: Actions::default(),
            keyboard_held: Actions::default(),
            gamepad_held: Actions::default(),
            frame: InputFrame::default(),
            keyboard_frame: InputFrame::default(),
            source_gamepad_held: Actions::default(),
            source_gamepad_start_held: false,
            source_gamepad_frame: InputFrame::default(),
            gamepad_ui: 0,
            gamepad_direction_press_allowed: UiButton::DIRECTION_MASK,
            blocked_gamepad_ui: 0,
            ui_edges: Vec::new(),
            #[cfg(not(target_arch = "wasm32"))]
            native_controller: native::NativeController::default(),
        }
    }
}

impl InputState {
    pub fn controller_enabled(&self) -> bool {
        self.controller_enabled
    }

    pub fn gamepad_available(&self) -> bool {
        self.gamepad_available
    }

    pub fn primary_gamepad_connected(&self) -> bool {
        self.primary_gamepad_connected
    }

    /// Independent physical source key; remapping does not own this edge.
    /// An inactive controller discards it rather than replaying after resume.
    pub fn music_key(
        &mut self,
        key: KeyCode,
        pressed: bool,
        repeat: bool,
        synthetic: bool,
        active: bool,
    ) {
        if key != KeyCode::KeyM {
            return;
        }
        if !active {
            self.frame.music_pressed = false;
            self.keyboard_frame.music_pressed = false;
            return;
        }
        if pressed && !repeat && !synthetic {
            self.frame.music_pressed = true;
            self.keyboard_frame.music_pressed = true;
        }
    }
    pub fn take_music_pressed(&mut self) -> bool {
        std::mem::take(&mut self.frame.music_pressed)
    }
    pub fn key(&mut self, key: KeyCode, pressed: bool, repeat: bool) {
        if pressed && repeat {
            return;
        }
        if pressed {
            self.keys.insert(key);
        } else {
            self.keys.remove(&key);
        }
        self.refresh();
    }

    /// Comma-separated keys are alternatives for the same action. An empty
    /// value unbinds an action. Invalid keys are ignored, with the default kept
    /// when a nonempty value contains no valid keys. Omitted actions default.
    /// Rebinding clears held input so changing bindings cannot fire an action.
    pub fn set_bindings(&mut self, bindings: &BTreeMap<String, String>) {
        self.bindings = keyboard_bindings(bindings);
        self.clear();
    }

    /// Query the validated keyboard alternatives, including default fallbacks.
    pub fn action_key(&self, action: &str, key: KeyCode) -> bool {
        self.bindings
            .get(action)
            .is_some_and(|keys| keys.contains(&key))
    }

    pub fn set_controller_bindings(&mut self, bindings: &BTreeMap<String, String>) {
        self.controller_bindings = controller::resolved_bindings(bindings).collect();
        self.clear();
    }

    pub fn set_browser_direction_bindings(
        &mut self,
        bindings: controller::BrowserDirectionBindings,
    ) {
        self.browser_direction_bindings = bindings;
        self.clear();
    }

    /// Classic defaults controller input off and only polls gameplay/menu
    /// controls while its `global.gamepadOn` option is enabled.
    pub fn set_controller_enabled(&mut self, enabled: bool) {
        if self.controller_enabled == enabled {
            return;
        }
        self.controller_initialized = true;
        self.pending_startup_controller_sample = None;
        self.controller_enabled = enabled;
        if !enabled {
            self.blocked_gamepad_actions = Actions::default();
            self.blocked_gamepad_ui = 0;
            self.source_gamepad_held = Actions::default();
            self.source_gamepad_start_held = false;
            self.source_gamepad_frame = InputFrame::default();
            self.accept_gamepads(Actions::default(), 0);
        }
    }

    /// Applies the saved option during startup and replays the first controller
    /// sample if startup polling happened before the saved option was applied.
    /// Classic's first enabled gamepad step sees controls already held.
    pub fn initialize_controller_enabled(&mut self, enabled: bool) {
        self.controller_enabled = enabled;
        self.controller_initialized = true;
        if enabled {
            if let Some((actions, ui, press_allowed)) =
                self.pending_startup_controller_sample.take()
            {
                self.accept_gamepads_with_direction_edges(actions, ui, press_allowed);
            }
        } else {
            self.pending_startup_controller_sample = None;
        }
    }

    /// A fresh physical stroke can prompt for a trusted browser audio gesture.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn take_controller_activity(&mut self) -> bool {
        std::mem::take(&mut self.controller_activity_pending)
    }

    /// Sample the controller binding wizard at a source Step. Classic's
    /// `checkJoyButton()` reads held button/trigger state in `oJoyConfig.Step`,
    /// so render-rate press/release pairs must disappear before this call.
    pub(crate) fn source_controller_capture_step(
        &mut self,
        capturing: bool,
    ) -> Option<controller::Binding> {
        if !capturing {
            self.source_controller_capture_stroke = StrokeLatch::Armed;
            return None;
        }

        let current = self.current_controller_capture_binding();
        let fresh_stroke = self
            .source_controller_capture_stroke
            .observe(current.is_some());
        current.filter(|_| fresh_stroke)
    }

    /// Do not capture a controller stroke already held when the host opens
    /// its binding wizard from a controller confirmation.
    pub(crate) fn arm_source_controller_capture(&mut self) {
        self.source_controller_capture_stroke =
            StrokeLatch::after_sample(self.current_controller_capture_binding().is_some());
    }

    pub fn take_browser_direction_press(&mut self) -> Option<controller::BrowserGamepadControl> {
        self.browser_direction_pending.take()
    }

    fn controller_binding(&self, action: &str) -> controller::Binding {
        self.controller_bindings[action]
    }

    fn binding_pressed(binding: controller::Binding, held: u32, trigger_axes: [bool; 2]) -> bool {
        use controller::{Binding, TriggerAxis};
        match binding {
            Binding::Unbound => false,
            Binding::Button(button) => held & button.mask() != 0,
            Binding::TriggerAxis(TriggerAxis::Left) => trigger_axes[0],
            Binding::TriggerAxis(TriggerAxis::Right) => trigger_axes[1],
            Binding::LegacyTrigger(TriggerAxis::Left) => {
                held & ControllerButton::LeftTrigger.mask() != 0 || trigger_axes[0]
            }
            Binding::LegacyTrigger(TriggerAxis::Right) => {
                held & ControllerButton::RightTrigger.mask() != 0 || trigger_axes[1]
            }
        }
    }

    fn mapped_controller_actions(&self, held: u32, trigger_axes: [bool; 2]) -> Actions {
        let mut actions = Actions::default();
        for (action, name, _) in ACTIONS {
            if let Some(&binding) = self.controller_bindings.get(name) {
                actions.set(action, Self::binding_pressed(binding, held, trigger_axes));
            }
        }
        actions
    }

    #[cfg(test)]
    fn portable_controller(&self, held: u32, directions: [bool; 4]) -> (Actions, u8) {
        self.portable_controller_with_triggers(held, directions, [false; 2])
    }

    #[cfg(test)]
    fn portable_controller_with_triggers(
        &self,
        held: u32,
        directions: [bool; 4],
        trigger_axes: [bool; 2],
    ) -> (Actions, u8) {
        let (actions, ui, _) = self.bind_controller(ControllerSample {
            buttons: ControllerButtons {
                physical: held,
                trigger_axes,
            },
            directions: directions.into(),
        });
        (actions, ui)
    }

    fn bind_controller(&self, sample: ControllerSample) -> (Actions, u8, u8) {
        let ControllerDirections {
            left,
            right,
            up,
            down,
        } = sample.directions;
        let ControllerButtons {
            physical: held,
            trigger_axes,
        } = sample.buttons;
        let mut actions = self.mapped_controller_actions(held, trigger_axes);
        let mut ui = 0;
        for (action, button, held) in [
            (Action::Up, UiButton::Up, up),
            (Action::Down, UiButton::Down, down),
            (Action::Left, UiButton::Left, left),
            (Action::Right, UiButton::Right, right),
        ] {
            if held {
                actions.set(action, true);
                ui |= button.mask();
            }
        }
        let attack_binding = self.controller_binding("attack");
        // Classic menus use checkAttackPressed() for confirmation.
        let confirm = actions.has(Action::Attack);
        // East is a conventional extra cancel affordance in this port. When
        // it is rebound as ACTION, keep the source confirmation meaning only.
        let cancel = held & ControllerButton::East.mask() != 0
            && attack_binding != controller::Binding::Button(ControllerButton::East);
        for (button, pressed) in [
            (UiButton::Confirm, confirm),
            (UiButton::Cancel, cancel),
            (
                UiButton::Pause,
                Self::binding_pressed(self.controller_binding("start"), held, trigger_axes),
            ),
        ] {
            if pressed {
                ui |= button.mask();
            }
        }
        // Keep diagonal movement held without emitting fresh directional presses.
        let press_allowed = if (left || right) && (up || down) {
            0
        } else {
            ui & UiButton::DIRECTION_MASK
        };
        (actions, ui, press_allowed)
    }

    #[cfg(test)]
    fn portable_controller_with_direction_edges(
        &self,
        held: u32,
        directions: [bool; 4],
    ) -> (Actions, u8, u8) {
        self.bind_controller(ControllerSample {
            buttons: ControllerButtons {
                physical: held,
                trigger_axes: [false; 2],
            },
            directions: directions.into(),
        })
    }

    #[cfg(test)]
    fn accept_controller_capture(&mut self, held: u32) {
        self.accept_controller_capture_with_trigger_axes(held, [false; 2]);
    }

    #[cfg(test)]
    fn accept_controller_capture_with_trigger_axes(
        &mut self,
        physical: u32,
        trigger_axes: [bool; 2],
    ) {
        self.accept_controller_buttons(ControllerButtons {
            physical,
            trigger_axes,
        });
    }

    fn accept_controller_buttons(&mut self, buttons: ControllerButtons) {
        self.controller_capture_sample = buttons;
        #[cfg(any(test, target_arch = "wasm32"))]
        if self
            .controller_activity_stroke
            .observe(!buttons.is_neutral())
        {
            self.controller_activity_pending |= buttons.first_binding().is_some();
        }
    }

    fn current_controller_capture_binding(&self) -> Option<controller::Binding> {
        self.controller_capture_sample.first_binding()
    }

    /// Source prompts select controller mode (`global.gamepadOn`), not the
    /// most recently used device.
    #[cfg(test)]
    pub fn action_label(&self, action: &str) -> String {
        if self.controller_enabled {
            let controller_action = if action == "pause" { "start" } else { action };
            if let Some(binding) = self.controller_bindings.get(controller_action) {
                return binding.label().into();
            }
            match action {
                "left" => return "LEFT".into(),
                "right" => return "RIGHT".into(),
                "up" => return "UP".into(),
                "down" => return "DOWN".into(),
                _ => {}
            }
        }
        let Some(key) = self.bindings.get(action).and_then(|keys| keys.first()) else {
            return "UNBOUND".into();
        };
        if let Some(modifier) = classic_modifier(*key) {
            return modifier.label.into();
        }
        use KeyCode::*;
        match key {
            ArrowUp => "UP ARR".into(),
            ArrowDown => "DOWN ARR".into(),
            ArrowLeft => "LEFT ARR".into(),
            ArrowRight => "RIGHT ARR".into(),
            Space => "SPACE".into(),
            Enter => "ENTER".into(),
            _ => {
                let name = format!("{key:?}");
                name.strip_prefix("Key")
                    .or_else(|| name.strip_prefix("Digit"))
                    .unwrap_or(&name)
                    .to_ascii_uppercase()
            }
        }
    }

    pub(crate) fn source_action_label(&self, action: &str) -> String {
        if self.controller_enabled {
            if let Some(binding) = self.controller_bindings.get(action) {
                return binding.source_label();
            }
        }
        let Some(key) = self.bindings.get(action).and_then(|keys| keys.first()) else {
            return "UNBOUND".into();
        };
        source_keyboard_key_label(*key)
    }

    /// Classic's tutorial sign Create event embeds the active control labels in
    /// its text. Core generation stays host-independent, so the host applies
    /// those labels after creating the tutorial and before its first step.
    pub(crate) fn apply_tutorial_sign_labels(&self, game: &mut spelunky_core::Game) {
        if !game.flags.contains("tutorial") {
            return;
        }

        let jump = self.source_action_label("jump");
        let attack = self.source_action_label("attack");
        let item = self.source_action_label("cycle");
        let run = self.source_action_label("run");
        for entity in &mut game.world.entities {
            if entity.object != "oMsgSign" {
                continue;
            }
            let Some(index) = entity.data.get("tutorial_sign").copied() else {
                continue;
            };
            let (first, second) = match index as u32 {
                1 => (format!("PRESS {jump} TO JUMP."), String::new()),
                3 => (format!("PRESS {attack} TO USE YOUR WHIP."), String::new()),
                5 => (
                    format!("HOLD UP AND PRESS {attack} TO OPEN CHESTS."),
                    String::new(),
                ),
                9 => (
                    format!("DUCK AND PRESS {attack} TO PICK UP ITEMS."),
                    String::new(),
                ),
                10 => (
                    format!("PRESS {attack} TO THROW OR USE ITEMS."),
                    "HOLD UP TO THROW HIGH AND DOWN TO DROP.".into(),
                ),
                11 => (
                    format!("PRESS {item} TO SELECT YOUR ROPE AND"),
                    format!("{attack} TO USE IT."),
                ),
                12 => (
                    format!("CROUCH AND PRESS {attack}"),
                    "TO THROW A ROPE DOWN A LEDGE.".into(),
                ),
                13 => (
                    format!("TO RUN, HOLD DOWN {attack} OR {run}."),
                    String::new(),
                ),
                15 => (
                    format!("PRESS {item} TO SELECT BOMBS AND"),
                    format!("PRESS {attack} TO USE IT."),
                ),
                _ => continue,
            };
            entity.text.insert("message".into(), first);
            entity.text.insert("message2".into(), second);
        }
    }

    #[cfg(test)]
    pub fn take_tick(&mut self) -> InputFrame {
        let frame = self.frame;
        self.frame.clear_edges();
        self.keyboard_frame.clear_edges();
        frame
    }

    fn current_source_controller_edges(&self) -> SourceScreenActionEdges {
        let pressed = self.gamepad_actions.without(self.source_gamepad_held);
        SourceScreenActionEdges {
            bomb_pressed: pressed.has(Action::Bomb),
            rope_pressed: pressed.has(Action::Rope),
            start_pressed: self.controller_ui_held(UiButton::Pause)
                && !self.source_gamepad_start_held,
        }
    }

    /// Sample gameplay input as the source Player Step does: keyboard state is
    /// live, while controller fields are the values published by oGamepad's
    /// preceding Step. The new controller sample is published for the next
    /// fixed source tick after the caller consumes this frame.
    pub(crate) fn take_source_tick_phased(
        &mut self,
    ) -> (InputFrame, SourceScreenActionEdges, SourceScreenActionEdges) {
        let frame = merge_input_frames(self.keyboard_frame, self.source_gamepad_frame);
        // Sample screen controls at the fixed source-tick boundary. The
        // caller's SourceControllerStep applies the one Begin-Step delay.
        let keyboard = self.pending_keyboard_source_edges();
        let controller = self.current_source_controller_edges();
        self.keyboard_frame.clear_edges();
        self.frame.clear_edges();
        self.publish_source_gamepad_step();
        (frame, keyboard, controller)
    }

    fn publish_source_gamepad_step(&mut self) {
        let current_start_held = self.controller_ui_held(UiButton::Pause);
        let mut frame = InputFrame {
            start_pressed: current_start_held && !self.source_gamepad_start_held,
            ..InputFrame::default()
        };
        ActionTransition::between(
            self.source_gamepad_held,
            self.gamepad_actions,
            self.gamepad_direction_press_allowed,
        )
        .accumulate(&mut frame);
        self.source_gamepad_held = self.gamepad_actions;
        self.source_gamepad_start_held = current_start_held;
        self.source_gamepad_frame = frame;
    }

    /// Immediate keyboard source-screen edges wait for the next host tick.
    pub(crate) fn pending_keyboard_source_edges(&self) -> SourceScreenActionEdges {
        SourceScreenActionEdges {
            bomb_pressed: self.keyboard_frame.bomb_pressed,
            rope_pressed: self.keyboard_frame.rope_pressed,
            start_pressed: false,
        }
    }

    /// Fixed-tick controller edges waiting to be sampled by the next source
    /// tick. This is deliberately derived from held state, so a render-rate
    /// press/release tap does not become a source Pause/Bomb/Rope action.
    pub(crate) fn pending_source_tick_controller_edges(&self) -> SourceScreenActionEdges {
        self.current_source_controller_edges()
    }

    /// Discard events at a continuous room transition while keeping physically
    /// held controls and controller menu latches. No synthetic presses result.
    pub fn clear_edges(&mut self) {
        self.source_gamepad_frame.clear_edges();
        self.clear_gameplay_preserving_levels();
    }

    fn clear_edge_queues(&mut self) {
        self.ui_edges.clear();
        self.browser_direction_pending = None;
        #[cfg(any(test, target_arch = "wasm32"))]
        {
            self.controller_activity_pending = false;
        }
    }

    pub fn clear(&mut self) {
        self.clear_gameplay();
        self.gamepad_ui = 0;
        // Require neutral input after a full reset rather than treating the
        // first poll as a fresh menu confirmation or gameplay action. Focus
        // suspension uses `clear_for_suspension` to preserve source samples.
        self.blocked_gamepad_ui = u8::MAX;
        self.blocked_gamepad_actions = Actions(u16::MAX);
        #[cfg(any(test, target_arch = "wasm32"))]
        {
            self.controller_activity_stroke = StrokeLatch::AwaitingNeutral;
            self.browser_direction_stroke = StrokeLatch::AwaitingNeutral;
        }
    }

    /// Freeze clears keyboard state and queued edges while retaining the last
    /// controller sample. Classic's gamepad object also stops stepping while
    /// unfocused, so the first poll after resume compares against that sample:
    /// newly held controls press, while controls already held stay held.
    pub fn clear_for_suspension(&mut self) {
        self.keys.clear();
        self.keyboard_held = Actions::default();
        self.frame = InputFrame::default();
        self.keyboard_frame = InputFrame::default();
        // Preserve the last published controller levels, but don't replay an
        // edge that was waiting for a Player Step when focus was lost.
        self.source_gamepad_frame.clear_edges();
        self.clear_edge_queues();
        #[cfg(not(target_arch = "wasm32"))]
        {
            // Gilrs can retain events produced while the source game is frozen.
            // Resume from its current state instead of replaying those edges.
            self.native_controller.discard_queued_events = true;
        }
    }

    /// Clear gameplay at screen transitions while keeping controller menu
    /// buttons latched until release, so holding Start cannot toggle repeatedly.
    pub fn clear_gameplay(&mut self) {
        self.keys.clear();
        // A controller is sampled continuously, unlike keyboard key-down
        // events. The button that confirmed a menu or was held while pausing
        // must be released before it can act in the new screen.
        self.blocked_gamepad_actions.0 |= self.gamepad_actions.0;
        self.gamepad_actions = Actions::default();
        self.keyboard_held = Actions::default();
        self.gamepad_held = Actions::default();
        self.frame = InputFrame::default();
        self.keyboard_frame = InputFrame::default();
        self.source_gamepad_held = Actions::default();
        self.source_gamepad_start_held = self.controller_ui_held(UiButton::Pause);
        self.source_gamepad_frame = InputFrame::default();
        self.clear_edge_queues();
    }

    /// Pause deactivates the Classic gameplay instances while the gamepad
    /// object continues polling. Preserve sampled gameplay levels for the
    /// reactivated Step, but discard edges so pause/menu actions cannot replay.
    pub fn clear_gameplay_preserving_levels(&mut self) {
        self.frame.clear_edges();
        self.keyboard_frame.clear_edges();
        self.clear_edge_queues();
    }

    /// Controller navigation edges only; the host handles keyboard menu keys.
    pub fn ui_pressed(&mut self) -> Vec<UiButton> {
        std::mem::take(&mut self.ui_edges)
    }

    pub(crate) fn controller_ui_held(&self, button: UiButton) -> bool {
        self.gamepad_ui & button.mask() != 0
    }

    fn refresh(&mut self) {
        let mut keyboard = Actions::default();
        for (action, name, _) in ACTIONS {
            keyboard.set(
                action,
                self.bindings
                    .get(name)
                    .is_some_and(|keys| keys.iter().any(|key| self.keys.contains(key))),
            );
        }
        let keyboard_transition =
            ActionTransition::between(self.keyboard_held, keyboard, UiButton::DIRECTION_MASK);
        let gamepad_transition = ActionTransition::between(
            self.gamepad_held,
            self.gamepad_actions,
            self.gamepad_direction_press_allowed,
        );
        keyboard_transition.accumulate(&mut self.keyboard_frame);
        // A fresh edge survives even while the other device holds the action.
        keyboard_transition
            .merge(gamepad_transition)
            .accumulate(&mut self.frame);
        self.keyboard_held = keyboard;
        self.gamepad_held = self.gamepad_actions;
    }

    fn accept_gamepads(&mut self, actions: Actions, ui: u8) {
        self.accept_gamepads_with_direction_edges(actions, ui, UiButton::DIRECTION_MASK);
    }

    #[cfg(test)]
    pub(crate) fn sample_controller_buttons_for_test(&mut self, held: u32) {
        let directions = [
            ControllerButton::DPadLeft,
            ControllerButton::DPadRight,
            ControllerButton::DPadUp,
            ControllerButton::DPadDown,
        ]
        .map(|button| held & button.mask() != 0);
        let (actions, ui) = self.portable_controller(held, directions);
        self.accept_controller_capture(held);
        self.accept_gamepads(actions, ui);
    }

    fn accept_gamepads_with_direction_edges(
        &mut self,
        actions: Actions,
        ui: u8,
        press_allowed: u8,
    ) {
        self.blocked_gamepad_ui &= ui;
        let ui = ui & !self.blocked_gamepad_ui;
        let pressed = ui & !self.gamepad_ui;
        for button in UiButton::ALL {
            if pressed & button.mask() != 0 && button.press_allowed(press_allowed) {
                self.ui_edges.push(button);
            }
        }
        self.blocked_gamepad_actions.0 &= actions.0;
        self.gamepad_actions = Actions(actions.0 & !self.blocked_gamepad_actions.0);
        self.gamepad_ui = ui;
        self.gamepad_direction_press_allowed = press_allowed;
        self.refresh();
    }

    #[cfg(test)]
    fn accept_controller_sample(&mut self, actions: Actions, ui: u8) {
        self.accept_controller_sample_with_direction_edges(actions, ui, UiButton::DIRECTION_MASK);
    }

    fn accept_controller_sample_with_direction_edges(
        &mut self,
        actions: Actions,
        ui: u8,
        press_allowed: u8,
    ) {
        if self.controller_enabled {
            self.accept_gamepads_with_direction_edges(actions, ui, press_allowed);
        } else {
            if !self.controller_initialized {
                self.pending_startup_controller_sample = Some((actions, ui, press_allowed));
            }
            self.accept_gamepads(Actions::default(), 0);
        }
    }

    fn accept_controller_poll(&mut self, sample: Option<ControllerSample>) {
        let Some(sample) = sample else {
            self.accept_controller_buttons(ControllerButtons::default());
            self.accept_controller_sample_with_direction_edges(
                Actions::default(),
                0,
                UiButton::DIRECTION_MASK,
            );
            return;
        };
        let (actions, ui, press_allowed) = self.bind_controller(sample);
        self.accept_controller_buttons(sample.buttons);
        self.accept_controller_sample_with_direction_edges(actions, ui, press_allowed);
    }
}

fn parse_key(name: &str) -> Option<KeyCode> {
    serde_json::from_value(serde_json::Value::String(name.to_owned())).ok()
}

fn source_keyboard_key_label(key: KeyCode) -> String {
    if let Some(modifier) = classic_modifier(key) {
        return modifier.label.into();
    }
    use KeyCode::*;
    match key {
        ArrowUp => return "UP ARR".into(),
        ArrowDown => return "DOWN ARR".into(),
        ArrowLeft => return "LEFT ARR".into(),
        ArrowRight => return "RIGHT ARR".into(),
        Space => return "SPACE".into(),
        Enter | NumpadEnter => return "ENTER".into(),
        _ => {}
    }

    let name = format!("{key:?}");
    if let Some(letter) = name.strip_prefix("Key") {
        return letter.to_ascii_uppercase();
    }
    if let Some(digit) = name.strip_prefix("Digit") {
        if let Ok(digit) = digit.parse::<u32>() {
            return format!("KEY {}", 48 + digit);
        }
    }
    if let Some(code) = source_virtual_key_code(key) {
        return format!("KEY {code}");
    }

    // Winit can name keys with no Classic/Win32 virtual-key equivalent. Keep
    // the host label for those port-specific inputs rather than inventing a
    // numeric source code.
    name.strip_prefix("Key")
        .unwrap_or(&name)
        .to_ascii_uppercase()
}

fn source_virtual_key_code(key: KeyCode) -> Option<u32> {
    use KeyCode::*;
    Some(match key {
        Backspace | NumpadBackspace => 8,
        Tab => 9,
        Pause => 19,
        CapsLock => 20,
        Escape => 27,
        PageUp => 33,
        PageDown => 34,
        End => 35,
        Home => 36,
        Insert => 45,
        Delete => 46,
        Backquote => 192,
        Backslash => 220,
        BracketLeft => 219,
        BracketRight => 221,
        Comma => 188,
        Equal => 187,
        Minus => 189,
        Period => 190,
        Quote => 222,
        Semicolon => 186,
        Slash => 191,
        IntlBackslash => 226,
        IntlRo => 226,
        IntlYen => 220,
        ContextMenu => 93,
        SuperLeft => 91,
        SuperRight => 92,
        Meta => 91,
        Convert => 28,
        KanaMode | Lang1 => 21,
        Lang2 => 25,
        Lang3 | Katakana => 241,
        Lang4 | Hiragana => 242,
        Lang5 => 240,
        NonConvert => 29,
        NumLock => 144,
        Numpad0 => 96,
        Numpad1 => 97,
        Numpad2 => 98,
        Numpad3 => 99,
        Numpad4 => 100,
        Numpad5 => 101,
        Numpad6 => 102,
        Numpad7 => 103,
        Numpad8 => 104,
        Numpad9 => 105,
        NumpadAdd => 107,
        NumpadClear => 12,
        NumpadComma => 108,
        NumpadDecimal => 110,
        NumpadDivide => 111,
        NumpadEqual => 187,
        NumpadMultiply => 106,
        NumpadSubtract => 109,
        PrintScreen => 44,
        ScrollLock => 145,
        Power => 94,
        BrowserBack => 166,
        BrowserFavorites => 171,
        BrowserForward => 167,
        BrowserHome => 172,
        BrowserRefresh => 168,
        BrowserSearch => 170,
        BrowserStop => 169,
        LaunchApp1 => 182,
        LaunchApp2 => 183,
        LaunchMail => 180,
        MediaPlayPause => 179,
        MediaSelect => 181,
        MediaStop => 178,
        MediaTrackNext => 176,
        MediaTrackPrevious => 177,
        Sleep => 95,
        AudioVolumeDown => 174,
        AudioVolumeMute => 173,
        AudioVolumeUp => 175,
        F1 => 112,
        F2 => 113,
        F3 => 114,
        F4 => 115,
        F5 => 116,
        F6 => 117,
        F7 => 118,
        F8 => 119,
        F9 => 120,
        F10 => 121,
        F11 => 122,
        F12 => 123,
        F13 => 124,
        F14 => 125,
        F15 => 126,
        F16 => 127,
        F17 => 128,
        F18 => 129,
        F19 => 130,
        F20 => 131,
        F21 => 132,
        F22 => 133,
        F23 => 134,
        F24 => 135,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::browser::BrowserButtonSample;
    #[cfg(not(target_arch = "wasm32"))]
    use super::native::{
        fill_native_extra_button_slots, native_controller_button, native_extra_slot,
        native_trigger_axis,
    };
    use super::trigger::{
        analog_trigger_button_values, classic_trigger_axis_values,
        classic_trigger_axis_values_with_buttons, classic_trigger_routes,
    };

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn native_extra_controller_slots_map_to_gilrs_extra_buttons() {
        assert_eq!(native_controller_button(ControllerButton::Extra1), None);
        assert_eq!(native_controller_button(ControllerButton::Extra2), None);
        assert_eq!(native_controller_button(ControllerButton::Extra3), None);
        assert_eq!(native_extra_slot(ControllerButton::Extra1), Some(0));
        assert_eq!(native_extra_slot(ControllerButton::Extra2), Some(1));
        assert_eq!(native_extra_slot(ControllerButton::Extra3), Some(2));

        let mut slots = [Some(10), Some(20), None];
        fill_native_extra_button_slots(&mut slots, [20, 30, 40]);
        assert_eq!(slots, [Some(10), Some(20), Some(30)]);

        let mut raw_slots = [None; 3];
        fill_native_extra_button_slots(&mut raw_slots, [30, 10]);
        assert_eq!(raw_slots, [Some(30), Some(10), None]);
    }

    #[test]
    fn host_input_audit_partial_triggers_preserve_mapped_edges_and_neutral_capture() {
        for trigger in [
            ControllerButton::LeftTrigger,
            ControllerButton::RightTrigger,
        ] {
            let saved = crate::storage::SaveData::from_json(&format!(
                r#"{{"settings":{{"controller_bindings":{{"jump":"{}","start":"{}"}}}}}}"#,
                trigger.name(),
                trigger.name()
            ))
            .unwrap();
            let mut input = InputState::default();
            input.set_controller_bindings(&saved.settings.controller_bindings);
            for (value, down, pressed, released) in [
                (0.0, false, false, false),
                (0.1, false, false, false),
                (0.2, true, true, false),
                (0.2, true, false, false),
                (0.1, false, false, true),
                (0.2, true, true, false),
            ] {
                let axis_active = classic_trigger_routes(false, value)[1];
                let trigger_axes = match trigger {
                    ControllerButton::LeftTrigger => [axis_active, false],
                    ControllerButton::RightTrigger => [false, axis_active],
                    _ => unreachable!(),
                };
                input.accept_controller_capture_with_trigger_axes(0, trigger_axes);
                let (actions, ui) =
                    input.portable_controller_with_triggers(0, [false; 4], trigger_axes);
                input.accept_gamepads(actions, ui);
                let frame = input.take_tick();
                assert_eq!(frame.jump, down, "{trigger:?} at {value}");
                assert_eq!(frame.jump_pressed, pressed);
                assert_eq!(frame.jump_released, released);
                assert_eq!(input.ui_pressed().contains(&UiButton::Pause), pressed);
                assert_eq!(
                    input.source_controller_capture_step(true),
                    pressed.then(|| {
                        controller::Binding::TriggerAxis(match trigger {
                            ControllerButton::LeftTrigger => controller::TriggerAxis::Left,
                            ControllerButton::RightTrigger => controller::TriggerAxis::Right,
                            _ => unreachable!(),
                        })
                    })
                );
                assert!(!input.take_tick().jump_pressed);
            }
        }
    }

    #[test]
    fn host_input_audit_trigger_routes_keep_digital_and_analog_inputs_separate() {
        for trigger in [
            ControllerButton::LeftTrigger,
            ControllerButton::RightTrigger,
        ] {
            assert_eq!(classic_trigger_routes(false, 0.1), [false, false]);
            assert_eq!(classic_trigger_routes(false, 0.2), [false, true]);
            assert_eq!(classic_trigger_routes(true, 0.0), [true, false]);
            assert_eq!(classic_trigger_routes(true, 0.9), [true, true]);

            let mut input = InputState::default();
            input.set_controller_bindings(&BTreeMap::from([
                (
                    "jump".into(),
                    controller::Binding::Button(trigger).name().into(),
                ),
                (
                    "bomb".into(),
                    controller::Binding::TriggerAxis(match trigger {
                        ControllerButton::LeftTrigger => controller::TriggerAxis::Left,
                        ControllerButton::RightTrigger => controller::TriggerAxis::Right,
                        _ => unreachable!(),
                    })
                    .name()
                    .into(),
                ),
                (
                    "rope".into(),
                    controller::Binding::LegacyTrigger(match trigger {
                        ControllerButton::LeftTrigger => controller::TriggerAxis::Left,
                        ControllerButton::RightTrigger => controller::TriggerAxis::Right,
                        _ => unreachable!(),
                    })
                    .name()
                    .into(),
                ),
            ]));
            let analog_only = classic_trigger_routes(false, 0.2);
            let axes = match trigger {
                ControllerButton::LeftTrigger => [analog_only[1], false],
                ControllerButton::RightTrigger => [false, analog_only[1]],
                _ => unreachable!(),
            };
            let analog_actions = input
                .portable_controller_with_triggers(0, [false; 4], axes)
                .0;
            assert!(!analog_actions.has(Action::Jump));
            assert!(analog_actions.has(Action::Bomb));
            assert!(analog_actions.has(Action::Rope));

            let digital_only = classic_trigger_routes(true, 0.0);
            let digital_actions = input
                .portable_controller_with_triggers(
                    if digital_only[0] { trigger.mask() } else { 0 },
                    [false; 4],
                    [false; 2],
                )
                .0;
            assert!(digital_actions.has(Action::Jump));
            assert!(!digital_actions.has(Action::Bomb));
            assert!(digital_actions.has(Action::Rope));
        }
    }

    #[test]
    fn native_trigger_axes_accept_separate_and_signed_classic_z_layouts() {
        assert_eq!(
            classic_trigger_axis_values(false, false, None, None),
            [0.0, 0.0]
        );
        assert_eq!(
            classic_trigger_axis_values(true, false, Some(0.6), None),
            [0.6, 0.0]
        );
        assert_eq!(
            classic_trigger_axis_values(true, false, Some(-0.7), None),
            [0.0, 0.7]
        );
        assert_eq!(
            classic_trigger_axis_values(true, true, Some(-0.2), Some(0.6)),
            [0.4, 0.8]
        );
        assert_eq!(
            classic_trigger_axis_values(false, true, None, Some(0.8)),
            [0.0, 0.9]
        );
        // An axis mapping remains present before it has produced a sample.
        // A released unipolar trigger normalizes to zero rather than being
        // misidentified as the negative half of a signed shared axis.
        assert_eq!(
            classic_trigger_axis_values(true, true, Some(-1.0), None),
            [0.0, 0.0]
        );
        let [_, right] = classic_trigger_axis_values(true, false, Some(-0.1), None);
        assert!(!classic_trigger_routes(false, right)[1]);
        let [left, right] = classic_trigger_axis_values(true, false, Some(-0.11), None);
        assert!(!classic_trigger_routes(false, left)[1]);
        assert!(classic_trigger_routes(false, right)[1]);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn gilrs_trigger_button_aliases_preserve_axis_only_bindings() {
        assert_eq!(
            native_trigger_axis(gilrs::Button::LeftTrigger),
            Some(controller::TriggerAxis::Left)
        );
        assert_eq!(
            native_trigger_axis(gilrs::Button::RightTrigger),
            Some(controller::TriggerAxis::Right)
        );
        assert_eq!(
            native_trigger_axis(gilrs::Button::LeftTrigger2),
            Some(controller::TriggerAxis::Left)
        );
        assert_eq!(
            native_trigger_axis(gilrs::Button::RightTrigger2),
            Some(controller::TriggerAxis::Right)
        );

        let left = native_trigger_axis(gilrs::Button::LeftTrigger).unwrap();
        let values = analog_trigger_button_values([(left, true, 0.65), (left, false, 1.0)]);
        let axes = classic_trigger_axis_values_with_buttons(false, false, None, None, values);
        assert_eq!(axes, [0.65, 0.0]);
        assert_eq!(classic_trigger_routes(false, axes[0]), [false, true]);
    }

    #[test]
    fn native_xinput_trigger_values_keep_button_and_axis_bindings_live() {
        let left = controller::TriggerAxis::Left;
        let right = controller::TriggerAxis::Right;
        let analog_only = analog_trigger_button_values([(left, true, 0.6), (right, true, 0.0)]);
        assert_eq!(analog_only, [Some(0.6), Some(0.0)]);
        let axes = classic_trigger_axis_values_with_buttons(false, false, None, None, analog_only);
        assert_eq!(axes, [0.6, 0.0]);
        assert_eq!(classic_trigger_routes(false, axes[0]), [false, true]);
        assert_eq!(classic_trigger_routes(true, 0.9), [true, true]);
        assert_eq!(
            classic_trigger_axis_values_with_buttons(
                false,
                false,
                None,
                None,
                analog_trigger_button_values([(left, true, 1.2), (right, true, -0.2)]),
            ),
            [1.0, 0.0]
        );
        let digital_and_analog = analog_trigger_button_values([
            (left, false, 1.0),
            (right, false, 1.0),
            (left, true, 0.6),
        ]);
        assert_eq!(digital_and_analog, [Some(0.6), None]);
        assert_eq!(
            classic_trigger_axis_values_with_buttons(false, false, None, None, digital_and_analog,),
            [0.6, 0.0]
        );
        let digital_samples =
            analog_trigger_button_values([(left, false, 1.0), (right, false, 1.0)]);
        assert_eq!(digital_samples, [None, None]);
        let digital_triggers =
            classic_trigger_axis_values_with_buttons(false, false, None, None, digital_samples);
        assert_eq!(digital_triggers, [0.0, 0.0]);
        assert_eq!(
            classic_trigger_routes(true, digital_triggers[0]),
            [true, false]
        );
        assert_eq!(
            classic_trigger_routes(true, digital_triggers[1]),
            [true, false]
        );

        let mut input = InputState::default();
        input.set_controller_bindings(&BTreeMap::from([
            ("jump".into(), "LeftTriggerAxis".into()),
            ("bomb".into(), "LeftTriggerButton".into()),
        ]));
        let digital_routes = classic_trigger_routes(true, digital_triggers[0]);
        let button_only = input
            .portable_controller_with_triggers(
                if digital_routes[0] {
                    ControllerButton::LeftTrigger.mask()
                } else {
                    0
                },
                [false; 4],
                [digital_routes[1], false],
            )
            .0;
        assert!(!button_only.has(Action::Jump));
        assert!(button_only.has(Action::Bomb));
        let xinput_axis = input
            .portable_controller_with_triggers(0, [false; 4], [axes[0] > 0.1, axes[1] > 0.1])
            .0;
        assert!(xinput_axis.has(Action::Jump));
        assert!(!xinput_axis.has(Action::Bomb));
        let full_xinput_pull = classic_trigger_routes(true, 0.9);
        let full_xinput_actions = input
            .portable_controller_with_triggers(
                if full_xinput_pull[0] {
                    ControllerButton::LeftTrigger.mask()
                } else {
                    0
                },
                [false; 4],
                [full_xinput_pull[1], false],
            )
            .0;
        assert!(full_xinput_actions.has(Action::Jump));
        assert!(full_xinput_actions.has(Action::Bomb));

        let mut capture = InputState::default();
        let xinput_routes = classic_trigger_routes(false, axes[0]);
        capture.accept_controller_capture_with_trigger_axes(0, [xinput_routes[1], false]);
        assert_eq!(
            capture.source_controller_capture_step(true),
            Some(controller::Binding::TriggerAxis(
                controller::TriggerAxis::Left
            ))
        );
        capture.accept_controller_capture_with_trigger_axes(0, [false; 2]);
        assert_eq!(capture.source_controller_capture_step(true), None);
        capture.accept_controller_capture_with_trigger_axes(
            ControllerButton::LeftTrigger.mask() | ControllerButton::Select.mask(),
            [true, false],
        );
        assert_eq!(
            capture.source_controller_capture_step(true),
            Some(controller::Binding::Button(ControllerButton::LeftTrigger))
        );

        // The analog axis sample remains the signed source Z split when a
        // device advertises one shared LeftZ axis and no RightZ axis.
        assert_eq!(
            classic_trigger_axis_values_with_buttons(true, false, Some(-0.7), None, [None, None],),
            [0.0, 0.7]
        );
    }

    #[test]
    fn startup_gamepad_availability_is_distinct_from_the_saved_preference() {
        assert!(!startup_controller_enabled(false, false));
        assert!(!startup_controller_enabled(false, true));
        assert!(!startup_controller_enabled(true, false));
        assert!(startup_controller_enabled(true, true));
    }

    #[test]
    fn startup_controller_mode_accepts_controls_already_held_at_launch() {
        let mut input = InputState::default();
        let mut actions = Actions::default();
        actions.set(Action::Jump, true);
        // App startup samples controller availability before applying the
        // saved option. Preserve that held sample for Classic's first step.
        input.accept_controller_sample(actions, 0);
        input.initialize_controller_enabled(true);
        let frame = input.take_tick();
        assert!(frame.jump);
        assert!(frame.jump_pressed);
    }

    #[test]
    fn browser_gamepad_unmapped_buttons_work_but_unknown_directions_are_not_guessed() {
        // The browser may expose a connected joystick with mapping="".
        // GameMaker still queries numbered buttons (Jump defaults to button 2),
        // so preserve button ordinals for the configurable action bindings.
        // With no user calibration, raw axes and d-pad positions stay neutral.
        let mut input = InputState::default();
        input.set_controller_enabled(true);
        input.accept_browser_controller_sample(&[], &[0.0, 0.0], false);
        input.take_tick();
        let mut buttons = vec![BrowserButtonSample::default(); 2];
        buttons[1] = BrowserButtonSample {
            pressed: true,
            value: 1.0,
        };
        input.accept_browser_controller_sample(&buttons, &[0.0, 0.0], false);
        let tick = input.take_tick();
        assert!(tick.jump && tick.jump_pressed);
        assert!(!tick.attack);
        assert_eq!(
            input.source_controller_capture_step(true),
            Some(controller::Binding::Button(ControllerButton::East))
        );

        input.accept_browser_controller_sample(&[], &[0.0, 0.0], false);
        input.take_tick();
        assert_eq!(input.source_controller_capture_step(true), None);
        let mut extra = vec![BrowserButtonSample::default(); 20];
        extra[19] = BrowserButtonSample {
            pressed: true,
            value: 1.0,
        };
        input.accept_browser_controller_sample(&extra, &[0.0, 0.0], false);
        assert_eq!(
            input.source_controller_capture_step(true),
            Some(controller::Binding::Button(ControllerButton::Extra3))
        );

        input.accept_browser_controller_sample(&[], &[0.0, -1.0], false);
        let tick = input.take_tick();
        assert!(!tick.jump);
        assert!(!tick.up);
        assert!(!tick.up_pressed);
        assert_eq!(input.source_controller_capture_step(true), None);

        let mut unknown_dpad = vec![BrowserButtonSample::default(); 13];
        unknown_dpad[ControllerButton::DPadUp as usize] = BrowserButtonSample {
            pressed: true,
            value: 1.0,
        };
        input.accept_browser_controller_sample(&unknown_dpad, &[0.0, 0.0], false);
        assert!(!input.take_tick().up);
        assert_eq!(
            input.source_controller_capture_step(true),
            Some(controller::Binding::Button(ControllerButton::DPadUp))
        );
        input.accept_browser_controller_sample(&[], &[0.0, 0.0], false);
        input.take_tick();
        assert_eq!(input.source_controller_capture_step(true), None);

        buttons[1] = BrowserButtonSample {
            pressed: false,
            value: 0.6,
        };
        input.accept_browser_controller_sample(&buttons, &[0.0, 0.0], false);
        let tick = input.take_tick();
        assert!(tick.jump && tick.jump_pressed);
        assert_eq!(
            input.source_controller_capture_step(true),
            Some(controller::Binding::Button(ControllerButton::East))
        );

        input.accept_browser_controller_sample(&[], &[0.0, 0.0], false);
        input.take_tick();
        assert_eq!(input.source_controller_capture_step(true), None);
        let mut trigger = vec![BrowserButtonSample::default(); 7];
        trigger[ControllerButton::LeftTrigger as usize] = BrowserButtonSample {
            pressed: true,
            value: 1.0,
        };
        input.accept_browser_controller_sample(&trigger, &[0.0, 0.0], false);
        let tick = input.take_tick();
        assert!(tick.bomb_pressed);
        assert_eq!(
            input.source_controller_capture_step(true),
            Some(controller::Binding::Button(ControllerButton::LeftTrigger))
        );

        input.set_controller_bindings(&BTreeMap::from([("attack".into(), "Extra3".into())]));
        input.accept_browser_controller_sample(&[], &[0.0, 0.0], false);
        input.take_tick();
        let mut remapped = vec![BrowserButtonSample::default(); 20];
        remapped[ControllerButton::Extra3 as usize] = BrowserButtonSample {
            pressed: true,
            value: 1.0,
        };
        input.accept_browser_controller_sample(&remapped, &[0.0, 0.0], false);
        let tick = input.take_tick();
        assert!(tick.attack && tick.attack_pressed);
    }

    #[test]
    fn browser_standard_trigger_axis_and_button_bindings_use_separate_routes() {
        let mut input = InputState::default();
        input.set_controller_enabled(true);
        input.set_controller_bindings(&BTreeMap::from([
            ("jump".into(), "LeftTriggerAxis".into()),
            ("bomb".into(), "LeftTriggerButton".into()),
            ("rope".into(), "LeftTrigger".into()),
        ]));
        // Rebinding blocks controls already held until a neutral sample, so
        // prime the browser adapter before testing the fresh analog press.
        input.accept_browser_controller_sample(&[], &[0.0, 0.0], true);
        input.take_tick();

        let mut buttons = vec![BrowserButtonSample::default(); 7];
        buttons[ControllerButton::LeftTrigger as usize] = BrowserButtonSample {
            pressed: false,
            value: 0.2,
        };
        input.accept_browser_controller_sample(&buttons, &[0.0, 0.0], true);
        let frame = input.take_tick();
        assert!(frame.jump && frame.jump_pressed);
        assert!(!frame.bomb_pressed);
        assert!(frame.rope_pressed);
        assert_eq!(
            input.source_controller_capture_step(true),
            Some(controller::Binding::TriggerAxis(
                controller::TriggerAxis::Left
            ))
        );

        input.accept_browser_controller_sample(&[], &[0.0, 0.0], true);
        input.take_tick();
        assert_eq!(input.source_controller_capture_step(true), None);
        buttons[ControllerButton::LeftTrigger as usize] = BrowserButtonSample {
            pressed: true,
            value: 0.7,
        };
        input.accept_browser_controller_sample(&buttons, &[0.0, 0.0], true);
        let frame = input.take_tick();
        assert!(frame.jump && frame.jump_pressed);
        assert!(frame.bomb_pressed);
        assert!(frame.rope_pressed);
        assert_eq!(
            input.source_controller_capture_step(true),
            Some(controller::Binding::Button(ControllerButton::LeftTrigger))
        );
    }

    #[test]
    fn browser_standard_gamepad_mapping_uses_canonical_stick_and_dpad() {
        let mut input = InputState::default();
        input.set_controller_enabled(true);

        let mut custom = controller::BrowserDirectionBindings::default();
        custom.set(0, controller::BrowserGamepadControl::Button { index: 20 });
        input.set_browser_direction_bindings(custom);
        input.accept_browser_controller_sample(&[], &[0.0, 0.0], true);
        input.take_tick();

        input.accept_browser_controller_sample(&[], &[0.0, -1.0], true);
        let stick = input.take_tick();
        assert!(stick.up && stick.up_pressed);
        assert!(!stick.left);

        input.accept_browser_controller_sample(&[], &[0.0, 0.0], true);
        input.take_tick();
        let mut dpad = vec![BrowserButtonSample::default(); 16];
        dpad[ControllerButton::DPadUp as usize] = BrowserButtonSample {
            pressed: true,
            value: 1.0,
        };
        input.accept_browser_controller_sample(&dpad, &[0.0, 0.0], true);
        let pov = input.take_tick();
        assert!(pov.up && pov.up_pressed);
    }

    #[test]
    fn browser_calibrated_directions_capture_raw_controls_and_keep_release_edges() {
        let mut input = InputState::default();
        input.set_controller_enabled(true);
        let mut bindings = controller::BrowserDirectionBindings::default();
        bindings.set(
            0,
            controller::BrowserGamepadControl::Axis {
                index: 2,
                positive: false,
            },
        );
        bindings.set(
            1,
            controller::BrowserGamepadControl::Axis {
                index: 2,
                positive: true,
            },
        );
        bindings.set(
            2,
            controller::BrowserGamepadControl::Axis {
                index: 0,
                positive: true,
            },
        );
        bindings.set(3, controller::BrowserGamepadControl::Button { index: 23 });
        input.set_browser_direction_bindings(bindings);

        let neutral = vec![BrowserButtonSample::default(); 24];
        input.accept_browser_controller_sample(&neutral, &[0.0, 0.0, 0.0], false);
        input.take_tick();
        assert_eq!(input.take_browser_direction_press(), None);

        input.accept_browser_controller_sample(&neutral, &[0.0, 0.0, -1.0], false);
        let left = input.take_tick();
        assert!(left.left);
        input.accept_browser_controller_sample(&neutral, &[0.0, 0.0, -1.0], false);
        assert!(!input.take_tick().left_released);
        input.accept_browser_controller_sample(&neutral, &[0.0, 0.0, 0.0], false);
        let released_left = input.take_tick();
        assert!(!released_left.left);
        assert!(released_left.left_released);

        input.accept_browser_controller_sample(&neutral, &[0.0, 0.0, 1.0], false);
        assert!(input.take_tick().right);
        input.accept_browser_controller_sample(&neutral, &[0.0, 0.0, 0.0], false);
        let released_right = input.take_tick();
        assert!(!released_right.right);
        assert!(released_right.right_released);

        input.accept_browser_controller_sample(&neutral, &[1.0, 0.0, 0.0], false);
        assert!(input.take_tick().up);
        let mut down = neutral.clone();
        down[23] = BrowserButtonSample {
            pressed: true,
            value: 1.0,
        };
        input.accept_browser_controller_sample(&down, &[0.0, 0.0, 0.0], false);
        let tick = input.take_tick();
        assert!(tick.down);
        assert!(!tick.up);
        input.accept_browser_controller_sample(&neutral, &[0.0, 0.0, 0.0], false);
        assert!(!input.take_tick().down);
    }

    #[test]
    fn browser_direction_capture_is_single_control_and_requires_neutral_between_strokes() {
        let mut input = InputState::default();
        input.accept_browser_controller_sample(&[], &[0.0, 0.0], false);
        assert_eq!(input.take_browser_direction_press(), None);

        input.accept_browser_controller_sample(&[], &[-0.8, 0.8], false);
        assert_eq!(input.take_browser_direction_press(), None);
        input.accept_browser_controller_sample(&[], &[-0.8, 0.0], false);
        assert_eq!(input.take_browser_direction_press(), None);
        input.accept_browser_controller_sample(&[], &[0.0, 0.0], false);

        input.accept_browser_controller_sample(&[], &[-0.8, 0.0], false);
        assert_eq!(
            input.take_browser_direction_press(),
            Some(controller::BrowserGamepadControl::Axis {
                index: 0,
                positive: false,
            })
        );
        input.accept_browser_controller_sample(&[], &[-0.9, 0.0], false);
        assert_eq!(input.take_browser_direction_press(), None);
        input.accept_browser_controller_sample(&[], &[0.0, 0.0], false);

        let mut buttons = vec![BrowserButtonSample::default(); 25];
        buttons[24] = BrowserButtonSample {
            pressed: true,
            value: 1.0,
        };
        input.accept_browser_controller_sample(&buttons, &[0.0, 0.0], false);
        assert_eq!(
            input.take_browser_direction_press(),
            Some(controller::BrowserGamepadControl::Button { index: 24 })
        );

        input.accept_browser_controller_sample(&[], &[0.0, 0.0], false);
        input.accept_browser_controller_sample(&[], &[0.8, 0.0], false);
        input.accept_browser_controller_sample(&[], &[0.0, 0.0], false);
        input.accept_browser_controller_sample(&buttons, &[0.0, 0.0], false);
        assert_eq!(
            input.take_browser_direction_press(),
            Some(controller::BrowserGamepadControl::Axis {
                index: 0,
                positive: true,
            })
        );
        assert_eq!(input.take_browser_direction_press(), None);
    }

    #[test]
    fn diagonal_directions_hold_motion_and_keep_source_release_edges() {
        for (diagonal, cardinal, is_up) in [
            (
                [false, true, true, false],
                [false, false, true, false],
                true,
            ),
            (
                [false, true, false, true],
                [false, false, false, true],
                false,
            ),
        ] {
            let mut input = InputState::default();
            let (actions, ui, edges) = input.portable_controller_with_direction_edges(0, diagonal);
            input.accept_gamepads_with_direction_edges(actions, ui, edges);
            let tick = input.take_tick();
            assert!(tick.right);
            assert_eq!(tick.up, is_up);
            assert_eq!(tick.down, !is_up);
            assert!(!tick.up_pressed && !tick.down_pressed);
            assert!(
                !tick.right_released,
                "first diagonal sample has no prior edge"
            );
            assert!(input.ui_pressed().is_empty());

            // Classic clears cardinal direction releases before applying its
            // diagonal holds. Right therefore stays held while also reporting
            // a release edge on every stable NE/SE sample.
            let (actions, ui, edges) = input.portable_controller_with_direction_edges(0, diagonal);
            input.accept_gamepads_with_direction_edges(actions, ui, edges);
            let tick = input.take_tick();
            assert!(tick.right && tick.right_released);
            assert_eq!(tick.up, is_up);
            assert_eq!(tick.down, !is_up);

            // Changing NE to N or SE to S keeps the vertical direction held.
            let (actions, ui, edges) = input.portable_controller_with_direction_edges(0, cardinal);
            input.accept_gamepads_with_direction_edges(actions, ui, edges);
            let tick = input.take_tick();
            assert!(!tick.right);
            assert!(tick.right_released);
            assert_eq!(tick.up, is_up);
            assert_eq!(tick.down, !is_up);
            assert!(!tick.up_pressed && !tick.down_pressed);
            assert!(input.ui_pressed().is_empty());

            let (actions, ui, edges) =
                input.portable_controller_with_direction_edges(0, [false; 4]);
            input.accept_gamepads_with_direction_edges(actions, ui, edges);
            input.take_tick();
            let (actions, ui, edges) = input.portable_controller_with_direction_edges(0, cardinal);
            input.accept_gamepads_with_direction_edges(actions, ui, edges);
            let tick = input.take_tick();
            assert_eq!(tick.up_pressed, is_up, "fresh cardinal Up press");
            assert_eq!(tick.down_pressed, !is_up, "fresh cardinal Down press");
            assert_eq!(
                input.ui_pressed(),
                vec![if is_up { UiButton::Up } else { UiButton::Down }]
            );
        }
    }

    #[test]
    fn source_controller_press_hold_and_release_each_follow_the_source_tick_latch() {
        let mut input = InputState::default();
        input.sample_controller_buttons_for_test(0);
        assert_eq!(input.take_source_tick_phased().0, InputFrame::default());

        input.sample_controller_buttons_for_test(ControllerButton::East.mask());
        let before_publish = input.take_source_tick_phased().0;
        assert!(!before_publish.jump && !before_publish.jump_pressed);

        let pressed = input.take_source_tick_phased().0;
        assert!(pressed.jump && pressed.jump_pressed);
        let held = input.take_source_tick_phased().0;
        assert!(held.jump && !held.jump_pressed && !held.jump_released);

        input.sample_controller_buttons_for_test(0);
        let before_release = input.take_source_tick_phased().0;
        assert!(before_release.jump && !before_release.jump_released);
        let released = input.take_source_tick_phased().0;
        assert!(!released.jump && released.jump_released);
        let after_release = input.take_source_tick_phased().0;
        assert!(!after_release.jump && !after_release.jump_released);
    }

    #[test]
    fn source_tick_keeps_keyboard_immediate_while_controller_waits_one_tick() {
        let mut input = InputState::default();
        input.sample_controller_buttons_for_test(0);
        input.take_source_tick_phased();

        input.sample_controller_buttons_for_test(ControllerButton::South.mask());
        input.key(KeyCode::KeyZ, true, false);
        let current_tick = input.take_source_tick_phased().0;
        assert!(current_tick.jump && current_tick.jump_pressed);
        assert!(!current_tick.attack && !current_tick.attack_pressed);

        let next_tick = input.take_source_tick_phased().0;
        assert!(next_tick.attack && next_tick.attack_pressed);
        assert!(next_tick.jump && !next_tick.jump_pressed);
    }

    #[test]
    fn source_gameplay_controller_tap_between_ticks_is_ignored() {
        let mut input = InputState::default();
        input.sample_controller_buttons_for_test(0);
        input.take_source_tick_phased();
        input.sample_controller_buttons_for_test(ControllerButton::East.mask());
        input.sample_controller_buttons_for_test(0);

        for _ in 0..2 {
            let frame = input.take_source_tick_phased().0;
            assert!(!frame.jump && !frame.jump_pressed && !frame.jump_released);
        }
    }

    #[test]
    fn source_controller_capture_ignores_between_step_taps_and_samples_held_buttons() {
        let mut input = InputState::default();
        let east = ControllerButton::East.mask();

        input.sample_controller_buttons_for_test(0);
        assert_eq!(input.source_controller_capture_step(true), None);

        input.sample_controller_buttons_for_test(east);
        input.sample_controller_buttons_for_test(0);
        assert_eq!(input.source_controller_capture_step(true), None);

        input.sample_controller_buttons_for_test(east);
        assert_eq!(
            input.source_controller_capture_step(true),
            Some(controller::Binding::Button(ControllerButton::East))
        );
        input.set_controller_bindings(&BTreeMap::new());
        assert_eq!(input.source_controller_capture_step(true), None);

        input.sample_controller_buttons_for_test(0);
        assert_eq!(input.source_controller_capture_step(true), None);
        input.sample_controller_buttons_for_test(east);
        assert_eq!(
            input.source_controller_capture_step(true),
            Some(controller::Binding::Button(ControllerButton::East))
        );
    }

    #[test]
    fn source_pause_bomb_and_rope_ignore_controller_taps_between_ticks() {
        let mut input = InputState::default();
        input.sample_controller_buttons_for_test(0);
        input.take_source_tick_phased();

        for (button, bomb_pressed, rope_pressed) in [
            (ControllerButton::LeftTrigger, true, false),
            (ControllerButton::RightTrigger, false, true),
            (ControllerButton::Start, false, false),
        ] {
            input.sample_controller_buttons_for_test(button.mask());
            input.sample_controller_buttons_for_test(0);
            if button == ControllerButton::Start {
                assert_eq!(input.ui_pressed(), [UiButton::Pause]);
            }

            assert_eq!(
                input.pending_source_tick_controller_edges(),
                SourceScreenActionEdges::default(),
                "{button:?} tap released before the fixed tick must not enter the source latch"
            );
            // The immediate input frame still receives the event-rate edges.
            let immediate = input.take_tick();
            assert_eq!(immediate.bomb_pressed, bomb_pressed);
            assert_eq!(immediate.rope_pressed, rope_pressed);

            let (_, _, sampled) = input.take_source_tick_phased();
            assert_eq!(sampled, SourceScreenActionEdges::default());
        }
    }

    #[test]
    fn suspension_discards_pending_controller_pulses_but_keeps_published_levels() {
        let mut input = InputState::default();
        input.sample_controller_buttons_for_test(0);
        input.take_source_tick_phased();
        input.sample_controller_buttons_for_test(ControllerButton::East.mask());
        assert!(!input.take_source_tick_phased().0.jump);
        input.key(KeyCode::KeyZ, true, false);

        // The gamepad Step published Jump after the last Player Step. Losing
        // focus clears that pending edge but keeps its held level.
        input.clear_for_suspension();
        let resumed = input.take_source_tick_phased().0;
        assert!(resumed.jump);
        assert!(!resumed.jump_pressed && !resumed.jump_released);

        input.sample_controller_buttons_for_test(0);
        assert!(input.take_source_tick_phased().0.jump);
        let released = input.take_source_tick_phased().0;
        assert!(!released.jump && released.jump_released);
    }

    #[test]
    fn physical_music_key_ignores_bindings_repeat_and_synthetic_replays() {
        let mut input = InputState::default();
        input.set_bindings(&BTreeMap::from([("jump".into(), "KeyM".into())]));
        input.music_key(KeyCode::KeyM, true, false, false, true);
        input.key(KeyCode::KeyM, true, false);
        input.key(KeyCode::KeyM, false, false);
        let first = input.take_tick();
        assert!(first.music_pressed && first.jump_pressed);
        assert!(!input.take_tick().music_pressed);
        for (repeat, synthetic) in [(true, false), (false, true)] {
            input.music_key(KeyCode::KeyM, true, repeat, synthetic, true);
            assert!(!input.take_tick().music_pressed);
        }
        input.music_key(KeyCode::KeyN, true, false, false, true);
        assert!(!input.take_tick().music_pressed);
        input.set_bindings(&BTreeMap::from([("jump".into(), "".into())]));
        input.music_key(KeyCode::KeyM, true, false, false, true);
        assert!(input.take_tick().music_pressed);
    }
    #[test]
    fn continuously_paused_music_edge_is_discarded_without_resume_replay() {
        let mut input = InputState::default();
        input.music_key(KeyCode::KeyM, true, false, false, false);
        input.music_key(KeyCode::KeyM, false, false, false, false);
        assert!(!input.take_music_pressed());
        assert!(!input.take_tick().music_pressed);
        // Resume alone does not synthesize a new physical event.
        assert!(!input.take_music_pressed());
        input.music_key(KeyCode::KeyM, true, false, false, true);
        assert!(input.take_music_pressed());
        assert!(!input.take_tick().music_pressed);
        input.music_key(KeyCode::KeyM, true, false, false, true);
        input.clear_edges();
        assert!(!input.take_tick().music_pressed);
    }
    use super::*;

    fn remap_sample(input: &mut InputState, held: u32) {
        let directions = [
            ControllerButton::DPadLeft,
            ControllerButton::DPadRight,
            ControllerButton::DPadUp,
            ControllerButton::DPadDown,
        ]
        .map(|button| held & button.mask() != 0);
        let (actions, ui) = input.portable_controller(held, directions);
        input.accept_controller_capture(held);
        input.accept_gamepads(actions, ui);
    }

    #[test]
    fn controller_remap_defaults_preserve_every_ordinary_button_and_menu_edge() {
        let mut input = InputState::default();
        for button in controller::ALL {
            remap_sample(&mut input, 0);
            input.take_tick();
            input.ui_pressed();
            remap_sample(&mut input, button.mask());
            let tick = input.take_tick();
            assert_eq!(tick.jump, button == ControllerButton::East);
            assert_eq!(tick.jump_pressed, button == ControllerButton::East);
            assert_eq!(tick.attack, button == ControllerButton::South);
            assert_eq!(tick.attack_pressed, button == ControllerButton::South);
            assert_eq!(tick.cycle_pressed, button == ControllerButton::West);
            assert_eq!(tick.run, button == ControllerButton::LeftShoulder);
            assert_eq!(tick.bomb_pressed, button == ControllerButton::LeftTrigger);
            assert_eq!(tick.rope_pressed, button == ControllerButton::RightTrigger);
            assert_eq!(tick.flare_pressed, button == ControllerButton::North);
            assert_eq!(tick.pay_pressed, button == ControllerButton::RightShoulder);
            assert_eq!(tick.left, button == ControllerButton::DPadLeft);
            assert_eq!(tick.right, button == ControllerButton::DPadRight);
            assert_eq!(tick.up, button == ControllerButton::DPadUp);
            assert_eq!(tick.down, button == ControllerButton::DPadDown);
            let expected = match button {
                ControllerButton::South => vec![UiButton::Confirm],
                ControllerButton::East => vec![UiButton::Cancel],
                ControllerButton::Start => vec![UiButton::Pause],
                ControllerButton::DPadLeft => vec![UiButton::Left],
                ControllerButton::DPadRight => vec![UiButton::Right],
                ControllerButton::DPadUp => vec![UiButton::Up],
                ControllerButton::DPadDown => vec![UiButton::Down],
                _ => vec![],
            };
            assert_eq!(input.ui_pressed(), expected);
            remap_sample(&mut input, button.mask());
            let repeat = input.take_tick();
            assert!(!repeat.jump_pressed && !repeat.attack_pressed && !repeat.pay_pressed);
            assert!(input.ui_pressed().is_empty());
        }
    }

    #[test]
    fn controller_remapped_attack_routes_menu_confirm_and_start_remains_remappable() {
        let mut input = InputState::default();
        input.set_controller_bindings(&BTreeMap::from([
            ("jump".into(), "East".into()),
            ("attack".into(), "West".into()),
            ("start".into(), "Mode".into()),
        ]));
        remap_sample(&mut input, 0);
        remap_sample(&mut input, ControllerButton::West.mask());
        let tick = input.take_tick();
        assert!(tick.attack && tick.attack_pressed && !tick.jump);
        assert_eq!(input.ui_pressed(), vec![UiButton::Confirm]);
        remap_sample(&mut input, 0);
        input.take_tick();
        remap_sample(&mut input, ControllerButton::South.mask());
        let tick = input.take_tick();
        assert!(!tick.attack && !tick.jump);
        assert!(input.ui_pressed().is_empty());
        remap_sample(&mut input, 0);
        input.take_tick();
        remap_sample(&mut input, ControllerButton::East.mask());
        let tick = input.take_tick();
        assert!(tick.jump && tick.jump_pressed && !tick.attack);
        assert_eq!(input.ui_pressed(), vec![UiButton::Cancel]);
        remap_sample(&mut input, 0);
        input.take_tick();
        remap_sample(&mut input, ControllerButton::Start.mask());
        assert!(input.ui_pressed().is_empty());
        remap_sample(&mut input, 0);
        remap_sample(&mut input, ControllerButton::Mode.mask());
        assert_eq!(input.ui_pressed(), vec![UiButton::Pause]);
        input.set_controller_enabled(true);
        assert_eq!(input.action_label("attack"), "WEST BUTTON");
        assert_eq!(input.action_label("pause"), "MODE");
        input.set_controller_enabled(false);
        assert_eq!(input.action_label("attack"), "X");
    }

    #[test]
    fn remapped_attack_on_east_does_not_also_emit_the_port_cancel_edge() {
        let mut input = InputState::default();
        input.set_controller_bindings(&BTreeMap::from([("attack".into(), "East".into())]));
        remap_sample(&mut input, 0);
        remap_sample(&mut input, ControllerButton::East.mask());
        assert!(input.take_tick().attack_pressed);
        assert_eq!(input.ui_pressed(), vec![UiButton::Confirm]);
    }

    #[test]
    fn controller_remap_preserves_independent_keyboard_release_and_duplicate_actions() {
        let mut input = InputState::default();
        input.set_controller_bindings(&BTreeMap::from([
            ("attack".into(), "East".into()),
            ("jump".into(), "East".into()),
        ]));
        remap_sample(&mut input, 0);
        input.key(KeyCode::KeyX, true, false);
        input.take_tick();
        remap_sample(&mut input, ControllerButton::East.mask());
        let tick = input.take_tick();
        assert!(tick.attack && tick.attack_pressed && tick.jump && tick.jump_pressed);
        remap_sample(&mut input, 0);
        let tick = input.take_tick();
        assert!(tick.attack && tick.attack_released && tick.jump_released && !tick.jump);
        assert!(!input.take_tick().attack_released);
        remap_sample(&mut input, ControllerButton::East.mask());
        input.take_tick();
        input.key(KeyCode::KeyX, false, false);
        let tick = input.take_tick();
        assert!(tick.attack && tick.attack_released && tick.jump);
    }

    #[test]
    fn controller_remap_capture_requires_all_neutral_and_prioritizes_buttons_before_triggers() {
        let mut input = InputState::default();
        let first = ControllerButton::South.mask() | ControllerButton::LeftTrigger.mask();
        input.accept_controller_capture_with_trigger_axes(first, [true, false]);
        assert_eq!(
            input.source_controller_capture_step(true),
            Some(controller::Binding::Button(ControllerButton::South))
        );
        input.accept_controller_capture(first | ControllerButton::West.mask());
        assert_eq!(input.source_controller_capture_step(true), None);
        input.accept_controller_capture(ControllerButton::West.mask());
        assert_eq!(input.source_controller_capture_step(true), None);
        input.accept_controller_capture(0);
        assert_eq!(input.source_controller_capture_step(true), None);
        input.accept_controller_capture(ControllerButton::LeftTrigger.mask());
        assert_eq!(
            input.source_controller_capture_step(true),
            Some(controller::Binding::Button(ControllerButton::LeftTrigger))
        );
        input.accept_controller_capture(0);
        assert_eq!(input.source_controller_capture_step(true), None);
        input.accept_controller_capture(ControllerButton::RightTrigger.mask());
        assert_eq!(
            input.source_controller_capture_step(true),
            Some(controller::Binding::Button(ControllerButton::RightTrigger))
        );
        assert_eq!(input.source_controller_capture_step(true), None);
    }

    #[test]
    fn controller_activity_focus_and_screen_clear_require_release() {
        let mut input = InputState::default();
        let held = ControllerButton::South.mask();
        input.clear();
        input.accept_controller_capture(held);
        assert!(!input.take_controller_activity());
        input.accept_controller_capture(0);
        input.accept_controller_capture(held);
        input.clear_edges();
        input.accept_controller_capture(held);
        assert!(!input.take_controller_activity());
        input.accept_controller_capture(0);
        input.accept_controller_capture(held);
        input.clear_gameplay();
        input.accept_controller_capture(held);
        assert!(!input.take_controller_activity());
        input.accept_controller_capture(0);
        input.accept_controller_capture(held);
        assert!(input.take_controller_activity());
    }

    #[test]
    fn controller_activity_retains_short_strokes_and_consumes_them_once() {
        let mut input = InputState::default();
        input.accept_controller_capture(ControllerButton::South.mask());
        input.accept_controller_capture(0);
        input.accept_controller_capture(ControllerButton::West.mask());
        input.accept_controller_capture(0);
        assert!(input.take_controller_activity());
        assert!(!input.take_controller_activity());
    }

    #[test]
    fn unknown_controller_button_consumes_raw_stroke_without_blocking_source_capture() {
        let mut input = InputState::default();
        let unknown = 1_u32 << 31;
        let south = ControllerButton::South.mask();

        input.accept_controller_capture(unknown);
        assert!(!input.take_controller_activity());
        assert_eq!(input.source_controller_capture_step(true), None);

        input.accept_controller_capture(unknown | south);
        assert!(!input.take_controller_activity());
        assert_eq!(
            input.source_controller_capture_step(true),
            Some(controller::Binding::Button(ControllerButton::South))
        );
    }

    fn mixed_source_floor() -> spelunky_core::Game {
        use spelunky_core::{Area, Game, PlayerState, RulesPreset, Vec2, World};
        let mut game = Game::shell(7, RulesPreset::Classic);
        game.world = World::new(40, 30, Area::Mines, 1);
        for x in 0..40 {
            game.world.set_tile(x, 10, "oBrick");
        }
        game.player.pos = Vec2::new(88.0, 152.0);
        game.player.previous_pos = game.player.pos;
        game.player.state = PlayerState::Standing;
        game.player.grounded = true;
        game
    }

    #[test]
    fn mixed_source_horizontal_release_nudges_actual_step_while_other_device_holds() {
        for (action, key, direction) in [
            (Action::Left, KeyCode::ArrowLeft, -1.0),
            (Action::Right, KeyCode::ArrowRight, 1.0),
        ] {
            for release_keyboard in [false, true] {
                let mut game = mixed_source_floor();
                let mut input = InputState::default();
                let mut pad = Actions::default();
                pad.set(action, true);
                input.key(key, true, false);
                input.accept_gamepads(pad, 0);
                game.step(&input.take_tick());
                assert_eq!(
                    game.player.vel.x, 0.0,
                    "source waits two held ticks before acceleration"
                );
                if release_keyboard {
                    input.key(key, false, false);
                } else {
                    input.accept_gamepads(Actions::default(), 0);
                }
                let tick = input.take_tick();
                assert!(tick.left || tick.right);
                game.step(&tick);
                // characterStepEvent release acceleration0.5, ground friction0.6.
                assert!(
                    (game.player.vel.x - direction * 0.3).abs() < 1e-10,
                    "independent release missing: keyboard={release_keyboard} action={action:?} vel={:?}",
                    game.player.vel
                );
                let next = input.take_tick();
                assert!(!next.left_released && !next.right_released);
            }
        }
    }

    #[test]
    fn mixed_source_bow_release_fires_actual_step_while_other_device_still_attacks() {
        for release_keyboard in [false, true] {
            let mut game = mixed_source_floor();
            let mut input = InputState::default();
            let id = game.world.spawn("oBow", game.player.pos);
            game.player.held = Some(id);
            game.world.entity_mut(id).unwrap().held = true;
            game.data.insert("arrows".into(), 3.0);
            let mut pad = Actions::default();
            pad.set(Action::Attack, true);
            input.key(KeyCode::KeyX, true, false);
            input.accept_gamepads(pad, 0);
            game.step(&input.take_tick());
            assert_eq!(game.player.data.get("bow_armed"), Some(&1.0));
            let before = game.player.data["bow_strength"];
            if release_keyboard {
                input.key(KeyCode::KeyX, false, false);
            } else {
                input.accept_gamepads(Actions::default(), 0);
            }
            let tick = input.take_tick();
            assert!(tick.attack);
            game.step(&tick);
            let arrows: Vec<_> = game
                .world
                .entities
                .iter()
                .filter(|e| e.alive && e.object == "oArrow")
                .collect();
            assert_eq!(
                arrows.len(),
                1,
                "source checkAttackReleased must fire while other device holds"
            );
            assert_eq!(game.data["arrows"], 2.0);
            assert_eq!(game.player.data["bow_armed"], 0.0);
            // Source charges0.2 before release, even in the same Step.
            assert!((arrows[0].vel.x.abs() - (1.0 + before + 0.2)).abs() < 1e-10);
            game.step(&input.take_tick());
            assert_eq!(game.data["arrows"], 2.0, "held other device fired twice");
        }
    }

    #[test]
    fn mixed_source_donation_fresh_press_changes_selection_while_other_device_holds() {
        for keyboard_first in [false, true] {
            for (action, key, initial, first, second) in [
                (Action::Up, KeyCode::ArrowUp, 0, 100, 200),
                (Action::Down, KeyCode::ArrowDown, 500, 400, 300),
            ] {
                let mut game = mixed_source_floor();
                game.world.level = 4;
                game.state = spelunky_core::RunState::Transition;
                game.player.money = 10_000;
                let mut ui = crate::donation_ui::TransitionDonation::begin(&game).unwrap();
                ui.amount = initial;
                let mut input = InputState::default();
                let mut pad = Actions::default();
                pad.set(action, true);
                if keyboard_first {
                    input.key(key, true, false);
                } else {
                    input.accept_gamepads(pad, 0);
                }
                ui.tick(&mut game, &input.take_tick());
                assert_eq!(ui.amount, first);
                if keyboard_first {
                    input.accept_gamepads(pad, 0);
                } else {
                    input.key(key, true, false);
                }
                ui.tick(&mut game, &input.take_tick());
                assert_eq!(ui.amount, second, "fresh second-device press was lost");
                ui.tick(&mut game, &input.take_tick());
                assert_eq!(ui.amount, second, "held selection repeated too early");
            }
        }
    }

    #[test]
    fn diagonal_controller_directions_do_not_create_fresh_donation_edges() {
        for (directions, initial, expected) in [
            ([false, true, true, false], 0, 0),
            ([false, true, false, true], 500, 500),
        ] {
            let mut game = mixed_source_floor();
            game.world.level = 4;
            game.state = spelunky_core::RunState::Transition;
            game.player.money = 10_000;
            let mut ui = crate::donation_ui::TransitionDonation::begin(&game).unwrap();
            ui.amount = initial;

            let mut input = InputState::default();
            let (actions, ui_state, edges) =
                input.portable_controller_with_direction_edges(0, directions);
            input.accept_gamepads_with_direction_edges(actions, ui_state, edges);
            let tick = input.take_tick();
            assert!(tick.right);
            assert!(tick.up || tick.down);
            assert!(!tick.up_pressed && !tick.down_pressed);

            ui.tick(&mut game, &tick);
            assert_eq!(ui.amount, expected);
        }
    }

    #[test]
    fn mixed_source_opposing_donation_directions_do_not_invent_a_press_when_priority_changes() {
        let mut game = mixed_source_floor();
        game.world.level = 4;
        game.state = spelunky_core::RunState::Transition;
        game.player.money = 10_000;
        let mut ui = crate::donation_ui::TransitionDonation::begin(&game).unwrap();
        ui.amount = 500;
        let mut input = InputState::default();
        input.key(KeyCode::ArrowUp, true, false);
        ui.tick(&mut game, &input.take_tick());
        assert_eq!(ui.amount, 600);
        let mut pad = Actions::default();
        pad.set(Action::Down, true);
        input.accept_gamepads(pad, 0);
        ui.tick(&mut game, &input.take_tick());
        assert_eq!(ui.amount, 500);
        ui.tick(&mut game, &input.take_tick());
        assert_eq!(ui.amount, 500);
        input.key(KeyCode::ArrowUp, false, false);
        ui.tick(&mut game, &input.take_tick());
        assert_eq!(
            ui.amount, 500,
            "held down became a fake press after up released"
        );
    }

    #[test]
    fn mixed_source_donation_short_up_tap_clamps_before_held_down_repeat_at_either_cap() {
        for (money, remaining) in [(1_000, 100_000), (5_000, 1_000)] {
            let mut game = mixed_source_floor();
            game.world.level = 4;
            game.state = spelunky_core::RunState::Transition;
            game.player.money = money;
            game.data
                .insert("tunnel1_remaining".into(), f64::from(remaining));
            let mut ui = crate::donation_ui::TransitionDonation::begin(&game).unwrap();
            let mut input = InputState::default();
            // Reach the cap through real short keyboard presses, without
            // injecting selection or held-repeat counters mid-sequence.
            for _ in 0..10 {
                input.key(KeyCode::ArrowUp, true, false);
                input.key(KeyCode::ArrowUp, false, false);
                ui.tick(&mut game, &input.take_tick());
            }
            assert_eq!(ui.amount, 1_000);
            let mut pad = Actions::default();
            pad.set(Action::Down, true);
            input.accept_gamepads(pad, 0);
            ui.tick(&mut game, &input.take_tick());
            assert_eq!(ui.amount, 900);
            for held_tick in 2..=21 {
                input.key(KeyCode::ArrowUp, true, false);
                input.key(KeyCode::ArrowUp, false, false);
                let tick = input.take_tick();
                assert!(tick.up_pressed && !tick.up && tick.down);
                ui.tick(&mut game, &tick);
                // Fresh Up caps at1000 before Down starts repeating on21.
                assert_eq!(ui.amount, if held_tick == 21 { 900 } else { 1_000 });
            }
            assert_eq!(game.player.money, money);
            assert_eq!(game.data["tunnel1_remaining"], f64::from(remaining));
        }
    }

    #[test]
    fn mixed_source_single_device_bow_release_boundary_and_empty_ammo_paths_stay_valid() {
        for keyboard in [false, true] {
            for ammo in [0.0, 3.0] {
                let mut game = mixed_source_floor();
                let mut input = InputState::default();
                let id = game.world.spawn("oBow", game.player.pos);
                game.player.held = Some(id);
                game.world.entity_mut(id).unwrap().held = true;
                game.data.insert("arrows".into(), ammo);
                let mut pad = Actions::default();
                pad.set(Action::Attack, true);
                if keyboard {
                    input.key(KeyCode::KeyX, true, false);
                } else {
                    input.accept_gamepads(pad, 0);
                }
                // Original Player Step1505 adds 0.2 only while below 12;
                // the final addition can cross that boundary.
                let mut source_strength = 0.0;
                for _ in 0..65 {
                    if source_strength < 12.0 {
                        source_strength += 0.2;
                    }
                    game.step(&input.take_tick());
                }
                if ammo > 0.0 {
                    assert_eq!(game.player.data["bow_strength"], source_strength);
                }
                if keyboard {
                    input.key(KeyCode::KeyX, false, false);
                } else {
                    input.accept_gamepads(Actions::default(), 0);
                }
                game.step(&input.take_tick());
                let arrows: Vec<_> = game
                    .world
                    .entities
                    .iter()
                    .filter(|e| e.alive && e.object == "oArrow")
                    .collect();
                assert_eq!(arrows.len(), usize::from(ammo > 0.0));
                assert_eq!(
                    game.data["arrows"],
                    if ammo > 0.0 { ammo - 1.0 } else { 0.0 }
                );
                if ammo > 0.0 {
                    assert!((arrows[0].vel.x.abs() - (1.0 + source_strength)).abs() < 1e-10);
                }
            }
        }
    }

    #[test]
    fn mixed_source_short_press_repress_and_all_device_releases_are_tick_consumed_once() {
        let mut input = InputState::default();
        input.key(KeyCode::ArrowLeft, true, false);
        input.take_tick();
        input.key(KeyCode::ArrowLeft, false, false);
        input.key(KeyCode::ArrowLeft, true, false);
        input.key(KeyCode::ArrowDown, true, false);
        input.key(KeyCode::ArrowDown, false, false);
        input.key(KeyCode::KeyX, true, false);
        input.key(KeyCode::KeyX, false, false);
        let tick = input.take_tick();
        assert!(
            tick.left
                && tick.left_released
                && tick.down_pressed
                && !tick.down
                && tick.attack_pressed
                && tick.attack_released
                && !tick.attack
        );
        let next = input.take_tick();
        assert!(next.left);
        assert!(!next.left_released && !next.down_pressed && !next.attack_released);
        input.key(KeyCode::ArrowLeft, false, false);
        assert!(input.take_tick().left_released);
        input.clear_edges();
        assert!(!input.take_tick().left_released);
    }

    #[test]
    fn mixed_source_pay_edge_remains_independent_and_confirmation_pays_once() {
        let mut input = InputState::default();
        let mut pad = Actions::default();
        pad.set(Action::Pay, true);
        input.key(KeyCode::KeyP, true, false);
        assert!(input.take_tick().pay_pressed);
        input.accept_gamepads(pad, 0);
        assert!(input.take_tick().pay_pressed);
        assert!(!input.take_tick().pay_pressed);
        input.key(KeyCode::KeyP, false, false);
        input.key(KeyCode::KeyP, true, false);
        assert!(input.take_tick().pay_pressed);
        let mut game = mixed_source_floor();
        game.world.level = 4;
        game.state = spelunky_core::RunState::Transition;
        game.player.money = 500;
        let mut ui = crate::donation_ui::TransitionDonation::begin(&game).unwrap();
        input.key(KeyCode::ArrowUp, true, false);
        ui.tick(&mut game, &input.take_tick());
        assert_eq!(ui.amount, 100);
        input.key(KeyCode::KeyP, false, false);
        input.key(KeyCode::KeyP, true, false);
        assert_eq!(ui.tick(&mut game, &input.take_tick()), 100);
        assert_eq!(ui.tick(&mut game, &input.take_tick()), 0);
        assert_eq!(game.player.money, 400);
    }

    #[test]
    fn mixed_source_device_change_and_screen_clear_do_not_invent_new_edges() {
        let mut input = InputState::default();
        let mut pad = Actions::default();
        for action in [
            Action::Left,
            Action::Right,
            Action::Up,
            Action::Down,
            Action::Attack,
        ] {
            pad.set(action, true);
        }
        input.accept_gamepads(pad, 0);
        input.take_tick();
        input.clear_edges();
        let tick = input.take_tick();
        assert!(
            !tick.left_released
                && !tick.right_released
                && !tick.up_pressed
                && !tick.down_pressed
                && !tick.attack_released
        );
        input.clear_gameplay();
        input.accept_gamepads(pad, 0);
        assert_eq!(input.take_tick(), InputFrame::default());
        input.accept_gamepads(Actions::default(), 0);
        assert_eq!(input.take_tick(), InputFrame::default());
        input.accept_gamepads(pad, 0);
        let tick = input.take_tick();
        assert!(tick.up_pressed && tick.down_pressed && tick.attack_pressed);
        input.accept_gamepads(Actions::default(), 0);
        let tick = input.take_tick();
        assert!(tick.left_released && tick.right_released && tick.attack_released);
    }

    #[test]
    fn mixed_source_historical_serialized_frames_default_new_edges_to_false() {
        let mut old = serde_json::to_value(InputFrame::default()).unwrap();
        for name in [
            "left_released",
            "right_released",
            "up_pressed",
            "down_pressed",
            "attack_released",
        ] {
            old.as_object_mut().unwrap().remove(name);
        }
        old.as_object_mut()
            .unwrap()
            .insert("exit".into(), serde_json::Value::Bool(true));
        old.as_object_mut()
            .unwrap()
            .insert("exit_pressed".into(), serde_json::Value::Bool(true));
        assert_eq!(
            serde_json::from_value::<InputFrame>(old).unwrap(),
            InputFrame::default()
        );
    }

    #[test]
    fn action_labels_use_validated_primary_bindings_and_show_unbound_actions() {
        let mut input = InputState::default();
        assert_eq!(input.action_label("attack"), "X");
        assert_eq!(input.action_label("pay"), "P");
        input.set_bindings(&BTreeMap::from([
            ("attack".into(), "Invalid, KeyJ, KeyX".into()),
            ("pay".into(), "".into()),
            ("jump".into(), "ShiftRight".into()),
        ]));
        assert_eq!(input.action_label("attack"), "J");
        assert_eq!(input.action_label("pay"), "UNBOUND");
        assert_eq!(input.action_label("jump"), "SHIFT");
        assert_eq!(input.action_label("up"), "UP ARR");
        assert_eq!(input.action_label("missing"), "UNBOUND");
        input.set_bindings(&BTreeMap::from([("attack".into(), "Invalid".into())]));
        assert_eq!(input.action_label("attack"), "X");
    }

    #[test]
    fn single_side_modifier_binding_accepts_both_physical_sides() {
        for (binding, action, side) in [
            ("ShiftLeft", "run", KeyCode::ShiftLeft),
            ("ShiftLeft", "run", KeyCode::ShiftRight),
            ("ShiftRight", "run", KeyCode::ShiftLeft),
            ("ShiftRight", "run", KeyCode::ShiftRight),
            ("ControlLeft", "jump", KeyCode::ControlLeft),
            ("ControlLeft", "jump", KeyCode::ControlRight),
            ("ControlRight", "jump", KeyCode::ControlLeft),
            ("ControlRight", "jump", KeyCode::ControlRight),
            ("AltLeft", "attack", KeyCode::AltLeft),
            ("AltLeft", "attack", KeyCode::AltRight),
            ("AltRight", "attack", KeyCode::AltLeft),
            ("AltRight", "attack", KeyCode::AltRight),
        ] {
            let mut input = InputState::default();
            input.set_bindings(&BTreeMap::from([(action.into(), binding.into())]));
            input.key(side, true, false);
            let frame = input.take_tick();
            let action_pressed = match action {
                "run" => frame.run,
                "jump" => frame.jump_pressed,
                _ => frame.attack_pressed,
            };
            assert!(action_pressed, "{binding} must accept {side:?}");
        }

        let mut defaults = InputState::default();
        defaults.key(KeyCode::ShiftRight, true, false);
        assert!(defaults.take_tick().run);
        assert_eq!(default_bindings()["run"], "ShiftLeft,ShiftRight");
        assert_eq!(
            classic_key_binding_value(KeyCode::ControlLeft),
            "ControlLeft,ControlRight"
        );
        assert_eq!(
            classic_key_binding_value(KeyCode::AltLeft),
            "AltLeft,AltRight"
        );
    }

    #[test]
    fn tutorial_signs_use_active_bindings_and_source_line_breaks() {
        let mut input = InputState::default();
        input.set_bindings(&BTreeMap::from([
            ("jump".into(), "KeyM".into()),
            ("attack".into(), "KeyJ".into()),
            ("cycle".into(), "KeyR".into()),
            ("run".into(), "ShiftRight".into()),
        ]));
        let mut game = spelunky_core::Game::tutorial(42, spelunky_core::RulesPreset::Classic);
        input.apply_tutorial_sign_labels(&mut game);

        fn sign(game: &spelunky_core::Game, index: u32) -> &spelunky_core::Entity {
            game.world
                .entities
                .iter()
                .find(|entity| entity.data.get("tutorial_sign") == Some(&(index as f64)))
                .expect("authored tutorial sign")
        }
        assert_eq!(sign(&game, 1).text["message"], "PRESS M TO JUMP.");
        assert_eq!(sign(&game, 3).text["message"], "PRESS J TO USE YOUR WHIP.");
        assert_eq!(
            sign(&game, 5).text["message"],
            "HOLD UP AND PRESS J TO OPEN CHESTS."
        );
        assert_eq!(
            sign(&game, 9).text["message"],
            "DUCK AND PRESS J TO PICK UP ITEMS."
        );
        assert_eq!(
            sign(&game, 10).text["message"],
            "PRESS J TO THROW OR USE ITEMS."
        );
        assert_eq!(
            sign(&game, 10).text["message2"],
            "HOLD UP TO THROW HIGH AND DOWN TO DROP."
        );
        assert_eq!(
            sign(&game, 11).text["message"],
            "PRESS R TO SELECT YOUR ROPE AND"
        );
        assert_eq!(sign(&game, 11).text["message2"], "J TO USE IT.");
        assert_eq!(sign(&game, 12).text["message"], "CROUCH AND PRESS J");
        assert_eq!(
            sign(&game, 12).text["message2"],
            "TO THROW A ROPE DOWN A LEDGE."
        );
        assert_eq!(
            sign(&game, 13).text["message"],
            "TO RUN, HOLD DOWN J OR SHIFT."
        );
        assert_eq!(
            sign(&game, 15).text["message"],
            "PRESS R TO SELECT BOMBS AND"
        );
        assert_eq!(sign(&game, 15).text["message2"], "PRESS J TO USE IT.");

        let jump_sign = sign(&game, 1).pos;
        game.player.pos = jump_sign;
        game.player.previous_pos = jump_sign;
        game.player.vel = spelunky_core::Vec2::default();
        game.player.state = spelunky_core::PlayerState::Standing;
        game.player.grounded = true;
        game.step(&spelunky_core::InputFrame::default());
        assert!(game.events.iter().any(|event| matches!(
            event,
            spelunky_core::GameEvent::Dialogue(message) if message.first == "PRESS M TO JUMP."
        )));

        input.set_controller_bindings(&crate::controller::default_bindings());
        input.set_controller_enabled(true);
        let mut controller_game =
            spelunky_core::Game::tutorial(42, spelunky_core::RulesPreset::Classic);
        input.apply_tutorial_sign_labels(&mut controller_game);
        let controller_sign = |index: u32| {
            controller_game
                .world
                .entities
                .iter()
                .find(|entity| entity.data.get("tutorial_sign") == Some(&(index as f64)))
                .expect("authored tutorial sign")
        };
        assert_eq!(controller_sign(1).text["message"], "PRESS B2 TO JUMP.");
        assert_eq!(
            controller_sign(3).text["message"],
            "PRESS B1 TO USE YOUR WHIP."
        );
        assert_eq!(
            controller_sign(11).text["message"],
            "PRESS B3 TO SELECT YOUR ROPE AND"
        );
        assert_eq!(
            controller_sign(13).text["message"],
            "TO RUN, HOLD DOWN B1 OR B5."
        );
    }

    #[test]
    fn native_signed_z_capture_keeps_axis_labels_through_tutorial_and_save_reload() {
        let left_axis = classic_trigger_axis_values(true, false, Some(0.6), None);
        let right_axis = classic_trigger_axis_values(true, false, Some(-0.7), None);
        let mut input = InputState::default();
        input.accept_controller_capture_with_trigger_axes(
            0,
            [left_axis[0] > 0.1, left_axis[1] > 0.1],
        );
        let left_capture = input.source_controller_capture_step(true).unwrap();
        assert_eq!(
            left_capture,
            controller::Binding::TriggerAxis(controller::TriggerAxis::Left)
        );
        input.accept_controller_capture_with_trigger_axes(0, [false; 2]);
        assert_eq!(input.source_controller_capture_step(true), None);
        input.accept_controller_capture_with_trigger_axes(
            0,
            [right_axis[0] > 0.1, right_axis[1] > 0.1],
        );
        assert_eq!(
            input.source_controller_capture_step(true),
            Some(controller::Binding::TriggerAxis(
                controller::TriggerAxis::Right
            ))
        );

        let mut settings = crate::storage::Settings::default();
        settings.controller_enabled = true;
        settings
            .controller_bindings
            .insert("jump".into(), left_capture.name().into());
        let mut save = crate::storage::SaveData::default();
        save.settings = settings;
        let reopened = crate::storage::SaveData::from_json(&save.to_json().unwrap()).unwrap();
        assert_eq!(
            reopened.settings.controller_bindings["jump"],
            "LeftTriggerAxis"
        );

        let mut restored = InputState::default();
        restored.set_controller_bindings(&reopened.settings.controller_bindings);
        restored.initialize_controller_enabled(true);
        assert_eq!(restored.source_action_label("jump"), "B-1");
        let button_only = restored
            .portable_controller_with_triggers(
                ControllerButton::LeftTrigger.mask(),
                [false; 4],
                [false; 2],
            )
            .0;
        assert!(!button_only.has(Action::Jump));
        let axis_only = restored
            .portable_controller_with_triggers(0, [false; 4], [true, false])
            .0;
        assert!(axis_only.has(Action::Jump));
        let mut game = spelunky_core::Game::tutorial(42, spelunky_core::RulesPreset::Classic);
        restored.apply_tutorial_sign_labels(&mut game);
        let jump_sign = game
            .world
            .entities
            .iter()
            .find(|entity| entity.data.get("tutorial_sign") == Some(&1.0))
            .expect("authored tutorial jump sign");
        assert_eq!(jump_sign.text["message"], "PRESS B-1 TO JUMP.");

        let button = controller::Binding::Button(ControllerButton::LeftTrigger);
        assert_eq!(button.name(), "LeftTriggerButton");
        assert_eq!(button.source_label(), "B7");
        assert_eq!(
            controller::Binding::TriggerAxis(controller::TriggerAxis::Right).source_label(),
            "B-2"
        );
    }

    #[test]
    fn legacy_independent_exit_binding_is_ignored_by_gameplay_input() {
        let mut input = InputState::default();
        input.set_bindings(&BTreeMap::from([
            ("up".into(), "KeyI".into()),
            ("exit".into(), "Enter".into()),
        ]));
        input.key(KeyCode::Enter, true, false);

        let legacy_exit_key = input.take_tick();
        assert!(!legacy_exit_key.up);
        assert!(!input.action_key("exit", KeyCode::Enter));

        input.key(KeyCode::Enter, false, false);
        input.key(KeyCode::KeyI, true, false);
        let configured_up = input.take_tick();
        assert!(configured_up.up && configured_up.up_pressed);
    }

    #[test]
    fn enabled_controller_selects_prompts_without_a_button_or_last_device_rule() {
        let mut input = InputState::default();
        input.set_bindings(&BTreeMap::from([
            ("attack".into(), "KeyJ".into()),
            ("pay".into(), "".into()),
        ]));
        input.set_controller_enabled(true);
        assert_eq!(input.take_tick(), InputFrame::default());
        assert_eq!(input.action_label("attack"), "SOUTH BUTTON");
        assert_eq!(input.action_label("pay"), "RIGHT SHOULDER");
        input.key(KeyCode::KeyJ, true, false);
        assert_eq!(input.action_label("attack"), "SOUTH BUTTON");
        input.clear_gameplay();
        assert_eq!(input.action_label("attack"), "SOUTH BUTTON");
        input.set_controller_enabled(false);
        assert_eq!(input.action_label("attack"), "J");
        assert_eq!(input.action_label("pay"), "UNBOUND");
    }

    #[test]
    fn source_keyboard_prompt_labels_match_classics_key_codes() {
        let mut input = InputState::default();
        input.set_bindings(&BTreeMap::from([
            ("jump".into(), "Digit1".into()),
            ("attack".into(), "F1".into()),
            ("cycle".into(), "KeyR".into()),
        ]));

        assert_eq!(input.source_action_label("jump"), "KEY 49");
        assert_eq!(input.source_action_label("attack"), "KEY 112");
        assert_eq!(input.source_action_label("cycle"), "R");
        assert_eq!(source_keyboard_key_label(KeyCode::F24), "KEY 135");
        assert_eq!(source_keyboard_key_label(KeyCode::F25), "F25");
        // Port UI labels can remain concise; only source-authored prompts use
        // scrGetKey's numeric fallback.
        assert_eq!(input.action_label("jump"), "1");

        let mut game = spelunky_core::Game::tutorial(42, spelunky_core::RulesPreset::Classic);
        input.apply_tutorial_sign_labels(&mut game);
        let jump_sign = game
            .world
            .entities
            .iter()
            .find(|entity| entity.data.get("tutorial_sign") == Some(&1.0))
            .expect("authored tutorial jump sign");
        assert_eq!(jump_sign.text["message"], "PRESS KEY 49 TO JUMP.");
    }

    #[test]
    fn classic_letter_bindings_follow_keyboard_layout_characters() {
        // Winit reports physical positions through KeyCode: on AZERTY, the
        // physical KeyW position produces Z; on QWERTZ, KeyZ produces Y.
        let azerty_z = classic_keyboard_key(&Key::Character("z".into()), KeyCode::KeyW);
        let qwertz_y = classic_keyboard_key(&Key::Character("y".into()), KeyCode::KeyZ);
        assert_eq!(azerty_z, KeyCode::KeyZ);
        assert_eq!(qwertz_y, KeyCode::KeyY);
        assert_eq!(
            classic_keyboard_key(&Key::Character("Z".into()), KeyCode::KeyW),
            KeyCode::KeyZ,
            "shift and caps state must not change the binding identity"
        );

        let mut input = InputState::default();
        input.key(azerty_z, true, false);
        assert!(input.take_tick().jump);
        input.key(azerty_z, false, false);
        assert!(!input.take_tick().jump);

        // Digits and symbols use their Classic physical/VK identity instead
        // of being reinterpreted from the character produced by a layout.
        assert_eq!(
            classic_keyboard_key(&Key::Character("&".into()), KeyCode::Digit1),
            KeyCode::Digit1
        );
    }

    #[test]
    fn controller_enable_gates_gameplay_but_keeps_settings_capture_available() {
        let mut input = InputState::default();
        let south = ControllerButton::South.mask();
        let (actions, ui) = input.portable_controller(south, [false; 4]);
        input.accept_controller_capture(south);
        input.accept_controller_sample(actions, ui);
        let frame = input.take_tick();
        assert!(!frame.attack && !frame.attack_pressed);
        assert!(input.ui_pressed().is_empty());
        assert!(input.take_controller_activity());
        assert_eq!(
            input.source_controller_capture_step(true),
            Some(controller::Binding::Button(ControllerButton::South))
        );

        // A control held when the setting is enabled is applied on the next
        // sample, as it is on Classic's first enabled gamepad step.
        input.accept_controller_capture(0);
        assert_eq!(input.source_controller_capture_step(true), None);
        input.set_controller_enabled(true);
        let (actions, ui) = input.portable_controller(south, [false; 4]);
        input.accept_controller_capture(south);
        input.accept_controller_sample(actions, ui);
        let frame = input.take_tick();
        assert!(frame.attack && frame.attack_pressed);
        assert_eq!(input.ui_pressed(), vec![UiButton::Confirm]);
        assert_eq!(
            input.source_controller_capture_step(true),
            Some(controller::Binding::Button(ControllerButton::South))
        );

        input.set_controller_enabled(false);
        let frame = input.take_tick();
        assert!(!frame.attack && frame.attack_released);
        assert!(input.ui_pressed().is_empty());

        let (actions, ui) = input.portable_controller(south, [false; 4]);
        input.accept_controller_sample(actions, ui);
        assert!(!input.take_tick().attack);
    }

    #[test]
    fn enabling_controller_input_applies_a_button_already_held() {
        let mut input = InputState::default();
        let mut held = Actions::default();
        held.set(Action::Jump, true);

        // While disabled, the physical controller is still sampled, but its
        // gameplay action is gated. Enabling mirrors Classic's next-step poll.
        input.accept_controller_sample(held, 0);
        assert!(!input.take_tick().jump);
        input.set_controller_enabled(true);
        input.accept_controller_sample(held, 0);

        let frame = input.take_tick();
        assert!(frame.jump);
        assert!(frame.jump_pressed);
    }

    #[test]
    fn capped_browser_keeps_controller_taps_sampled_on_skipped_raf_callbacks() {
        let mut input = InputState::default();
        let mut cadence = crate::timing::PresentationCadence::default();
        assert!(cadence.ready(0., Some(30)));
        for callback in 1..=8 {
            let mut actions = Actions::default();
            actions.set(Action::Jump, callback == 1);
            // The real web host samples controllers on both skipped RAFs and
            // rendered updates; these are browser-standard decoded snapshots.
            input.accept_gamepads(actions, if callback == 1 { 1 << 4 } else { 0 });
            if cadence.ready(f64::from(callback) / 240., Some(30)) {
                assert_eq!(callback, 8);
                let tick = input.take_tick();
                assert!(tick.jump_pressed && tick.jump_released && !tick.jump);
                assert_eq!(input.ui_pressed(), vec![UiButton::Confirm]);
                assert_eq!(input.take_tick(), InputFrame::default());
                assert!(input.ui_pressed().is_empty());
            }
        }
    }

    #[test]
    fn repeat_does_not_repeat_edges_and_clear_releases_all_input() {
        let mut input = InputState::default();
        input.key(KeyCode::KeyZ, true, false);
        assert!(input.take_tick().jump_pressed);
        input.key(KeyCode::KeyZ, true, true);
        let tick = input.take_tick();
        assert!(tick.jump && !tick.jump_pressed);
        input.clear();
        assert_eq!(input.take_tick(), InputFrame::default());
    }

    #[test]
    fn rebinding_changes_physical_keys_and_ignores_invalid_values() {
        let mut input = InputState::default();
        input.set_bindings(&BTreeMap::from([
            ("jump".into(), "Space".into()),
            ("attack".into(), "Invalid".into()),
        ]));
        input.key(KeyCode::KeyZ, true, false);
        assert!(!input.take_tick().jump);
        input.key(KeyCode::Space, true, false);
        assert!(input.take_tick().jump_pressed);
        input.key(KeyCode::KeyX, true, false);
        assert!(input.take_tick().attack_pressed);
    }

    #[test]
    fn extended_physical_keys_round_trip_through_settings_bindings() {
        for key in [
            KeyCode::F13,
            KeyCode::F35,
            KeyCode::IntlYen,
            KeyCode::NumpadHash,
        ] {
            assert!(supported_key(key), "{key:?}");
            let value = format!("{key:?}");
            let mut input = InputState::default();
            input.set_bindings(&BTreeMap::from([("jump".into(), value)]));
            input.key(key, true, false);
            assert!(input.take_tick().jump_pressed, "{key:?}");
        }
    }

    #[test]
    fn storage_default_bindings_generate_movement_and_jump() {
        let mut input = InputState::default();
        input.set_bindings(&crate::storage::Settings::default().bindings);
        for (key, direction) in [
            (KeyCode::ArrowLeft, Action::Left),
            (KeyCode::ArrowRight, Action::Right),
            (KeyCode::ArrowUp, Action::Up),
            (KeyCode::ArrowDown, Action::Down),
        ] {
            input.key(key, true, false);
            let tick = input.take_tick();
            assert!(
                match direction {
                    Action::Left => tick.left,
                    Action::Right => tick.right,
                    Action::Up => tick.up,
                    Action::Down => tick.down,
                    _ => unreachable!(),
                },
                "default key {key:?}"
            );
            input.key(key, false, false);
            input.take_tick();
        }
        for key in [KeyCode::KeyZ] {
            input.key(key, true, false);
            assert!(input.take_tick().jump_pressed, "default key {key:?}");
            input.key(key, false, false);
            input.take_tick();
        }
        for key in [KeyCode::KeyD, KeyCode::KeyW, KeyCode::Space] {
            input.key(key, true, false);
            let tick = input.take_tick();
            assert!(
                !tick.left && !tick.right && !tick.up && !tick.down && !tick.jump_pressed,
                "non-Classic key {key:?} is unbound by default"
            );
            input.key(key, false, false);
            input.take_tick();
        }
    }

    #[test]
    fn classic_keyboard_bomb_and_rope_defaults_do_not_move_the_player() {
        let mut input = InputState::default();
        input.set_bindings(&crate::storage::Settings::default().bindings);

        input.key(KeyCode::KeyA, true, false);
        let bomb = input.take_tick();
        assert!(bomb.bomb_pressed);
        assert!(!bomb.left && !bomb.right && !bomb.up && !bomb.down);
        input.key(KeyCode::KeyA, false, false);
        input.take_tick();

        input.key(KeyCode::KeyS, true, false);
        let rope = input.take_tick();
        assert!(rope.rope_pressed);
        assert!(!rope.left && !rope.right && !rope.up && !rope.down);
    }

    #[test]
    fn alternate_binding_release_does_not_release_held_action() {
        let mut input = InputState::default();
        input.set_bindings(&BTreeMap::from([("jump".into(), "KeyZ, Space".into())]));
        input.key(KeyCode::KeyZ, true, false);
        assert!(input.take_tick().jump_pressed);
        input.key(KeyCode::Space, true, false);
        assert!(!input.take_tick().jump_pressed);
        input.key(KeyCode::KeyZ, false, false);
        let tick = input.take_tick();
        assert!(tick.jump && !tick.jump_released);
        input.key(KeyCode::Space, false, false);
        let tick = input.take_tick();
        assert!(!tick.jump && tick.jump_released);
    }

    #[test]
    fn empty_binding_unbinds_and_partial_invalid_list_keeps_valid_keys() {
        let mut input = InputState::default();
        input.set_bindings(&BTreeMap::from([
            ("jump".into(), "  ".into()),
            ("attack".into(), "Invalid, KeyJ, KeyJ".into()),
        ]));
        input.key(KeyCode::KeyZ, true, false);
        input.key(KeyCode::KeyX, true, false);
        let tick = input.take_tick();
        assert!(!tick.jump && !tick.attack);
        input.key(KeyCode::KeyJ, true, false);
        assert!(input.take_tick().attack_pressed);
    }

    #[test]
    fn pause_controller_ui_edges_do_not_become_rebound_keyboard_bomb_or_rope() {
        for (action, key) in [("bomb", "ArrowDown"), ("rope", "Enter")] {
            let mut input = InputState::default();
            input.set_bindings(&BTreeMap::from([(action.into(), key.into())]));
            // set_bindings requires a neutral controller sample before new edges.
            input.accept_gamepads(Actions::default(), 0);
            let mut down = Actions::default();
            down.set(Action::Down, true);
            input.accept_gamepads(down, 1 << 1);
            assert_eq!(input.ui_pressed(), [UiButton::Down]);
            let frame = input.take_tick();
            assert!(frame.down_pressed);
            assert!(!frame.bomb_pressed && !frame.rope_pressed);
            input.accept_gamepads(Actions::default(), 0);
            input.take_tick();
            let mut confirm = Actions::default();
            confirm.set(Action::Jump, true);
            input.accept_gamepads(confirm, 1 << 4);
            assert_eq!(input.ui_pressed(), [UiButton::Confirm]);
            let frame = input.take_tick();
            assert!(frame.jump_pressed);
            assert!(!frame.bomb_pressed && !frame.rope_pressed);
            // A genuine rebound physical keyboard press still produces the action.
            input.key(parse_key(key).unwrap(), true, false);
            let frame = input.take_tick();
            assert_eq!(frame.bomb_pressed, action == "bomb");
            assert_eq!(frame.rope_pressed, action == "rope");
        }
    }
    #[test]
    fn controller_disconnect_preserves_keyboard_and_releases_controller() {
        let mut input = InputState::default();
        input.key(KeyCode::ArrowLeft, true, false);
        let mut actions = Actions::default();
        actions.set(Action::Jump, true);
        input.accept_gamepads(actions, 1 << 4);
        assert_eq!(input.ui_pressed(), vec![UiButton::Confirm]);
        assert!(input.take_tick().jump);
        input.accept_gamepads(Actions::default(), 0);
        let tick = input.take_tick();
        assert!(tick.left && tick.jump_released && !tick.jump);
        assert!(input.ui_pressed().is_empty());
    }

    #[test]
    fn screen_transition_keeps_controller_ui_buttons_latched_until_release() {
        let mut input = InputState::default();
        for (mask, button) in [(1 << 6, UiButton::Pause), (1 << 4, UiButton::Confirm)] {
            input.accept_gamepads(Actions::default(), mask);
            assert_eq!(input.ui_pressed(), vec![button]);
            input.clear_gameplay();
            input.accept_gamepads(Actions::default(), mask);
            assert!(input.ui_pressed().is_empty());
            input.accept_gamepads(Actions::default(), 0);
            input.accept_gamepads(Actions::default(), mask);
            assert_eq!(input.ui_pressed(), vec![button]);
            input.accept_gamepads(Actions::default(), 0);
        }
    }

    #[test]
    fn pause_deactivation_preserves_held_keyboard_levels_without_replaying_edges() {
        let mut input = InputState::default();
        input.key(KeyCode::ArrowRight, true, false);
        input.key(KeyCode::KeyZ, true, false);
        let entering_pause = input.take_tick();
        assert!(entering_pause.right && entering_pause.jump);
        assert!(entering_pause.jump_pressed);

        // Classic reactivates the same instances, so the next active Step sees
        // the same physical keyboard and controller levels.
        input.clear_gameplay_preserving_levels();

        let resumed = input.take_tick();
        assert!(resumed.right, "held ArrowRight should survive pause");
        assert!(resumed.jump, "held Z should survive pause");
        assert!(!resumed.jump_pressed, "resume must not synthesize a press");

        input.key(KeyCode::ArrowRight, false, false);
        let released = input.take_tick();
        assert!(!released.right && released.right_released);
    }

    #[test]
    fn pause_deactivation_preserves_gameplay_levels_and_clears_start_edges() {
        let mut input = InputState::default();
        let mut actions = Actions::default();
        actions.set(Action::Jump, true);
        input.accept_gamepads(actions, 1 << 6);
        input.key(KeyCode::ArrowRight, true, false);
        let before_pause = input.take_tick();
        assert!(before_pause.right && before_pause.jump);
        assert!(before_pause.jump_pressed);
        assert_eq!(input.ui_pressed(), [UiButton::Pause]);

        input.clear_gameplay_preserving_levels();
        let resumed = input.take_tick();
        assert!(resumed.right && resumed.jump);
        assert!(!resumed.jump_pressed, "resume must not replay a jump edge");
        assert!(
            input.ui_pressed().is_empty(),
            "resume must clear Start edges"
        );

        input.accept_gamepads(actions, 1 << 6);
        let still_held = input.take_tick();
        assert!(still_held.right && still_held.jump);
        assert!(!still_held.jump_pressed);
        assert!(
            input.ui_pressed().is_empty(),
            "held Start must stay latched"
        );

        input.accept_gamepads(Actions::default(), 0);
        assert!(input.take_tick().jump_released);
        input.accept_gamepads(actions, 1 << 6);
        assert!(input.take_tick().jump_pressed);
        assert_eq!(input.ui_pressed(), [UiButton::Pause]);
    }

    #[test]
    fn source_bomb_and_rope_edges_remain_split_by_input_device() {
        let mut input = InputState::default();
        let mut actions = Actions::default();
        actions.set(Action::Bomb, true);
        input.accept_gamepads(actions, 0);

        let (frame, keyboard, controller) = input.take_source_tick_phased();
        assert!(!frame.bomb_pressed);
        assert_eq!(keyboard, SourceScreenActionEdges::default());
        assert_eq!(
            controller,
            SourceScreenActionEdges {
                bomb_pressed: true,
                rope_pressed: false,
                start_pressed: false,
            }
        );

        input.key(KeyCode::KeyA, true, false);
        input.key(KeyCode::KeyA, false, false);
        assert!(input.pending_keyboard_source_edges().bomb_pressed);
        let (frame, keyboard, controller) = input.take_source_tick_phased();
        assert!(frame.bomb_pressed);
        assert_eq!(
            keyboard,
            SourceScreenActionEdges {
                bomb_pressed: true,
                rope_pressed: false,
                start_pressed: false,
            }
        );
        assert_eq!(controller, SourceScreenActionEdges::default());
        assert_eq!(
            input.pending_keyboard_source_edges(),
            SourceScreenActionEdges::default()
        );
    }

    #[test]
    fn controller_confirmation_cannot_jump_in_the_started_or_resumed_game() {
        use spelunky_core::{Area, Game, PlayerState, RulesPreset, Vec2, World};
        for rate in [60, 120, 144, 240] {
            let mut input = InputState::default();
            let mut actions = Actions::default();
            actions.set(Action::Jump, true);
            input.accept_gamepads(actions, 1 << 4);
            assert_eq!(input.ui_pressed(), [UiButton::Confirm]);
            // App::screen resets gameplay when Confirm starts or resumes play.
            input.clear_gameplay();
            let mut game = Game::shell(1, RulesPreset::Classic);
            game.world = World::new(20, 20, Area::Mines, 1);
            for x in 0..20 {
                game.world.set_tile(x, 10, "oBlock");
            }
            game.player.pos = Vec2::new(88., 152.);
            game.player.previous_pos = game.player.pos;
            game.player.state = PlayerState::Standing;
            game.player.grounded = true;
            let mut clock = crate::timing::FixedClock::new();
            for _ in 0..rate {
                input.accept_gamepads(actions, 1 << 4);
                assert!(input.ui_pressed().is_empty());
                for _ in 0..clock.advance(1. / f64::from(rate)).ticks {
                    game.step(&input.take_tick());
                    assert!(game.player.grounded, "held Confirm jumped at {rate} Hz");
                }
            }
            input.accept_gamepads(Actions::default(), 0);
            input.take_tick();
            input.accept_gamepads(actions, 1 << 4);
            game.step(&input.take_tick());
            assert!(
                game.player.vel.y < 0.,
                "a fresh press must jump at {rate} Hz"
            );
        }
    }

    #[test]
    fn paused_controller_actions_need_release_but_new_keyboard_input_remains_available() {
        let mut input = InputState::default();
        let actions = Actions(u16::MAX);
        input.accept_gamepads(actions, 0);
        input.take_tick();
        input.clear_gameplay();
        for _ in 0..10 {
            input.accept_gamepads(actions, 0);
            assert_eq!(input.take_tick(), InputFrame::default());
        }
        input.key(KeyCode::KeyZ, true, false);
        assert!(input.take_tick().jump_pressed);
        input.accept_gamepads(Actions::default(), 0);
        input.take_tick();
        input.accept_gamepads(actions, 0);
        let fresh = input.take_tick();
        assert!(fresh.jump_pressed && fresh.attack_pressed && fresh.bomb_pressed);
        assert!(fresh.rope_pressed && fresh.cycle_pressed && fresh.pay_pressed);
    }

    #[test]
    fn full_input_clear_blocks_unobserved_controller_holds_until_release() {
        let mut input = InputState::default();
        input.clear(); // Explicit full reset; no controller state is retained.
        let mut actions = Actions::default();
        actions.set(Action::Jump, true);
        actions.set(Action::Attack, true);
        for _ in 0..5 {
            input.accept_gamepads(actions, (1 << 4) | (1 << 6));
            assert!(input.ui_pressed().is_empty());
            assert_eq!(input.take_tick(), InputFrame::default());
        }
        input.accept_gamepads(Actions::default(), 0);
        input.accept_gamepads(actions, (1 << 4) | (1 << 6));
        assert_eq!(input.ui_pressed(), [UiButton::Confirm, UiButton::Pause]);
        let tick = input.take_tick();
        assert!(tick.jump_pressed && tick.attack_pressed);
    }

    #[test]
    fn suspension_preserves_preexisting_controller_holds_without_replaying_press_edges() {
        let mut input = InputState::default();
        let mut actions = Actions::default();
        actions.set(Action::Jump, true);
        actions.set(Action::Attack, true);
        let menu = (1 << 4) | (1 << 6);

        input.accept_gamepads(actions, menu);
        let before = input.take_tick();
        assert!(before.jump_pressed && before.attack_pressed);
        assert_eq!(input.ui_pressed(), [UiButton::Confirm, UiButton::Pause]);

        // Focus loss and return both clear keyboard/queued input, but neither
        // samples the controller while the source game is frozen.
        input.clear_for_suspension();
        input.clear_for_suspension();
        let stale = input.take_tick();
        assert_eq!(stale, InputFrame::default());

        // The first resumed poll sees the same levels as the final active poll.
        input.accept_gamepads(actions, menu);
        let still_held = input.take_tick();
        assert!(still_held.jump && still_held.attack);
        assert!(!still_held.jump_pressed && !still_held.attack_pressed);
        assert!(input.ui_pressed().is_empty());

        input.accept_gamepads(Actions::default(), 0);
        assert!(input.take_tick().jump_released);
        input.accept_gamepads(actions, menu);
        let fresh = input.take_tick();
        assert!(fresh.jump_pressed && fresh.attack_pressed);
        assert_eq!(input.ui_pressed(), [UiButton::Confirm, UiButton::Pause]);
    }

    #[test]
    fn first_controller_press_during_suspension_is_seen_on_the_resume_poll() {
        let mut input = InputState::default();
        input.accept_gamepads(Actions::default(), 0);
        input.take_tick();

        input.clear_for_suspension();
        input.clear_for_suspension();

        let mut actions = Actions::default();
        actions.set(Action::Jump, true);
        actions.set(Action::Attack, true);
        input.accept_gamepads(actions, (1 << 4) | (1 << 6));
        let resumed = input.take_tick();
        assert!(resumed.jump_pressed && resumed.attack_pressed);
        assert_eq!(input.ui_pressed(), [UiButton::Confirm, UiButton::Pause]);

        // Browser audio activity follows the same last-sample rule.
        input.accept_controller_capture(0);
        input.take_controller_activity();
        input.clear_for_suspension();
        input.clear_for_suspension();
        input.accept_controller_capture(ControllerButton::South.mask());
        assert!(input.take_controller_activity());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn native_gamepad_backlog_is_discarded_after_suspension() {
        let mut input = InputState::default();
        input.set_controller_enabled(true);
        let neutral = Some(ControllerSample::default());
        let start_pressed = Some(ControllerSample {
            buttons: ControllerButtons {
                physical: ControllerButton::Start.mask(),
                ..ControllerButtons::default()
            },
            ..ControllerSample::default()
        });
        input.accept_native_gamepad_samples([], neutral);
        input.take_tick();
        input.ui_pressed();

        input.clear_for_suspension();
        // Gilrs can report both transitions that happened while the game was
        // frozen. Only the final neutral state should be observed on resume.
        input.accept_native_gamepad_samples([start_pressed, neutral], neutral);
        assert!(input.ui_pressed().is_empty());
        assert!(!input.take_controller_activity());

        // A new press after the resume sample remains a normal fresh edge.
        input.accept_native_gamepad_samples([start_pressed], start_pressed);
        assert_eq!(input.ui_pressed(), [UiButton::Pause]);
    }

    #[test]
    fn suspension_drops_keyboard_edges_but_allows_a_fresh_key_press_after_return() {
        let mut input = InputState::default();
        input.key(KeyCode::KeyZ, true, false);
        assert!(input.take_tick().jump_pressed);

        input.clear_for_suspension();
        input.clear_for_suspension();
        assert_eq!(input.take_tick(), InputFrame::default());

        input.key(KeyCode::KeyZ, true, false);
        let fresh = input.take_tick();
        assert!(fresh.jump && fresh.jump_pressed);
    }

    #[test]
    fn mixed_devices_preserve_independent_edges_and_combined_held_state() {
        let mut input = InputState::default();
        let mut actions = Actions::default();
        actions.set(Action::Jump, true);
        input.accept_gamepads(actions, 0);
        input.take_tick();
        input.key(KeyCode::KeyZ, true, false);
        let tick = input.take_tick();
        assert!(tick.jump && tick.jump_pressed && !tick.jump_released);
        input.accept_gamepads(Actions::default(), 0);
        let tick = input.take_tick();
        assert!(tick.jump && !tick.jump_pressed && tick.jump_released);
        input.key(KeyCode::KeyZ, false, false);
        let tick = input.take_tick();
        assert!(!tick.jump && tick.jump_released);
    }

    #[test]
    fn catch_up_ticks_consume_a_jump_edge_once_and_keep_held_jump() {
        let mut input = InputState::default();
        let mut clock = crate::timing::FixedClock::new();
        input.key(KeyCode::KeyZ, true, false);
        let frame = clock.advance(0.1);
        assert_eq!(frame.ticks, 3);
        for tick_index in 0..frame.ticks {
            let tick = input.take_tick();
            assert!(tick.jump);
            assert_eq!(tick.jump_pressed, tick_index == 0);
        }
    }

    #[test]
    fn room_transition_clears_edges_but_preserves_held_controls() {
        let mut input = InputState::default();
        input.key(KeyCode::ArrowRight, true, false);
        input.key(KeyCode::KeyZ, true, false);
        let mut actions = Actions::default();
        actions.set(Action::Attack, true);
        input.accept_gamepads(actions, 1 << 6);
        input.clear_edges();
        let tick = input.take_tick();
        assert!(tick.right && tick.jump && tick.attack);
        assert!(!tick.jump_pressed && !tick.attack_pressed);
        assert!(input.ui_pressed().is_empty());
        input.accept_gamepads(actions, 1 << 6);
        let tick = input.take_tick();
        assert!(tick.right && tick.jump && tick.attack);
        assert!(!tick.jump_pressed && !tick.attack_pressed);
        assert!(input.ui_pressed().is_empty());
        input.key(KeyCode::KeyZ, false, false);
        assert!(input.take_tick().jump_released);
    }

    #[test]
    fn host_fed_fast_repress_jumps_from_hanging_at_every_presentation_rate() {
        use spelunky_core::{Area, Game, PlayerState, RulesPreset, Vec2, World};
        let mut results = Vec::new();
        for rate in [60, 120, 144, 240] {
            let mut input = InputState::default();
            let mut clock = crate::timing::FixedClock::new();
            let mut game = Game::shell(1, RulesPreset::Classic);
            game.world = World::new(20, 20, Area::Mines, 1);
            game.world.set_tile(6, 5, "oBlock");
            game.player.pos = Vec2::new(92.0, 88.0);
            game.player.previous_pos = game.player.pos;
            game.player.state = PlayerState::Hanging;
            input.key(KeyCode::KeyZ, true, false);
            input.take_tick(); // The preceding jump press has already been used.
            input.key(KeyCode::KeyZ, false, false);
            input.key(KeyCode::KeyZ, true, false);
            loop {
                let frame = clock.advance(1.0 / f64::from(rate));
                if frame.ticks == 0 {
                    continue;
                }
                game.step(&input.take_tick());
                break;
            }
            assert_eq!(game.player.state, PlayerState::Jumping, "{rate} Hz");
            assert!(game.player.vel.y < 0.0, "{rate} Hz");
            results.push((game.player.pos, game.player.vel));
        }
        assert!(results.windows(2).all(|pair| pair[0] == pair[1]));
    }

    #[test]
    fn fresh_keyboard_jump_exits_climb_while_controller_jump_is_held() {
        use spelunky_core::{Area, Game, PlayerState, RulesPreset, Vec2, World};
        let mut input = InputState::default();
        let mut game = Game::shell(1, RulesPreset::Classic);
        game.world = World::new(20, 20, Area::Mines, 1);
        for y in 4..=6 {
            game.world.set_tile(5, y, "oLadder");
        }
        game.player.pos = Vec2::new(88.0, 88.0);
        game.player.state = PlayerState::Climbing;
        let mut actions = Actions::default();
        actions.set(Action::Jump, true);
        input.accept_gamepads(actions, 0);
        input.take_tick();
        input.key(KeyCode::ArrowRight, true, false);
        input.key(KeyCode::KeyZ, true, false);
        game.step(&input.take_tick());
        assert_ne!(game.player.state, PlayerState::Climbing);
        assert!(game.player.vel.x > 0.0 && game.player.vel.y < 0.0);
    }
}

pub(crate) fn startup_controller_enabled(saved_setting: bool, gamepad_available: bool) -> bool {
    saved_setting && gamepad_available
}
