//! Gilrs device selection and translation to portable Classic controls.

use std::collections::HashMap;

use super::{
    ControllerButton, ControllerButtons, ControllerDirections, ControllerSample, InputState,
    controller,
    trigger::{
        analog_trigger_button_values, classic_trigger_axis_values_with_buttons,
        classic_trigger_routes,
    },
};

pub(super) struct NativeController {
    gilrs: Option<gilrs::Gilrs>,
    pub(super) discard_queued_events: bool,
    extra_codes: HashMap<gilrs::GamepadId, [Option<gilrs::ev::Code>; 3]>,
}

impl Default for NativeController {
    fn default() -> Self {
        Self {
            gilrs: gilrs::Gilrs::new().ok(),
            discard_queued_events: false,
            extra_codes: HashMap::new(),
        }
    }
}

impl InputState {
    pub fn update_gamepad(&mut self) {
        let Some(mut gilrs) = self.native_controller.gilrs.take() else {
            self.gamepad_available = false;
            self.primary_gamepad_connected = false;
            self.accept_controller_poll(None);
            return;
        };
        // Sampling after every queued event preserves a press/release pair that
        // arrives between two presentation frames. After suspension, Classic
        // has not polled during the frozen interval, so consume the backend's
        // backlog and compare only its final state with the last active sample.
        let discard_queued_events = self.native_controller.discard_queued_events;
        let mut event_samples = Vec::new();
        while gilrs.next_event().is_some() {
            if !discard_queued_events {
                event_samples.push(self.native_controller.sample(&gilrs));
            }
        }
        let final_sample = self.native_controller.sample(&gilrs);
        self.gamepad_available = gilrs.gamepads().next().is_some();
        self.primary_gamepad_connected = self.gamepad_available;
        self.accept_native_gamepad_samples(event_samples, final_sample);
        self.native_controller.gilrs = Some(gilrs);
    }

    pub(super) fn accept_native_gamepad_samples(
        &mut self,
        queued_samples: impl IntoIterator<Item = Option<ControllerSample>>,
        final_sample: Option<ControllerSample>,
    ) {
        let discard_queued_events =
            std::mem::take(&mut self.native_controller.discard_queued_events);
        if !discard_queued_events {
            for sample in queued_samples {
                self.accept_controller_poll(sample);
            }
        }
        self.accept_controller_poll(final_sample);
    }
}

impl NativeController {
    fn sample(&mut self, gilrs: &gilrs::Gilrs) -> Option<ControllerSample> {
        use gilrs::{Axis, Button};
        // Gilrs IDs are stable device identities, not Classic joystick slots:
        // unplugging a pad can leave a gap and later devices receive higher IDs.
        // Classic chooses the first two currently connected devices instead.
        let gamepads = first_two_connected_gamepads(gilrs.gamepads().map(|(_id, gamepad)| gamepad));
        let slots = gamepads
            .iter()
            .enumerate()
            .filter_map(|(slot, pad)| pad.is_some().then_some(slot));
        let Some(slot) = controller::classic_gamepad_slot(slots) else {
            return None;
        };
        let pad = gamepads[slot].expect("selected native gamepad slot is connected");
        let extra_codes = self.extra_button_codes(&pad);
        let x = pad.value(Axis::LeftStickX);
        let y = pad.value(Axis::LeftStickY);
        let directions = ControllerDirections {
            left: pad.is_pressed(Button::DPadLeft),
            right: pad.is_pressed(Button::DPadRight),
            up: pad.is_pressed(Button::DPadUp),
            down: pad.is_pressed(Button::DPadDown),
        }
        .with_stick(x, y);
        let left_z_mapped = pad.axis_code(Axis::LeftZ).is_some();
        let right_z_mapped = pad.axis_code(Axis::RightZ).is_some();
        let left_z = pad.axis_data(Axis::LeftZ).map(|axis| axis.value());
        let right_z = pad.axis_data(Axis::RightZ).map(|axis| axis.value());
        // Gilrs may map one or more physical codes to the same logical trigger
        // button. Inspect every sample so an axis-backed value is not hidden
        // by a digital code selected by button_code()'s reverse lookup.
        let trigger_button_axes =
            analog_trigger_button_values(pad.state().buttons().filter_map(|(code, data)| {
                let gilrs::ev::AxisOrBtn::Btn(button) = pad.axis_or_btn_name(code)? else {
                    return None;
                };
                let trigger = native_trigger_axis(button)?;
                Some((trigger, pad.deadzone(code).is_some(), data.value()))
            }));
        let [left_trigger_axis, right_trigger_axis] = classic_trigger_axis_values_with_buttons(
            left_z_mapped,
            right_z_mapped,
            left_z,
            right_z,
            trigger_button_axes,
        );
        let trigger_routes = [
            classic_trigger_routes(pad.is_pressed(Button::LeftTrigger2), left_trigger_axis),
            classic_trigger_routes(pad.is_pressed(Button::RightTrigger2), right_trigger_axis),
        ];
        let trigger_axes = [trigger_routes[0][1], trigger_routes[1][1]];
        let mut physical = 0;
        for button in controller::ALL {
            let pressed = match button {
                ControllerButton::LeftTrigger => trigger_routes[0][0],
                ControllerButton::RightTrigger => trigger_routes[1][0],
                _ => {
                    // Use mapped button data, since is_pressed also checks a
                    // fallback native code when the mapping is absent.
                    native_controller_button(button)
                        .and_then(|native| pad.button_data(native))
                        .or_else(|| {
                            native_extra_slot(button)
                                .and_then(|slot| extra_codes[slot])
                                .and_then(|code| pad.state().button_data(code))
                        })
                        .is_some_and(|data| data.is_pressed())
                }
            };
            if pressed {
                physical |= button.mask();
            }
        }
        Some(ControllerSample {
            buttons: ControllerButtons {
                physical,
                trigger_axes,
            },
            directions,
        })
    }

    fn extra_button_codes(&mut self, pad: &gilrs::Gamepad<'_>) -> [Option<gilrs::ev::Code>; 3] {
        use gilrs::Button;

        let slots = self
            .extra_codes
            .entry(pad.id())
            .or_insert_with(|| [pad.button_code(Button::C), pad.button_code(Button::Z), None]);
        let mut unknown_codes: Vec<_> = pad
            .state()
            .buttons()
            .filter_map(|(code, _)| pad.axis_or_btn_name(code).is_none().then_some(code))
            .collect();
        unknown_codes.sort_by_key(gilrs::ev::Code::into_u32);
        fill_native_extra_button_slots(slots, unknown_codes);
        *slots
    }
}

pub(super) fn first_two_connected_gamepads<T>(
    connected: impl IntoIterator<Item = T>,
) -> [Option<T>; 2] {
    let mut connected = connected.into_iter();
    [connected.next(), connected.next()]
}

pub(super) fn native_trigger_axis(button: gilrs::Button) -> Option<controller::TriggerAxis> {
    use gilrs::Button;

    match button {
        // Gilrs mappings differ: XInput and many SDL mappings use Trigger2,
        // while some standard mappings expose the analog trigger as Trigger.
        Button::LeftTrigger | Button::LeftTrigger2 => Some(controller::TriggerAxis::Left),
        Button::RightTrigger | Button::RightTrigger2 => Some(controller::TriggerAxis::Right),
        _ => None,
    }
}

pub(super) fn native_controller_button(button: ControllerButton) -> Option<gilrs::Button> {
    use gilrs::Button;
    Some(match button {
        ControllerButton::South => Button::South,
        ControllerButton::East => Button::East,
        ControllerButton::West => Button::West,
        ControllerButton::North => Button::North,
        ControllerButton::LeftShoulder => Button::LeftTrigger,
        ControllerButton::RightShoulder => Button::RightTrigger,
        ControllerButton::LeftTrigger => Button::LeftTrigger2,
        ControllerButton::RightTrigger => Button::RightTrigger2,
        ControllerButton::Select => Button::Select,
        ControllerButton::Start => Button::Start,
        ControllerButton::LeftStick => Button::LeftThumb,
        ControllerButton::RightStick => Button::RightThumb,
        ControllerButton::DPadUp => Button::DPadUp,
        ControllerButton::DPadDown => Button::DPadDown,
        ControllerButton::DPadLeft => Button::DPadLeft,
        ControllerButton::DPadRight => Button::DPadRight,
        ControllerButton::Mode => Button::Mode,
        ControllerButton::Extra1 | ControllerButton::Extra2 | ControllerButton::Extra3 => {
            return None;
        }
    })
}

pub(super) fn native_extra_slot(button: ControllerButton) -> Option<usize> {
    match button {
        ControllerButton::Extra1 => Some(0),
        ControllerButton::Extra2 => Some(1),
        ControllerButton::Extra3 => Some(2),
        _ => None,
    }
}

pub(super) fn fill_native_extra_button_slots<T: Copy + Eq>(
    slots: &mut [Option<T>; 3],
    codes: impl IntoIterator<Item = T>,
) {
    for code in codes {
        if slots.iter().flatten().any(|current| *current == code) {
            continue;
        }
        if let Some(slot) = slots.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(code);
        }
    }
}
