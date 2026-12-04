//! Classic separates numbered controller buttons from the signed Z axis.

#[cfg(any(test, not(target_arch = "wasm32")))]
use crate::controller;

// Keep the provider's digital state independent of the >0.1 axis threshold.
pub(super) fn classic_trigger_routes(button_pressed: bool, axis_value: f32) -> [bool; 2] {
    [button_pressed, axis_value > 0.1]
}

/// Gilrs exposes separate trigger axes on most controllers, normalized to
/// [-1, 1]. Some controllers expose the Classic signed Z axis as one mapping,
/// with its positive and negative halves assigned to the two triggers.
#[cfg(any(test, not(target_arch = "wasm32")))]
pub(super) fn classic_trigger_axis_values(
    left_z_mapped: bool,
    right_z_mapped: bool,
    left_z: Option<f32>,
    right_z: Option<f32>,
) -> [f32; 2] {
    let separate_axis =
        |sample: Option<f32>| sample.map_or(0.0, |value| ((value + 1.0) * 0.5).clamp(0.0, 1.0));
    match (left_z_mapped, right_z_mapped) {
        (true, false) => {
            let value = left_z.unwrap_or(0.0);
            [value.max(0.0), (-value).max(0.0)]
        }
        (false, true) => [0.0, separate_axis(right_z)],
        (true, true) => [separate_axis(left_z), separate_axis(right_z)],
        (false, false) => [0.0, 0.0],
    }
}

/// Gather analog axis values that Gilrs maps to logical trigger buttons. A
/// gamepad can expose both a digital button and an analog axis for one logical
/// trigger, so keep the largest axis-backed sample and ignore digital codes.
#[cfg(any(test, not(target_arch = "wasm32")))]
pub(super) fn analog_trigger_button_values(
    samples: impl IntoIterator<Item = (controller::TriggerAxis, bool, f32)>,
) -> [Option<f32>; 2] {
    let mut values: [Option<f32>; 2] = [None; 2];
    for (trigger, is_axis_code, value) in samples {
        if !is_axis_code {
            continue;
        }
        let index = match trigger {
            controller::TriggerAxis::Left => 0,
            controller::TriggerAxis::Right => 1,
        };
        let value = value.clamp(0.0, 1.0);
        values[index] = Some(values[index].map_or(value, |current| current.max(value)));
    }
    values
}

/// XInput exposes trigger axes through Gilrs' analog LeftTrigger2/RightTrigger2
/// button values instead of LeftZ/RightZ. Preserve the signed shared-Z split
/// when that mapping exists.
#[cfg(any(test, not(target_arch = "wasm32")))]
pub(super) fn classic_trigger_axis_values_with_buttons(
    left_z_mapped: bool,
    right_z_mapped: bool,
    left_z: Option<f32>,
    right_z: Option<f32>,
    trigger_button_axes: [Option<f32>; 2],
) -> [f32; 2] {
    let mut values = classic_trigger_axis_values(left_z_mapped, right_z_mapped, left_z, right_z);
    if left_z_mapped && !right_z_mapped {
        // One mapped Z axis can be Classic's signed, shared pair of triggers.
        return values;
    }
    if !left_z_mapped || left_z.is_none() {
        if let Some(value) = trigger_button_axes[0] {
            values[0] = value.clamp(0.0, 1.0);
        }
    }
    if !right_z_mapped || right_z.is_none() {
        if let Some(value) = trigger_button_axes[1] {
            values[1] = value.clamp(0.0, 1.0);
        }
    }
    values
}
