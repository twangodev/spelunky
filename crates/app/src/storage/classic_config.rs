//! Native imports of Classic settings and lifetime statistics.

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::{
    Settings, classic_volume,
    native::{ProfileLayout, read_first_file},
};
use crate::input::classic_key_binding;

pub(super) fn read_classic_stats_file() -> Result<Option<String>, String> {
    read_first_file(["stats.txt"])
        .map_err(|error| format!("Cannot read classic stats.txt: {error}"))
}

/// Classic resolves its three configuration files relative to the process
/// working directory. Also inspect the native save roots so an install that
/// kept these files beside `save.json` can migrate them after the port moved
/// its save into the platform's user-data directory.
pub(super) fn read_classic_settings() -> Result<Option<Settings>, String> {
    let mut directories = Vec::from_iter(std::env::current_dir());
    directories.extend(ProfileLayout::CURRENT.directory());
    directories.extend(ProfileLayout::Legacy.directory());
    directories.dedup();
    read_classic_settings_from_dirs(&directories)
}

pub(super) fn read_classic_settings_from_dirs(
    directories: &[PathBuf],
) -> Result<Option<Settings>, String> {
    let first_file = |name: &str| {
        read_first_file(directories.iter().map(|dir| dir.join(name)))
            .map_err(|error| format!("Cannot read Classic {name}: {error}"))
    };
    Ok(apply_classic_settings_files(
        first_file("settings.cfg")?.as_deref(),
        first_file("keys.cfg")?.as_deref(),
        first_file("gamepad.cfg")?.as_deref(),
    ))
}

pub(super) fn apply_classic_settings_files(
    settings_file: Option<&str>,
    keys_file: Option<&str>,
    gamepad_file: Option<&str>,
) -> Option<Settings> {
    let mut settings = Settings::default();
    let mut imported =
        import_classic_settings_cfg(&mut settings, settings_file.unwrap_or_default());
    imported |= import_classic_bindings(
        &mut settings.bindings,
        keys_file.unwrap_or_default(),
        crate::input::CLASSIC_KEY_ORDER,
        classic_key_binding,
    );
    imported |= import_classic_bindings(
        &mut settings.controller_bindings,
        gamepad_file.unwrap_or_default(),
        crate::controller::ACTIONS.map(|(action, _, _)| action),
        classic_gamepad_binding,
    );
    imported.then_some(settings)
}

fn classic_config_integer(value: &str) -> Option<i32> {
    let number = value.parse::<f64>().ok()?;
    let integer = number as i32;
    (f64::from(integer) == number).then_some(integer)
}

fn import_classic_settings_cfg(settings: &mut Settings, contents: &str) -> bool {
    let mut imported = false;
    let toggles = [
        &mut settings.fullscreen,
        &mut settings.graphics_high,
        &mut settings.down_to_run,
        &mut settings.controller_enabled,
    ];
    let mut lines = contents.lines().map(str::trim);
    for (target, line) in toggles.into_iter().zip(&mut lines) {
        if let Some(value) = classic_config_integer(line) {
            *target = value != 0;
            imported = true;
        }
    }

    // The port uses an adaptive viewport and skips Classic's scale entry.
    let volumes = [&mut settings.music_volume, &mut settings.effects_volume];
    for (target, line) in volumes.into_iter().zip(lines.skip(1)) {
        if let Ok(level) = line.parse::<f32>()
            && level.is_finite()
        {
            *target = classic_volume::value_from_level(level.clamp(0.0, 17.0));
            imported = true;
        }
    }
    imported
}

fn import_classic_bindings(
    bindings: &mut BTreeMap<String, String>,
    contents: &str,
    actions: impl IntoIterator<Item = &'static str>,
    parse_binding: impl Fn(i32) -> Option<String>,
) -> bool {
    let mut imported = false;
    for (action, line) in actions.into_iter().zip(contents.lines()) {
        if let Some(binding) = classic_config_integer(line.trim()).and_then(&parse_binding) {
            bindings.insert(action.into(), binding);
            imported = true;
        }
    }
    imported
}

fn classic_gamepad_binding(value: i32) -> Option<String> {
    use crate::controller::{Binding, TriggerAxis};

    let binding = match value {
        0 => Binding::Unbound,
        // Keep Classic's signed Z-axis bindings distinct from physical
        // buttons 7 and 8 when importing its controller configuration.
        -1 => Binding::TriggerAxis(TriggerAxis::Left),
        -2 => Binding::TriggerAxis(TriggerAxis::Right),
        1.. => Binding::Button(*crate::controller::ALL.get((value - 1) as usize)?),
        _ => return None,
    };
    Some(binding.name().into())
}
