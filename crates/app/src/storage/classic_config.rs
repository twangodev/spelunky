//! Native imports of Classic settings and lifetime statistics.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::{
    Settings,
    native::{legacy_profile_path, profile_path, read_optional_file},
};

/// Classic config is only the source of settings for a new Rust profile. Any
/// existing Rust JSON, including an unreadable/future save, takes precedence.
pub(super) fn should_import_classic_settings(stored: &Result<Option<String>, String>) -> bool {
    matches!(stored, Ok(None))
}

pub(super) fn read_classic_stats_file() -> Result<Option<String>, String> {
    read_optional_file(Path::new("stats.txt"))
        .map_err(|error| format!("Cannot read classic stats.txt: {error}"))
}

pub(super) fn read_classic_settings() -> Result<Option<Settings>, String> {
    read_classic_settings_from_dirs(&classic_settings_directories())
}

/// Classic resolves its three configuration files relative to the process
/// working directory. Also inspect the native save roots so an install that
/// kept these files beside `save.json` can migrate them after the port moved
/// its save into the platform's user-data directory.
fn classic_settings_directories() -> Vec<PathBuf> {
    let mut directories = Vec::new();
    if let Ok(directory) = std::env::current_dir() {
        directories.push(directory);
    }
    for save_path in [profile_path().ok(), legacy_profile_path().ok()]
        .into_iter()
        .flatten()
    {
        if let Some(directory) = save_path.parent() {
            directories.push(directory.to_owned());
        }
    }
    directories.dedup();
    directories
}

pub(super) fn read_classic_settings_from_dirs(
    directories: &[PathBuf],
) -> Result<Option<Settings>, String> {
    fn first_file(directories: &[PathBuf], name: &str) -> Result<Option<String>, String> {
        for directory in directories {
            if let Some(contents) = read_optional_file(&directory.join(name))
                .map_err(|error| format!("Cannot read Classic {name}: {error}"))?
            {
                return Ok(Some(contents));
            }
        }
        Ok(None)
    }

    let settings_file = first_file(directories, "settings.cfg")?;
    let keys_file = first_file(directories, "keys.cfg")?;
    let gamepad_file = first_file(directories, "gamepad.cfg")?;
    apply_classic_settings_files(
        settings_file.as_deref(),
        keys_file.as_deref(),
        gamepad_file.as_deref(),
    )
}

pub(super) fn apply_classic_settings_files(
    settings_file: Option<&str>,
    keys_file: Option<&str>,
    gamepad_file: Option<&str>,
) -> Result<Option<Settings>, String> {
    let mut settings = Settings::default();
    let mut imported = false;
    if let Some(contents) = settings_file {
        imported |= import_classic_settings_cfg(&mut settings, contents);
    }
    if let Some(contents) = keys_file {
        imported |= import_classic_keys_cfg(&mut settings, contents);
    }
    if let Some(contents) = gamepad_file {
        imported |= import_classic_gamepad_cfg(&mut settings, contents);
    }
    Ok(imported.then_some(settings))
}

fn config_line(contents: &str, index: usize) -> Option<&str> {
    contents.lines().nth(index).map(str::trim)
}

fn classic_config_number(value: &str) -> Option<i32> {
    let value = value.parse::<f64>().ok()?;
    (value.is_finite()
        && value.fract() == 0.0
        && value >= i32::MIN as f64
        && value <= i32::MAX as f64)
        .then_some(value as i32)
}

fn import_classic_settings_cfg(settings: &mut Settings, contents: &str) -> bool {
    let mut imported = false;
    let toggles = [
        &mut settings.fullscreen,
        &mut settings.graphics_high,
        &mut settings.down_to_run,
        &mut settings.controller_enabled,
    ];
    for (target, line) in toggles.into_iter().zip(contents.lines()) {
        if let Some(value) = classic_config_number(line.trim()) {
            *target = value != 0;
            imported = true;
        }
    }

    // Classic's scale is superseded by the port's adaptive viewport. Preserve
    // its audible volume curve: (2000 + 8000 * (level / 18)) / 10000.
    for (index, target) in [
        (5, &mut settings.music_volume),
        (6, &mut settings.effects_volume),
    ] {
        let level = config_line(contents, index)
            .and_then(|value| value.parse::<f32>().ok())
            .filter(|level| level.is_finite());
        if let Some(level) = level {
            let level = level.clamp(0.0, 17.0);
            *target = 0.2 + 0.8 * (level / 18.0);
            imported = true;
        }
    }
    imported
}

fn classic_key_binding(code: i32) -> Option<String> {
    let binding = match code {
        0 => return Some(String::new()),
        8 => "Backspace".to_owned(),
        9 => "Tab".to_owned(),
        13 => "Enter".to_owned(),
        16 => "ShiftLeft,ShiftRight".to_owned(),
        17 => "ControlLeft,ControlRight".to_owned(),
        18 => "AltLeft,AltRight".to_owned(),
        19 => "Pause".to_owned(),
        20 => "CapsLock".to_owned(),
        27 => "Escape".to_owned(),
        32 => "Space".to_owned(),
        33 => "PageUp".to_owned(),
        34 => "PageDown".to_owned(),
        35 => "End".to_owned(),
        36 => "Home".to_owned(),
        37 => "ArrowLeft".to_owned(),
        38 => "ArrowUp".to_owned(),
        39 => "ArrowRight".to_owned(),
        40 => "ArrowDown".to_owned(),
        44 => "PrintScreen".to_owned(),
        45 => "Insert".to_owned(),
        46 => "Delete".to_owned(),
        91 => "SuperLeft".to_owned(),
        92 => "SuperRight".to_owned(),
        93 => "ContextMenu".to_owned(),
        106 => "NumpadMultiply".to_owned(),
        107 => "NumpadAdd".to_owned(),
        109 => "NumpadSubtract".to_owned(),
        110 => "NumpadDecimal".to_owned(),
        111 => "NumpadDivide".to_owned(),
        144 => "NumLock".to_owned(),
        145 => "ScrollLock".to_owned(),
        186 => "Semicolon".to_owned(),
        187 => "Equal".to_owned(),
        188 => "Comma".to_owned(),
        189 => "Minus".to_owned(),
        190 => "Period".to_owned(),
        191 => "Slash".to_owned(),
        192 => "Backquote".to_owned(),
        219 => "BracketLeft".to_owned(),
        220 => "Backslash".to_owned(),
        221 => "BracketRight".to_owned(),
        222 => "Quote".to_owned(),
        226 => "IntlBackslash".to_owned(),
        48..=57 => format!("Digit{}", code - 48),
        65..=90 => format!("Key{}", char::from_u32(code as u32)?.to_ascii_uppercase()),
        96..=105 => format!("Numpad{}", code - 96),
        112..=135 => format!("F{}", code - 111),
        _ => return None,
    };
    Some(binding)
}

fn import_classic_keys_cfg(settings: &mut Settings, contents: &str) -> bool {
    import_classic_bindings(
        &mut settings.bindings,
        contents,
        crate::input::CLASSIC_KEY_ORDER,
        classic_key_binding,
    )
}

fn import_classic_gamepad_cfg(settings: &mut Settings, contents: &str) -> bool {
    import_classic_bindings(
        &mut settings.controller_bindings,
        contents,
        crate::controller::ACTIONS.map(|(action, _, _)| action),
        |code| classic_gamepad_binding(code).map(|binding| binding.name().into()),
    )
}

fn import_classic_bindings(
    bindings: &mut BTreeMap<String, String>,
    contents: &str,
    actions: impl IntoIterator<Item = &'static str>,
    parse_binding: impl Fn(i32) -> Option<String>,
) -> bool {
    let mut imported = false;
    for (action, line) in actions.into_iter().zip(contents.lines()) {
        let binding = classic_config_number(line.trim()).and_then(&parse_binding);
        if let Some(binding) = binding {
            bindings.insert(action.into(), binding);
            imported = true;
        }
    }
    imported
}

fn classic_gamepad_binding(value: i32) -> Option<crate::controller::Binding> {
    use crate::controller::{Binding, TriggerAxis};

    match value {
        0 => Some(Binding::Unbound),
        // Keep Classic's signed Z-axis bindings distinct from physical
        // buttons 7 and 8 when importing its controller configuration.
        -1 => Some(Binding::TriggerAxis(TriggerAxis::Left)),
        -2 => Some(Binding::TriggerAxis(TriggerAxis::Right)),
        1.. => crate::controller::ALL
            .get((value - 1) as usize)
            .copied()
            .map(Binding::Button),
        _ => None,
    }
}
