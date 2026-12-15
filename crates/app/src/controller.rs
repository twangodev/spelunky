//! Portable controller buttons and the Classic control-wizard defaults.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

// Order fixes browser indices, Classic button numbers, masks and capture priority.
macro_rules! buttons {
    ($($name:ident => ($label:literal, $native:expr),)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        #[repr(u8)]
        pub enum Button {
            $($name,)+
        }

        pub const ALL: [Button; 20] = [$(Button::$name,)+];

        impl Button {
            pub fn name(self) -> &'static str {
                match self { $(Self::$name => stringify!($name),)+ }
            }

            pub fn label(self) -> &'static str {
                match self { $(Self::$name => $label,)+ }
            }

            #[cfg(not(target_arch = "wasm32"))]
            pub fn native(self) -> Option<gilrs::Button> {
                match self { $(Self::$name => $native,)+ }
            }
        }
    };
}

buttons! {
    South => ("SOUTH BUTTON", Some(gilrs::Button::South)),
    East => ("EAST BUTTON", Some(gilrs::Button::East)),
    West => ("WEST BUTTON", Some(gilrs::Button::West)),
    North => ("NORTH BUTTON", Some(gilrs::Button::North)),
    LeftShoulder => ("LEFT SHOULDER", Some(gilrs::Button::LeftTrigger)),
    RightShoulder => ("RIGHT SHOULDER", Some(gilrs::Button::RightTrigger)),
    LeftTrigger => ("LEFT TRIGGER", Some(gilrs::Button::LeftTrigger2)),
    RightTrigger => ("RIGHT TRIGGER", Some(gilrs::Button::RightTrigger2)),
    Select => ("SELECT", Some(gilrs::Button::Select)),
    Start => ("START", Some(gilrs::Button::Start)),
    LeftStick => ("LEFT STICK", Some(gilrs::Button::LeftThumb)),
    RightStick => ("RIGHT STICK", Some(gilrs::Button::RightThumb)),
    DPadUp => ("D-PAD UP", Some(gilrs::Button::DPadUp)),
    DPadDown => ("D-PAD DOWN", Some(gilrs::Button::DPadDown)),
    DPadLeft => ("D-PAD LEFT", Some(gilrs::Button::DPadLeft)),
    DPadRight => ("D-PAD RIGHT", Some(gilrs::Button::DPadRight)),
    Mode => ("MODE", Some(gilrs::Button::Mode)),
    Extra1 => ("EXTRA BUTTON 1", None),
    Extra2 => ("EXTRA BUTTON 2", None),
    Extra3 => ("EXTRA BUTTON 3", None),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerAxis {
    Left,
    Right,
}

impl TriggerAxis {
    fn button(self) -> Button {
        match self {
            Self::Left => Button::LeftTrigger,
            Self::Right => Button::RightTrigger,
        }
    }
}

/// A saved action input. The legacy trigger names remain accepted as a
/// combined button/axis binding so existing Rust saves retain their behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Binding {
    Unbound,
    Button(Button),
    TriggerAxis(TriggerAxis),
    LegacyTrigger(TriggerAxis),
}

impl From<Button> for Binding {
    fn from(button: Button) -> Self {
        Self::Button(button)
    }
}

impl Binding {
    pub fn name(self) -> &'static str {
        match self {
            Self::Unbound => "Unbound",
            Self::Button(Button::LeftTrigger) => "LeftTriggerButton",
            Self::Button(Button::RightTrigger) => "RightTriggerButton",
            Self::Button(button) => button.name(),
            Self::TriggerAxis(TriggerAxis::Left) => "LeftTriggerAxis",
            Self::TriggerAxis(TriggerAxis::Right) => "RightTriggerAxis",
            Self::LegacyTrigger(axis) => axis.button().name(),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Unbound => "UNBOUND",
            Self::Button(button) => button.label(),
            Self::TriggerAxis(TriggerAxis::Left) => "LT (XB)",
            Self::TriggerAxis(TriggerAxis::Right) => "RT (XB)",
            Self::LegacyTrigger(axis) => axis.button().label(),
        }
    }

    pub fn source_label(self) -> String {
        match self {
            Self::Unbound => "UNBOUND".into(),
            Self::TriggerAxis(TriggerAxis::Left) => "B-1".into(),
            Self::TriggerAxis(TriggerAxis::Right) => "B-2".into(),
            Self::Button(button) => format!("B{}", button as u8 + 1),
            // Old Rust saves did not record whether these were captured from
            // a button or Z axis. Keep the old visible label for compatibility.
            Self::LegacyTrigger(axis) => format!("B{}", axis.button() as u8 + 1),
        }
    }
}

pub fn parse_binding(name: &str) -> Option<Binding> {
    [
        Binding::Unbound,
        Binding::LegacyTrigger(TriggerAxis::Left),
        Binding::LegacyTrigger(TriggerAxis::Right),
        Binding::TriggerAxis(TriggerAxis::Left),
        Binding::TriggerAxis(TriggerAxis::Right),
    ]
    .into_iter()
    .chain(ALL.into_iter().map(Binding::Button))
    .find(|binding| binding.name() == name)
}

/// A raw browser gamepad control selected by the user for an unmapped pad.
/// Standard-mapped pads continue to use the browser's canonical layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BrowserGamepadControl {
    Axis { index: u32, positive: bool },
    Button { index: u32 },
}

impl BrowserGamepadControl {
    pub fn label(self) -> String {
        match self {
            Self::Axis { index, positive } => {
                format!("AXIS {index} {}", if positive { "+" } else { "-" })
            }
            Self::Button { index } => format!("BUTTON {index}"),
        }
    }
}

/// Per-direction raw controls used only when a browser gamepad has no
/// recognized layout. Missing fields in older saves keep all four unbound.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrowserDirectionBindings {
    pub left: Option<BrowserGamepadControl>,
    pub right: Option<BrowserGamepadControl>,
    pub up: Option<BrowserGamepadControl>,
    pub down: Option<BrowserGamepadControl>,
}

impl BrowserDirectionBindings {
    pub fn get(self, direction: usize) -> Option<BrowserGamepadControl> {
        match direction {
            0 => self.left,
            1 => self.right,
            2 => self.up,
            3 => self.down,
            _ => None,
        }
    }

    pub fn set(&mut self, direction: usize, control: BrowserGamepadControl) {
        let slot = match direction {
            0 => &mut self.left,
            1 => &mut self.right,
            2 => &mut self.up,
            3 => &mut self.down,
            _ => return,
        };
        *slot = Some(control);
    }
}

impl Button {
    pub fn mask(self) -> u32 {
        1 << self as u8
    }
}

/// Classic's B1..B10 wizard values translated to standard physical positions.
pub const ACTIONS: [(&str, &str, Button); 9] = [
    ("jump", "JUMP", Button::East),
    ("attack", "ACTION", Button::South),
    ("cycle", "SWITCH", Button::West),
    ("run", "RUN", Button::LeftShoulder),
    ("bomb", "BOMB", Button::LeftTrigger),
    ("rope", "ROPE", Button::RightTrigger),
    ("flare", "FLARE", Button::North),
    ("pay", "PURCHASE", Button::RightShoulder),
    ("start", "START", Button::Start),
];

pub fn default_bindings() -> BTreeMap<String, String> {
    validated_bindings(&BTreeMap::new())
}

/// Classic's `oGlobals` chooses joystick 1, using joystick 2 only when
/// joystick 1 is absent. Higher-index devices are never selected.
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) fn classic_gamepad_slot(
    connected_slots: impl IntoIterator<Item = usize>,
) -> Option<usize> {
    let mut primary_connected = false;
    let mut secondary_connected = false;
    for slot in connected_slots {
        match slot {
            0 => primary_connected = true,
            1 => secondary_connected = true,
            _ => {}
        }
    }
    if primary_connected {
        Some(0)
    } else if secondary_connected {
        Some(1)
    } else {
        None
    }
}

/// Classic warns when joystick 1 is absent even if gameplay can fall back to
/// joystick 2.
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) fn classic_primary_gamepad_connected(
    connected_slots: impl IntoIterator<Item = usize>,
) -> bool {
    connected_slots.into_iter().any(|slot| slot == 0)
}

/// Missing or unsupported values keep the defaults. The source wizard has no
/// controller-unbind operation, but its legacy config loader accepts zero.
pub fn validated_bindings(bindings: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    resolved_bindings(bindings)
        .map(|(action, binding)| (action.into(), binding.name().into()))
        .collect()
}

pub(crate) fn resolved_bindings(
    overrides: &BTreeMap<String, String>,
) -> impl Iterator<Item = (&'static str, Binding)> + '_ {
    ACTIONS.into_iter().map(|(action, _, default)| {
        let binding = overrides
            .get(action)
            .and_then(|name| parse_binding(name))
            .unwrap_or(Binding::Button(default));
        (action, binding)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_buttons_round_trip_and_match_standard_browser_indices() {
        for (index, button) in ALL.into_iter().enumerate() {
            let binding = Binding::Button(button);
            assert_eq!(parse_binding(binding.name()), Some(binding));
            assert_eq!(button.mask(), 1u32 << index);
            assert!(!button.label().is_empty());
        }
        for unsupported in ["", "B1", "Button18", "south"] {
            assert_eq!(parse_binding(unsupported), None);
        }
        assert_eq!(
            ALL.len(),
            20,
            "Classic captures joystick buttons 1 through 20"
        );
    }

    #[test]
    fn trigger_axis_button_and_legacy_bindings_keep_distinct_names_and_prompts() {
        let left_axis = Binding::TriggerAxis(TriggerAxis::Left);
        let right_axis = Binding::TriggerAxis(TriggerAxis::Right);
        let left_button = Binding::Button(Button::LeftTrigger);
        let right_button = Binding::Button(Button::RightTrigger);

        for (binding, name) in [
            (left_axis, "LeftTriggerAxis"),
            (right_axis, "RightTriggerAxis"),
            (left_button, "LeftTriggerButton"),
            (right_button, "RightTriggerButton"),
        ] {
            assert_eq!(binding.name(), name);
            assert_eq!(parse_binding(name), Some(binding));
        }
        assert_eq!(left_axis.source_label(), "B-1");
        assert_eq!(right_axis.source_label(), "B-2");
        assert_eq!(left_axis.label(), "LT (XB)");
        assert_eq!(right_axis.label(), "RT (XB)");
        assert_eq!(left_button.source_label(), "B7");
        assert_eq!(right_button.source_label(), "B8");
        assert_eq!(
            parse_binding("LeftTrigger"),
            Some(Binding::LegacyTrigger(TriggerAxis::Left))
        );
        assert_eq!(
            parse_binding("RightTrigger"),
            Some(Binding::LegacyTrigger(TriggerAxis::Right))
        );
    }

    #[test]
    fn unbound_legacy_actions_survive_validation_and_json_binding_roundtrips() {
        let bindings = BTreeMap::from([("jump".into(), "Unbound".into())]);
        let validated = validated_bindings(&bindings);

        assert_eq!(validated["jump"], "Unbound");
        assert_eq!(parse_binding(&validated["jump"]), Some(Binding::Unbound));
        assert_eq!(
            Binding::Unbound.label(),
            "UNBOUND",
            "legacy zero is visible as an intentional unbound action"
        );
        assert_ne!(validated["attack"], "Unbound");
    }

    #[test]
    fn classic_gamepad_selection_prefers_pad_one_and_uses_pad_two_only_as_fallback() {
        assert_eq!(classic_gamepad_slot([0, 1]), Some(0));
        assert_eq!(classic_gamepad_slot([1, 0]), Some(0));
        assert_eq!(classic_gamepad_slot([1]), Some(1));
        assert_eq!(classic_gamepad_slot([2]), None);
        assert_eq!(classic_gamepad_slot([1, 2]), Some(1));
    }

    #[test]
    fn classic_warning_checks_pad_one_even_when_gameplay_falls_back_to_pad_two() {
        assert!(!classic_primary_gamepad_connected([1]));
        assert_eq!(classic_gamepad_slot([1]), Some(1));
        assert!(classic_primary_gamepad_connected([0, 1]));
    }
}
