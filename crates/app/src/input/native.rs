//! Gilrs device selection and translation to portable Classic controls.

use std::collections::HashMap;

use super::{
    ControllerButton, ControllerButtons, ControllerSample, InputState, controller,
    standard_directions,
    trigger::{analog_trigger_button_values, classic_trigger_axis_values, classic_trigger_routes},
};

#[derive(better_default::Default)]
pub(super) struct NativeController {
    #[default(gilrs::Gilrs::new().ok())]
    gilrs: Option<gilrs::Gilrs>,
    pub(super) discard_queued_events: bool,
    extra_codes: HashMap<gilrs::GamepadId, [Option<gilrs::ev::Code>; 3]>,
}

impl InputState {
    pub fn update_gamepad(&mut self) {
        let Some(mut gilrs) = self.native_controller.gilrs.take() else {
            self.gamepad_available = false;
            self.primary_gamepad_connected = false;
            self.accept_controller_poll(None);
            return;
        };
        while gilrs.next_event().is_some() {
            self.on_native_gamepad_event(|controller| controller.sample(&gilrs));
        }
        let current = self.native_controller.sample(&gilrs);
        self.finish_native_gamepad_poll(current);
        self.native_controller.gilrs = Some(gilrs);
    }

    // Preserve short taps between frames. After a suspension, drain the
    // backlog without sampling it and compare only the current state.
    pub(super) fn on_native_gamepad_event(
        &mut self,
        sample: impl FnOnce(&mut NativeController) -> Option<ControllerSample>,
    ) {
        if !self.native_controller.discard_queued_events {
            let state = sample(&mut self.native_controller);
            self.accept_controller_poll(state);
        }
    }

    pub(super) fn finish_native_gamepad_poll(&mut self, current: Option<ControllerSample>) {
        self.native_controller.discard_queued_events = false;
        self.gamepad_available = current.is_some();
        self.primary_gamepad_connected = self.gamepad_available;
        self.accept_controller_poll(current);
    }
}

impl NativeController {
    fn sample(&mut self, gilrs: &gilrs::Gilrs) -> Option<ControllerSample> {
        use gilrs::Axis;
        // The first connected device occupies Classic's primary slot even
        // when hotplugging leaves gaps in Gilrs' stable device IDs.
        let (_, pad) = gilrs.gamepads().next()?;
        let extra_codes = self.extra_button_codes(&pad);
        let pressed =
            |button: ControllerButton| button.native().is_some_and(|native| pad.is_pressed(native));
        let directions = standard_directions(
            pressed,
            pad.value(Axis::LeftStickX),
            pad.value(Axis::LeftStickY),
        );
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
        let z_axes = [Axis::LeftZ, Axis::RightZ];
        let trigger_values = classic_trigger_axis_values(
            z_axes.map(|axis| pad.axis_code(axis).is_some()),
            z_axes.map(|axis| pad.axis_data(axis).map(|sample| sample.value())),
            trigger_button_axes,
        );
        let buttons = ControllerButtons::sample(
            |button| {
                // is_pressed also checks a fallback native code when the mapping is absent.
                button
                    .native()
                    .and_then(|native| pad.button_data(native))
                    .or_else(|| {
                        native_extra_slot(button)
                            .and_then(|slot| extra_codes[slot])
                            .and_then(|code| pad.state().button_data(code))
                    })
                    .is_some_and(|data| data.is_pressed())
            },
            |axis| classic_trigger_routes(pressed(axis.button()), trigger_values[axis as usize]),
        );
        Some(ControllerSample {
            buttons,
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
