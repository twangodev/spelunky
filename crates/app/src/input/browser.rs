//! Browser gamepad sampling and raw direction calibration.

use super::{
    ControllerButton, ControllerButtons, ControllerDirections, ControllerSample, DEAD_ZONE,
    InputState, controller, trigger::classic_trigger_routes,
};

const DIRECTION_CAPTURE_THRESHOLD: f32 = 0.5;

impl InputState {
    #[cfg(target_arch = "wasm32")]
    pub fn update_gamepad(&mut self) {
        use wasm_bindgen::JsCast;
        self.primary_gamepad_connected = false;
        self.gamepad_available = false;
        if let Some(pads) =
            web_sys::window().and_then(|window| window.navigator().get_gamepads().ok())
        {
            let slots: Vec<_> = [0_usize, 1]
                .into_iter()
                .filter(|slot| {
                    pads.get(*slot as u32)
                        .dyn_into::<web_sys::Gamepad>()
                        .is_ok_and(|pad| pad.connected())
                })
                .collect();
            self.primary_gamepad_connected =
                controller::classic_primary_gamepad_connected(slots.iter().copied());
            self.gamepad_available = slots.iter().any(|slot| *slot <= 1);
            if let Some(slot) = controller::classic_gamepad_slot(slots.iter().copied()) {
                let Ok(pad) = pads.get(slot as u32).dyn_into::<web_sys::Gamepad>() else {
                    self.accept_controller_poll(None);
                    return;
                };
                // Select by source slot before checking connection. Raw button
                // ordinals remain bindable, but only `standard` defines the
                // axis and d-pad indices consumed as movement below.
                if !pad.connected() {
                    self.accept_browser_direction_capture(&[]);
                    self.accept_controller_poll(None);
                    return;
                }
                let buttons = pad.buttons();
                let samples: Vec<BrowserButtonSample> = (0..buttons.length())
                    .map(|index| {
                        buttons
                            .get(index)
                            .dyn_into::<web_sys::GamepadButton>()
                            .map(|button| BrowserButtonSample {
                                pressed: button.pressed(),
                                value: button.value() as f32,
                            })
                            .unwrap_or_default()
                    })
                    .collect();
                let axes = pad.axes();
                let axes: Vec<f32> = (0..axes.length())
                    .map(|index| axes.get(index).as_f64().unwrap_or(0.0) as f32)
                    .collect();
                self.accept_browser_controller_sample(
                    &samples,
                    &axes,
                    pad.mapping() == web_sys::GamepadMappingType::Standard,
                );
                return;
            }
        }
        self.accept_browser_direction_capture(&[]);
        self.accept_controller_poll(None);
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
        let mut controls = ControllerButtons::default();
        for button in controller::ALL {
            let sample = buttons.get(button as usize).copied().unwrap_or_default();
            let trigger = match button {
                ControllerButton::LeftTrigger => Some(0),
                ControllerButton::RightTrigger => Some(1),
                _ => None,
            };
            let pressed = match trigger {
                Some(index) => {
                    let value = if standard_mapping { sample.value } else { 0.0 };
                    let [pressed, axis_pressed] = classic_trigger_routes(sample.pressed, value);
                    controls.trigger_axes[index] = axis_pressed;
                    pressed
                }
                None => sample.above_button_threshold(),
            };
            if pressed {
                controls.physical |= button.mask();
            }
        }
        let directions = if standard_mapping {
            let x = axes.first().copied().unwrap_or(0.0);
            let y = axes.get(1).copied().unwrap_or(0.0);
            let held = controls.physical;
            ControllerDirections {
                left: held & ControllerButton::DPadLeft.mask() != 0,
                right: held & ControllerButton::DPadRight.mask() != 0,
                up: held & ControllerButton::DPadUp.mask() != 0,
                down: held & ControllerButton::DPadDown.mask() != 0,
            }
            // Browser stick Y increases downward.
            .with_stick(x, -y)
        } else {
            let calibrated: [bool; 4] = std::array::from_fn(|direction| {
                self.browser_direction_bindings
                    .get(direction)
                    .is_some_and(|control| browser_gamepad_control_pressed(control, buttons, axes))
            });
            calibrated.into()
        };
        let active_direction_controls = active_browser_direction_controls(buttons, axes);
        self.accept_browser_direction_capture(&active_direction_controls);
        self.accept_controller_poll(Some(ControllerSample {
            buttons: controls,
            directions,
        }));
    }

    fn accept_browser_direction_capture(&mut self, active: &[controller::BrowserGamepadControl]) {
        if active.is_empty() {
            self.browser_direction_capture_held = false;
            self.browser_direction_capture_blocked = false;
        } else if !self.browser_direction_capture_held {
            // A single physical stroke identifies one binding. Simultaneous
            // controls are ambiguous, so require an all-neutral retry.
            if active.len() == 1 && !self.browser_direction_capture_blocked {
                // The host accepts at most one stroke per frame.
                self.browser_direction_pending.get_or_insert(active[0]);
            }
            self.browser_direction_capture_held = true;
        }
    }

    pub(super) fn block_browser_direction_capture(&mut self) {
        self.browser_direction_capture_blocked = true;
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
    control: controller::BrowserGamepadControl,
    buttons: &[BrowserButtonSample],
    axes: &[f32],
) -> bool {
    match control {
        controller::BrowserGamepadControl::Axis { index, positive } => {
            let value = axes.get(index as usize).copied().unwrap_or(0.0);
            if positive {
                value > DEAD_ZONE
            } else {
                value < -DEAD_ZONE
            }
        }
        controller::BrowserGamepadControl::Button { index } => buttons
            .get(index as usize)
            .is_some_and(|sample| sample.above_button_threshold()),
    }
}

fn active_browser_direction_controls(
    buttons: &[BrowserButtonSample],
    axes: &[f32],
) -> Vec<controller::BrowserGamepadControl> {
    let mut active = Vec::new();
    for (index, value) in axes.iter().copied().enumerate() {
        if value.abs() > DIRECTION_CAPTURE_THRESHOLD {
            active.push(controller::BrowserGamepadControl::Axis {
                index: index as u32,
                positive: value > 0.0,
            });
        }
    }
    for (index, sample) in buttons.iter().copied().enumerate() {
        if sample.above_button_threshold() {
            active.push(controller::BrowserGamepadControl::Button {
                index: index as u32,
            });
        }
    }
    active
}
