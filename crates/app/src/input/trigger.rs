//! Classic separates numbered controller buttons from the signed Z axis.

#[cfg(any(test, not(target_arch = "wasm32")))]
use crate::controller;

// Keep the provider's digital state independent of the >0.1 axis threshold.
pub(super) fn classic_trigger_routes(button_pressed: bool, axis_value: f32) -> [bool; 2] {
    [button_pressed, axis_value > 0.1]
}

/// A lone LeftZ is Classic's signed shared axis. Otherwise each trigger
/// uses its own Z sample, falling back to an axis-backed button on XInput.
#[cfg(any(test, not(target_arch = "wasm32")))]
pub(super) fn classic_trigger_axis_values(
    mapped: [bool; 2],
    axes: [Option<f32>; 2],
    buttons: [Option<f32>; 2],
) -> [f32; 2] {
    if mapped == [true, false] {
        let z = axes[0].unwrap_or_default();
        return [z.max(0.0), (-z).max(0.0)];
    }
    std::array::from_fn(|side| {
        axes[side]
            .filter(|_| mapped[side])
            .map(|value| (value + 1.0) * 0.5)
            .or(buttons[side])
            .unwrap_or_default()
            .clamp(0.0, 1.0)
    })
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
        let index = trigger as usize;
        let value = value.clamp(0.0, 1.0);
        values[index] = Some(values[index].map_or(value, |current| current.max(value)));
    }
    values
}
