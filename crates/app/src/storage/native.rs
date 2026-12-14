//! Native save locations and atomic file replacement.

use std::path::{Path, PathBuf};

#[derive(Clone, Copy)]
pub(super) enum ProfileLayout {
    Windows,
    MacOs,
    Unix,
    /// Read the pre-migration save only if the current save is absent.
    /// Unlike current layouts, its HOME fallback accepted relative paths.
    Legacy,
}

impl ProfileLayout {
    pub(super) const CURRENT: Self = if cfg!(target_os = "windows") {
        Self::Windows
    } else if cfg!(target_os = "macos") {
        Self::MacOs
    } else {
        Self::Unix
    };

    pub(super) fn directory(self) -> Result<PathBuf, String> {
        let data = self.data_directory(|name| std::env::var_os(name).map(PathBuf::from))?;
        Ok(data.join("spelunky-rust"))
    }

    fn save_path(self) -> Result<PathBuf, String> {
        Ok(self.directory()?.join("save.json"))
    }

    pub(super) fn data_directory(
        self,
        lookup: impl Fn(&str) -> Option<PathBuf>,
    ) -> Result<PathBuf, String> {
        let locations: &[(&str, &[&str])] = match self {
            Self::Windows => &[
                ("APPDATA", &[]),
                ("LOCALAPPDATA", &[]),
                ("USERPROFILE", &["AppData", "Roaming"]),
                ("HOME", &[".local/share"]),
            ],
            Self::MacOs => &[("HOME", &["Library", "Application Support"])],
            Self::Unix => &[("XDG_DATA_HOME", &[]), ("HOME", &[".local/share"])],
            Self::Legacy => &[("XDG_CONFIG_HOME", &[]), ("HOME", &[".local/share"])],
        };
        for &(name, suffix) in locations {
            let Some(mut path) = lookup(name).filter(|path| !path.as_os_str().is_empty()) else {
                continue;
            };
            if !path.is_absolute() && !matches!((self, name), (Self::Legacy, "HOME")) {
                return Err(format!("{name} must be an absolute path"));
            }
            path.extend(suffix);
            return Ok(path);
        }
        Err(match self {
            Self::Windows => "No Windows user data directory available for save data",
            _ => "No home directory available for save data",
        }
        .into())
    }
}

pub(super) fn read_first_file(
    paths: impl IntoIterator<Item = impl AsRef<Path>>,
) -> std::io::Result<Option<String>> {
    for path in paths {
        match std::fs::read_to_string(path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            result => return result.map(Some),
        }
    }
    Ok(None)
}

pub(super) fn read_native_save(
    primary: &Path,
    legacy: Option<&Path>,
) -> Result<Option<String>, String> {
    let paths = std::iter::once(primary).chain(legacy.filter(|path| *path != primary));
    read_first_file(paths).map_err(|error| format!("Cannot read save data: {error}"))
}

pub(super) fn read() -> Result<Option<String>, String> {
    let primary = ProfileLayout::CURRENT.save_path()?;
    let legacy = ProfileLayout::Legacy.save_path().ok();
    read_native_save(&primary, legacy.as_deref())
}

pub(super) fn write(json: &str) -> Result<(), String> {
    use std::io::Write;
    let path = ProfileLayout::CURRENT.save_path()?;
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
