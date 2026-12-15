//! Browser gamepad sampling and raw direction calibration.

use super::{
    ControllerButton, ControllerButtons, ControllerSample, DEAD_ZONE, InputState, UiButton,
    UiButtons, controller, standard_directions, trigger::classic_trigger_routes,
};

use controller::BrowserGamepadControl;

const DIRECTION_CAPTURE_THRESHOLD: f32 = 0.5;

impl InputState {
    #[cfg(target_arch = "wasm32")]
    pub fn update_gamepad(&mut self) {
        use wasm_bindgen::JsCast;
        let pads = web_sys::window().and_then(|window| window.navigator().get_gamepads().ok());
        let controllers = [0, 1].map(|slot| {
            pads.as_ref()?
                .get(slot)
                .dyn_into::<web_sys::Gamepad>()
                .ok()
                .filter(web_sys::Gamepad::connected)
        });
        let occupied = controllers
            .iter()
            .enumerate()
            .filter_map(|(slot, pad)| pad.is_some().then_some(slot));
        let (selected, primary_connected) = controller::classic_gamepad_selection(occupied);
        self.primary_gamepad_connected = primary_connected;
        self.gamepad_available = selected.is_some();
        let Some(pad) = selected
            .and_then(|slot| controllers[slot].as_ref())
            .filter(|pad| pad.connected())
        else {
            self.accept_browser_direction_capture(&[], &[]);
            self.accept_controller_poll(None);
            return;
        };

        let buttons = pad
            .buttons()
            .iter()
            .map(|raw| {
                raw.dyn_into::<web_sys::GamepadButton>()
                    .map(|button| BrowserButtonSample {
                        pressed: button.pressed(),
                        value: button.value() as f32,
                    })
                    .unwrap_or_default()
            })
            .collect::<Vec<_>>();
        let axes = pad
            .axes()
            .iter()
            .map(|axis| axis.as_f64().unwrap_or(0.0) as f32)
            .collect::<Vec<_>>();
        self.accept_browser_controller_sample(
            &buttons,
            &axes,
            pad.mapping() == web_sys::GamepadMappingType::Standard,
        );
    }

    /// Keep action-button ordinals for the controller setup. Directional
    /// controls use the canonical layout when available, or user-calibrated
    /// raw controls when the browser reports no mapping.
    pub(super) fn accept_browser_controller_sample(
        &mut self,
        buttons: &[BrowserButtonSample],
        axes: &[f32],
        standard_mapping: bool,
    ) {
        let sample =
            |button: ControllerButton| buttons.get(button as usize).copied().unwrap_or_default();
        let controls = ControllerButtons::sample(
            |button| sample(button).above_button_threshold(),
            |axis| {
                let sample = sample(axis.button());
                let value = if standard_mapping { sample.value } else { 0.0 };
                classic_trigger_routes(sample.pressed, value)
            },
        );
        let directions = if standard_mapping {
            let x = axes.first().copied().unwrap_or(0.0);
            let y = axes.get(1).copied().unwrap_or(0.0);
            // Browser stick Y increases downward.
            standard_directions(|button| controls.pressed(button), x, -y)
        } else {
            let binding = self.browser_direction_bindings;
            let pressed = |control: Option<BrowserGamepadControl>| {
                control
                    .is_some_and(|control| browser_gamepad_control_pressed(control, buttons, axes))
            };
            let mut held = UiButtons::empty();
            held.set(UiButton::Left, pressed(binding.left));
            held.set(UiButton::Right, pressed(binding.right));
            held.set(UiButton::Up, pressed(binding.up));
            held.set(UiButton::Down, pressed(binding.down));
            held
        };
        self.accept_browser_direction_capture(buttons, axes);
        self.accept_controller_poll(Some(ControllerSample {
            buttons: controls,
            directions,
        }));
    }

    fn accept_browser_direction_capture(&mut self, buttons: &[BrowserButtonSample], axes: &[f32]) {
        let axes = axes.iter().enumerate().filter_map(|(index, &value)| {
            (value.abs() > DIRECTION_CAPTURE_THRESHOLD).then_some(BrowserGamepadControl::Axis {
                index: index as u32,
                positive: value > 0.0,
            })
        });
        let buttons = buttons.iter().enumerate().filter_map(|(index, sample)| {
            sample
                .above_button_threshold()
                .then_some(BrowserGamepadControl::Button {
                    index: index as u32,
                })
        });

        // An ambiguous stroke still requires neutral input before retrying.
        let mut active = axes.chain(buttons);
        let first = active.next();
        if self.browser_direction_stroke.observe(first.is_some())
            && let Some(control) = first
            && active.next().is_none()
        {
            self.browser_direction_pending.get_or_insert(control);
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct BrowserButtonSample {
    pub(super) pressed: bool,
    pub(super) value: f32,
}

impl BrowserButtonSample {
    fn above_button_threshold(self) -> bool {
        self.pressed || self.value > DIRECTION_CAPTURE_THRESHOLD
    }
}

fn browser_gamepad_control_pressed(
    control: BrowserGamepadControl,
    buttons: &[BrowserButtonSample],
    axes: &[f32],
) -> bool {
    match control {
        BrowserGamepadControl::Axis { index, positive } => {
            let value = axes.get(index as usize).copied().unwrap_or(0.0);
            if positive {
                value > DEAD_ZONE
            } else {
                value < -DEAD_ZONE
            }
        }
        BrowserGamepadControl::Button { index } => buttons
            .get(index as usize)
            .is_some_and(|sample| sample.above_button_threshold()),
    }
}
