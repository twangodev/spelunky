//! Native save locations and atomic file replacement.

use std::path::{Path, PathBuf};

pub(super) fn profile_path() -> Result<PathBuf, String> {
    let platform = if cfg!(target_os = "windows") {
        NativePlatform::Windows
    } else if cfg!(target_os = "macos") {
        NativePlatform::MacOs
    } else {
        NativePlatform::Unix
    };
    let directory =
        native_data_directory(platform, |name| std::env::var_os(name).map(PathBuf::from))?;
    Ok(directory.join("spelunky-rust/save.json"))
}

#[derive(Clone, Copy)]
pub(super) enum NativePlatform {
    Windows,
    MacOs,
    Unix,
}

pub(super) fn native_data_directory(
    platform: NativePlatform,
    lookup: impl Fn(&str) -> Option<PathBuf>,
) -> Result<PathBuf, String> {
    let locations: &[(&str, &[&str])] = match platform {
        NativePlatform::Windows => &[
            ("APPDATA", &[]),
            ("LOCALAPPDATA", &[]),
            ("USERPROFILE", &["AppData", "Roaming"]),
            ("HOME", &[".local/share"]),
        ],
        NativePlatform::MacOs => &[("HOME", &["Library", "Application Support"])],
        NativePlatform::Unix => &[("XDG_DATA_HOME", &[]), ("HOME", &[".local/share"])],
    };
    for &(name, suffix) in locations {
        let Some(mut path) = lookup(name).filter(|path| !path.as_os_str().is_empty()) else {
            continue;
        };
        if !path.is_absolute() {
            return Err(format!("{name} must be an absolute path"));
        }
        path.extend(suffix);
        return Ok(path);
    }
    Err(match platform {
        NativePlatform::Windows => "No Windows user data directory available for save data",
        _ => "No home directory available for save data",
    }
    .into())
}

/// Before this host used OS-specific user data directories it wrote to
/// `XDG_CONFIG_HOME` or `$HOME/.local/share`. Read that location only when the
/// new path is absent, then the next normal save migrates it atomically.
pub(super) fn legacy_profile_path() -> Result<PathBuf, String> {
    if let Some(config) = std::env::var_os("XDG_CONFIG_HOME").filter(|path| !path.is_empty()) {
        let path = PathBuf::from(config);
        if !path.is_absolute() {
            return Err("XDG_CONFIG_HOME must be an absolute path".into());
        }
        Ok(path.join("spelunky-rust/save.json"))
    } else {
        let home = std::env::var_os("HOME")
            .filter(|path| !path.is_empty())
            .ok_or("No home directory available for save data")?;
        Ok(PathBuf::from(home).join(".local/share/spelunky-rust/save.json"))
    }
}

pub(super) fn read_optional_file(path: &Path) -> std::io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(contents) => Ok(Some(contents)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub(super) fn read_native_save(
    primary: &Path,
    legacy: Option<&Path>,
) -> Result<Option<String>, String> {
    let read_save =
        |path| read_optional_file(path).map_err(|error| format!("Cannot read save data: {error}"));
    match (read_save(primary)?, legacy.filter(|path| *path != primary)) {
        (None, Some(path)) => read_save(path),
        (data, _) => Ok(data),
    }
}

pub(super) fn read() -> Result<Option<String>, String> {
    let primary = profile_path()?;
    let legacy = legacy_profile_path().ok();
    read_native_save(&primary, legacy.as_deref())
}

pub(super) fn write(json: &str) -> Result<(), String> {
    use std::io::Write;
    let path = profile_path()?;
    let directory = path.parent().ok_or("Invalid save path")?;
    std::fs::create_dir_all(directory)
        .map_err(|error| format!("Cannot create save directory: {error}"))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|error| format!("Cannot timestamp save: {error}"))?
        .as_nanos();
    let temporary = directory.join(format!(".save-{}-{stamp}.tmp", std::process::id()));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|error| format!("Cannot create temporary save: {error}"))?;
    let result = (|| {
        file.write_all(json.as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temporary, &path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result.map_err(|error| format!("Cannot save data: {error}"))
}
