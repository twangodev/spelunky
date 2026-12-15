//! User-selected text import/export for native and browser hosts.

use std::collections::BTreeMap;
#[cfg(not(target_arch = "wasm32"))]
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

// Folder selection is a port convenience that reads many files at once. Keep
// its aggregate memory guard separate from single-level parsing, which follows
// Classic's unbounded line and declared-record reads.
#[cfg(any(test, target_arch = "wasm32"))]
const MAX_FOLDER_LEVEL_IMPORT_BATCH_BYTES: usize = 4 * 1024 * 1024;

#[cfg(any(test, target_arch = "wasm32"))]
fn add_folder_import_text_size(
    total: usize,
    text: &str,
    previously_imported: usize,
) -> Result<usize, String> {
    let total = total.saturating_add(text.len());
    if previously_imported > 0 && total > MAX_FOLDER_LEVEL_IMPORT_BATCH_BYTES {
        return Err("Folder import batch exceeds the 4 MiB port safety limit".into());
    }
    Ok(total)
}

/// Explicit user-requested export; native exports never overwrite an existing file.
pub fn export(name: &str, text: &str) -> Result<(), String> {
    let filename = export_name(name)?;
    let bytes = spelunky_core::level::encode_classic_level_bytes(text)
        .map_err(|error| format!("Cannot export {filename}: {error}"))?;
    #[cfg(target_arch = "wasm32")]
    {
        download_bytes(&filename, &bytes, "text/plain;charset=windows-1252")
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::io::Write;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&filename)
            .map_err(|error| {
                if error.kind() == ErrorKind::AlreadyExists {
                    format!("{filename} already exists; use N to choose another name")
                } else {
                    format!("Cannot export {filename}: {error}")
                }
            })?;
        file.write_all(&bytes)
            .map_err(|error| format!("Cannot write {filename}: {error}"))?;
        Ok(())
    }
}

/// Save the editor's active level back to the native `levels/` catalog. Classic
/// saves the selected level in place, while explicit Export remains a separate
/// create-only action in the working directory.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn save_native_level(name: &str, text: &str) -> Result<(), String> {
    save_native_level_to(Path::new("levels"), name, text)
}

#[cfg(not(target_arch = "wasm32"))]
fn save_native_level_to(directory: &Path, name: &str, text: &str) -> Result<(), String> {
    // Classic writes `string_lower(levelName) + ".lvl"` on every platform.
    let filename = relative_level_filename(&name.to_lowercase())?;
    let bytes = spelunky_core::level::encode_classic_level_bytes(text)?;
    let path = directory.join(filename);
    for parent in std::iter::once(directory).chain(path.parent()) {
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "Cannot create custom level directory {}: {error}",
                parent.display()
            )
        })?;
    }
    write_native_level_path(&path, &bytes)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn save_native_level_at_path(path: &Path, text: &str) -> Result<(), String> {
    let bytes = spelunky_core::level::encode_classic_level_bytes(text)?;
    write_native_level_path(path, &bytes)
}

#[cfg(not(target_arch = "wasm32"))]
fn write_native_level_path(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::write(path, bytes).map_err(|error| format!("Cannot save {}: {error}", path.display()))
}

/// Native shutdown and the Extended Stats screen both write Classic's stats.txt.
#[cfg(not(target_arch = "wasm32"))]
pub fn export_classic_stats_report(text: &str) -> Result<(), String> {
    fs::write("stats.txt", text).map_err(|error| format!("Cannot write stats.txt: {error}"))
}

/// Browser downloads require a user gesture on the Extended Stats screen.
#[cfg(target_arch = "wasm32")]
pub fn export_classic_stats_report(text: &str) -> Result<(), String> {
    download_bytes("stats.txt", text.as_bytes(), "text/plain;charset=utf-8")
}

/// Classic opens level paths with `string_lower(levelName) + ".lvl"`. Keep the
/// filename stem common to web/native and portable across their filesystems.
pub(crate) fn canonical_level_key(value: &str) -> String {
    let name = value.rsplit(['/', '\\']).next().unwrap_or(value);
    level_stem(name).unwrap_or(name).to_ascii_lowercase()
}

pub(crate) fn level_stem(name: &str) -> Option<&str> {
    let (stem, suffix) = name.split_at_checked(name.len().checked_sub(4)?)?;
    suffix.eq_ignore_ascii_case(".lvl").then_some(stem)
}

/// Canonicalize an authored relative link while preserving its directory.
/// Classic appends the target to `levels/`, so `sub/room` and `room` are
/// different destinations even though selector/import names are basenames.
pub(crate) fn canonical_level_path_key(value: &str) -> String {
    canonical_level_target_key(level_stem(value).unwrap_or(value))
}

/// Validate an editor/import path as a portable path below the levels root.
/// A filename without an extension receives `.lvl`, matching the editor.
pub(crate) fn relative_level_filename(value: &str) -> Result<String, String> {
    let mut path = safe_relative_path(value)?;
    match level_stem(path.rsplit('/').next().unwrap_or_default()) {
        Some("") => return Err("Enter a valid level filename".into()),
        Some(_) => {}
        None => path.push_str(".lvl"),
    }
    checked_level_filename(path)
}

/// Convert the editor's entered `levelName` into its save path. Classic always
/// appends `.lvl` when saving, even when the entered name already ends in that
/// suffix (`room.lvl` therefore saves as `room.lvl.lvl`).
pub(crate) fn editor_entered_level_filename(value: &str) -> Result<String, String> {
    checked_level_filename(format!("{}.lvl", safe_relative_path(value)?))
}

fn checked_level_filename(path: String) -> Result<String, String> {
    if path.rsplit('/').next().is_some_and(|name| name.len() > 255) {
        return Err("Use a level filename that fits the filesystem limit".into());
    }
    Ok(path)
}

/// Convert a directory-picker path to a safe catalog key. The picker returns
/// file paths relative to the selected levels directory, with `.lvl` included.
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) fn imported_level_key(value: &str) -> Result<String, String> {
    let path = safe_relative_path(value)?;
    let stem = level_stem(&path).ok_or("Only .lvl files can be imported")?;
    let key = canonical_level_target_key(stem);
    if key.is_empty() {
        return Err("The level path is empty".into());
    }
    Ok(key)
}

/// Remove the selected-directory prefix from `File.webkitRelativePath`.
/// Browsers include that directory's name as the first path component.
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) fn strip_selected_directory(value: &str) -> Result<&str, String> {
    value
        .split_once('/')
        .map(|(_, relative)| relative)
        .filter(|relative| !relative.is_empty())
        .ok_or_else(|| "Browser folder paths do not include the selected directory".into())
}

fn level_components(value: &str) -> impl Iterator<Item = &str> {
    value
        .split(['/', '\\'])
        .filter(|part| !matches!(*part, "" | "."))
}

fn safe_relative_path(value: &str) -> Result<String, String> {
    if value.starts_with(['/', '\\']) {
        return Err("Level paths must be relative to the levels folder".into());
    }
    if value.len() > 1024 || value.chars().any(char::is_control) {
        return Err("Use a valid relative level path".into());
    }

    let mut components = Vec::new();
    for component in level_components(value) {
        if component == ".." {
            components
                .pop()
                .ok_or("Level paths cannot escape the levels folder")?;
        } else if portable_level_component(component, 255) {
            components.push(component);
        } else {
            return Err("Use portable level path components".into());
        }
    }
    if components.is_empty() {
        return Err("Enter a valid level path".into());
    }
    Ok(components.join("/"))
}

fn shared_level_character(c: char) -> bool {
    c.is_ascii_alphanumeric() || " !@$%&().".contains(c)
}

fn portable_level_component(name: &str, limit: usize) -> bool {
    !matches!(name, "" | "." | "..")
        && name.len() <= limit
        && name
            .chars()
            .all(|c| shared_level_character(c) || matches!(c, '+' | '-' | '_'))
}

pub(crate) fn classic_level_text_character(character: char) -> Option<char> {
    let character = character.to_ascii_uppercase();
    (shared_level_character(character) || character == '?').then_some(character)
}

/// Normalize an authored link exactly as `string_lower(levelName)` does before
/// Classic appends `.lvl`. Unlike a filename key, this keeps any `.lvl` in the
/// target because `room.lvl` opens `room.lvl.lvl`.
pub(crate) fn canonical_level_target_key(value: &str) -> String {
    let mut components = Vec::new();
    for part in level_components(value) {
        if part == ".." && components.last().is_some_and(|&last| last != "..") {
            components.pop();
        } else {
            components.push(part);
        }
    }
    let mut key = components.join("/");
    key.make_ascii_lowercase();
    key
}

pub(crate) fn valid_level_target_path(value: &str) -> bool {
    if value.starts_with(['/', '\\']) || value.as_bytes().get(1) == Some(&b':') {
        return false;
    }
    let mut depth = 0usize;
    for part in level_components(value) {
        match part {
            ".." if depth == 0 => return false,
            ".." => depth -= 1,
            _ => depth += 1,
        }
    }
    true
}

#[derive(Clone, Copy)]
pub(crate) enum SavedLevelKeys {
    LegacyBasenames,
    RelativePaths,
    #[cfg(not(target_arch = "wasm32"))]
    NativeFilenames,
}

/// Prefer an exactly spelled key, otherwise keep the first alias in name order.
pub(crate) fn canonical_level_sources<T>(
    levels: BTreeMap<String, T>,
    keys: SavedLevelKeys,
) -> BTreeMap<String, T> {
    use SavedLevelKeys::*;
    let mut canonical = BTreeMap::new();
    for (name, source) in levels {
        // A saved key can name room.lvl.lvl. Only native files and legacy
        // imported paths still include the extension that should be stripped.
        let (key, spelling) = match keys {
            #[cfg(not(target_arch = "wasm32"))]
            NativeFilenames => (canonical_level_path_key(&name), name.strip_suffix(".lvl")),
            _ if !name.contains(['/', '\\']) => (name.to_ascii_lowercase(), Some(name.as_str())),
            LegacyBasenames => (canonical_level_key(&name), None),
            RelativePaths => {
                let Ok(mut path) = safe_relative_path(&name) else {
                    continue;
                };
                path.make_ascii_lowercase();
                (path, Some(name.as_str()))
            }
        };
        if key.is_empty() || (matches!(keys, LegacyBasenames) && key == ".lvl") {
            continue;
        }
        if spelling == Some(&key) {
            canonical.insert(key, source);
        } else {
            canonical.entry(key).or_insert(source);
        }
    }
    canonical
}

/// Read the Classic native `levels/**/*.lvl` catalog. Keep `!`-prefixed files:
/// Classic hides those from the selector but `scrLoadLevel` can still open
/// them as authored linked destinations. Web levels continue to come from
/// explicit user imports stored in the save data.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn index_native_level_directory(
    directory: &Path,
) -> Result<BTreeMap<String, PathBuf>, String> {
    let mut files = BTreeMap::new();
    collect_native_level_files(directory, directory, &mut files)?;
    Ok(canonical_level_sources(
        files,
        SavedLevelKeys::NativeFilenames,
    ))
}

/// Find one authored destination without walking unrelated directories.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn resolve_native_level_target(
    root: &Path,
    target: &str,
) -> Result<Option<PathBuf>, String> {
    if !valid_level_target_path(target) {
        return Err("Level paths must be relative to the levels folder".into());
    }
    let key = canonical_level_target_key(target);
    if key.is_empty() {
        return Ok(None);
    }
    let filename = format!("{key}.lvl");
    let mut components = filename.split('/').peekable();
    let mut candidates = vec![root.to_path_buf()];
    let mut deferred_error = None;
    while let Some(part) = components.next() {
        let is_file = components.peek().is_none();
        let mut matches = Vec::new();
        for directory in &candidates {
            let entries = match fs::read_dir(directory) {
                Ok(entries) => entries,
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(error) => {
                    deferred_error.get_or_insert_with(|| {
                        format!("Cannot list {}: {error}", directory.display())
                    });
                    continue;
                }
            };
            for entry in entries {
                let entry = entry
                    .map_err(|error| format!("Cannot list {}: {error}", directory.display()))?;
                if !entry
                    .file_name()
                    .to_string_lossy()
                    .eq_ignore_ascii_case(part)
                {
                    continue;
                }
                let kind = level_entry_type(&entry)?;
                if (is_file && kind.is_file()) || (!is_file && kind.is_dir()) {
                    matches.push(entry.path());
                }
            }
        }
        candidates = matches;
    }
    let exact = root.join(filename);
    if let Some(index) = candidates.iter().position(|path| *path == exact) {
        return Ok(Some(candidates.swap_remove(index)));
    }
    if let Some(error) = deferred_error {
        return Err(error);
    }
    Ok(candidates.into_iter().min())
}

#[cfg(not(target_arch = "wasm32"))]
fn level_entry_type(entry: &fs::DirEntry) -> Result<fs::FileType, String> {
    entry
        .file_type()
        .map_err(|error| format!("Cannot inspect {}: {error}", entry.path().display()))
}

#[cfg(not(target_arch = "wasm32"))]
fn collect_native_level_files(
    root: &Path,
    directory: &Path,
    files: &mut BTreeMap<String, PathBuf>,
) -> Result<(), String> {
    let list_error = |error| {
        format!(
            "Cannot list custom levels in {}: {error}",
            directory.display()
        )
    };
    let mut entries = match fs::read_dir(directory) {
        Ok(entries) => entries.collect::<Result<Vec<_>, _>>().map_err(list_error)?,
        Err(error) if directory == root && error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(list_error(error)),
    };
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        let kind = level_entry_type(&entry)?;
        if kind.is_dir() {
            collect_native_level_files(root, &path, files)?;
        } else if kind.is_file()
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case(std::ffi::OsStr::new("lvl")))
            && let Some(name) = path.strip_prefix(root).ok().and_then(Path::to_str)
        {
            files.insert(name.to_owned(), path);
        }
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn read_native_level_contents(path: &Path) -> Result<String, String> {
    let bytes =
        fs::read(path).map_err(|error| format!("Cannot read {}: {error}", path.display()))?;
    Ok(spelunky_core::level::decode_classic_level_file_bytes(&bytes).into_owned())
}

fn export_name(name: &str) -> Result<String, String> {
    let basename = name.rsplit(['/', '\\']).next().unwrap_or("");
    let stem = level_stem(basename).unwrap_or(basename);
    if !portable_level_component(stem, 100) {
        return Err(
            "Use a portable level name with letters, numbers, spaces, ! @ $ % & ( ) + . - or _"
                .into(),
        );
    }
    Ok(format!("{}.lvl", stem.to_ascii_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn native_target_resolver_matches_index_without_walking_unrelated_directories() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        std::fs::create_dir_all(root.join("sub")).unwrap();
        let case_sensitive = !root.join("Sub").exists();
        if case_sensitive {
            std::fs::create_dir(root.join("Sub")).unwrap();
            std::fs::write(root.join("Sub/Next.lvl"), "upper").unwrap();
        }
        std::fs::write(root.join("sub/next.lvl"), "lower").unwrap();
        std::fs::write(root.join("next.lvl"), "root").unwrap();
        std::fs::write(root.join("sub/next.lvl.lvl"), "double").unwrap();
        let catalog = index_native_level_directory(root).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let unrelated = root.join("unrelated");
            std::fs::create_dir(&unrelated).unwrap();
            std::fs::set_permissions(unrelated, std::fs::Permissions::from_mode(0o000)).unwrap();
        }
        let target = resolve_native_level_target(root, "SUB/NEXT")
            .unwrap()
            .unwrap();
        assert_eq!(target, catalog["sub/next"]);
        assert_eq!(target, root.join("sub/next.lvl"));
        assert_eq!(
            resolve_native_level_target(root, "sub/next.lvl").unwrap(),
            Some(root.join("sub/next.lvl.lvl"))
        );
        assert_eq!(
            resolve_native_level_target(root, "sub/../next").unwrap(),
            Some(root.join("next.lvl"))
        );
        assert!(resolve_native_level_target(root, "../next").is_err());
        assert!(resolve_native_level_target(root, "/next").is_err());
        std::fs::remove_file(root.join("sub/next.lvl")).unwrap();
        if case_sensitive {
            assert_eq!(
                resolve_native_level_target(root, "sub/next").unwrap(),
                Some(root.join("Sub/Next.lvl"))
            );
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.join("next.lvl"), root.join("sub/next.lvl")).unwrap();
            assert_eq!(
                resolve_native_level_target(root, "sub/next").unwrap(),
                case_sensitive.then(|| root.join("Sub/Next.lvl"))
            );
            std::os::unix::fs::symlink(root.join("sub"), root.join("link")).unwrap();
            assert_eq!(
                resolve_native_level_target(root, "link/next").unwrap(),
                None
            );
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(
                root.join("unrelated"),
                std::fs::Permissions::from_mode(0o700),
            )
            .unwrap();
        }
        temp.close().unwrap();
    }
    #[test]
    fn export_uses_classic_case_folding_and_one_portable_name_policy() {
        assert_eq!(export_name("../../Custom.LVL").unwrap(), "custom.lvl");
        assert_eq!(export_name("MY LEVEL").unwrap(), "my level.lvl");
        assert_eq!(export_name("N!GHT $%&().lvl").unwrap(), "n!ght $%&().lvl");
        assert_eq!(export_name("level+bonus.lvl").unwrap(), "level+bonus.lvl");
        assert_eq!(export_name("map_2.LVL").unwrap(), "map_2.lvl");
        for invalid in ["..", ".lvl", "bad:name", "hello🦇", "room?2", ""] {
            assert!(export_name(invalid).is_err());
        }
    }

    #[test]
    fn classic_level_keys_ignore_path_extension_and_case() {
        assert_eq!(canonical_level_key("/tmp/Example.LVL"), "example");
        assert_eq!(canonical_level_key("C:\\levels\\EXAMPLE.lvl"), "example");
        assert_eq!(canonical_level_key("map.lvl.lvl"), "map.lvl");
        assert_eq!(canonical_level_path_key("Sub\\Room.LVL"), "sub/room");
        assert_eq!(canonical_level_path_key("sub/../room.lvl"), "room");
        assert_eq!(canonical_level_path_key("map.lvl.lvl"), "map.lvl");
        assert_eq!(canonical_level_target_key("Sub\\Room.LVL"), "sub/room.lvl");
        assert_eq!(canonical_level_target_key("sub/../room"), "room");
    }

    #[test]
    fn editor_save_appends_lvl_even_when_entered_name_already_has_it() {
        assert_eq!(editor_entered_level_filename("room").unwrap(), "room.lvl");
        assert_eq!(
            editor_entered_level_filename("room.lvl").unwrap(),
            "room.lvl.lvl"
        );
        assert_eq!(
            editor_entered_level_filename("sub/room.lvl").unwrap(),
            "sub/room.lvl.lvl"
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn native_level_directory_keeps_linkable_and_double_extension_files() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let directory = root.join("levels");
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("RoomA.LVL"), "first").unwrap();
        std::fs::write(directory.join("second.lvl"), "second").unwrap();
        std::fs::write(directory.join("!hidden.lvl"), "hidden").unwrap();
        std::fs::write(directory.join("foo.lvl"), "ordinary foo").unwrap();
        std::fs::write(directory.join("foo.lvl.lvl"), "double extension foo").unwrap();
        std::fs::write(directory.join("notes.txt"), "not a level").unwrap();
        std::fs::create_dir(directory.join("nested.lvl")).unwrap();
        std::fs::create_dir(directory.join("sub")).unwrap();
        std::fs::write(directory.join("sub/Room.LVL"), "nested room").unwrap();

        let catalog = index_native_level_directory(&directory).unwrap();
        let expected = [
            ("!hidden", "!hidden.lvl", "hidden"),
            ("foo", "foo.lvl", "ordinary foo"),
            ("foo.lvl", "foo.lvl.lvl", "double extension foo"),
            ("rooma", "RoomA.LVL", "first"),
            ("second", "second.lvl", "second"),
            ("sub/room", "sub/Room.LVL", "nested room"),
        ];
        assert_eq!(catalog.len(), expected.len());
        for (key, filename, text) in expected {
            let path = &catalog[key];
            assert_eq!(*path, directory.join(filename));
            assert_eq!(read_native_level_contents(path).unwrap(), text);
        }
        assert!(
            index_native_level_directory(&root.join("missing"))
                .unwrap()
                .is_empty()
        );
        temp.close().unwrap();
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn native_level_index_enumerates_paths_without_loading_contents() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        std::fs::create_dir_all(root.join("nested")).unwrap();
        std::fs::write(root.join("room.lvl"), [0xff, 0xfe]).unwrap();
        std::fs::write(root.join("nested/next.lvl.lvl"), "linked").unwrap();
        std::fs::write(root.join("notes.txt"), "ignored").unwrap();

        let catalog = index_native_level_directory(root).unwrap();
        assert_eq!(
            catalog
                .keys()
                .cloned()
                .collect::<std::collections::BTreeSet<_>>(),
            std::collections::BTreeSet::from(["nested/next.lvl".into(), "room".into()])
        );
        assert_eq!(
            read_native_level_contents(catalog.get("room").unwrap()).unwrap(),
            "ÿþ"
        );
        temp.close().unwrap();
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn native_level_import_accepts_long_levels_and_large_trailing_data() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();

        let mut authored = spelunky_core::level::Level::default();
        authored.author = "é".repeat(400);
        authored.exit_targets.push("destination".into());
        authored.signs.push("message".into());
        let mut text = authored.to_text();
        text.push('\n');
        text.push_str(&"ignored".repeat(600_000));
        assert!(text.len() > 4 * 1024 * 1024);
        let path = root.join("large.lvl");
        std::fs::write(
            &path,
            spelunky_core::level::encode_classic_level_bytes(&text).unwrap(),
        )
        .unwrap();
        assert_eq!(read_native_level_contents(&path).unwrap(), text);
        assert_eq!(spelunky_core::level::Level::parse(&text).unwrap(), authored);

        temp.close().unwrap();
    }

    #[test]
    fn folder_batch_guard_does_not_limit_one_large_source_level() {
        let decoded = "x".repeat(MAX_FOLDER_LEVEL_IMPORT_BATCH_BYTES + 1);
        let single_level_total = add_folder_import_text_size(0, &decoded, 0).unwrap();
        assert!(single_level_total > MAX_FOLDER_LEVEL_IMPORT_BATCH_BYTES);
        assert_eq!(
            add_folder_import_text_size(single_level_total, "x", 1).unwrap_err(),
            "Folder import batch exceeds the 4 MiB port safety limit"
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn native_catalog_indexes_names_and_reports_read_errors_only_on_open() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        std::fs::write(root.join("valid.lvl"), "readable level").unwrap();
        std::fs::write(root.join("legacy.lvl"), [0xff, 0xfe]).unwrap();
        let unavailable = root.join("unavailable.lvl");
        std::fs::write(&unavailable, "canonical file").unwrap();
        let alias = root.join("UNAVAILABLE.LVL");
        if !alias.exists() {
            std::fs::write(alias, "older case alias").unwrap();
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&unavailable, std::fs::Permissions::from_mode(0o000)).unwrap();
        }
        let mut large_level = spelunky_core::level::Level::default().to_text();
        large_level.push('\n');
        large_level.push_str(&"ignored".repeat(600_000));
        std::fs::write(root.join("large.lvl"), large_level.as_bytes()).unwrap();
        let mut authored = spelunky_core::level::Level::default();
        authored.author = "CAFÉ".into();
        let mut windows_1252 = authored.to_text().into_bytes();
        let accented_e = "É".as_bytes();
        let offset = windows_1252
            .windows(accented_e.len())
            .position(|window| window == accented_e)
            .unwrap();
        windows_1252.splice(offset..offset + accented_e.len(), [0xc9]);
        std::fs::write(root.join("cafe.lvl"), windows_1252).unwrap();

        let catalog = index_native_level_directory(root).unwrap();
        assert_eq!(
            catalog.keys().map(String::as_str).collect::<Vec<_>>(),
            ["cafe", "large", "legacy", "unavailable", "valid"]
        );
        let authored_text = authored.to_text();
        for (key, text) in [
            ("cafe", authored_text.as_str()),
            ("legacy", "ÿþ"),
            ("large", large_level.as_str()),
            ("valid", "readable level"),
        ] {
            assert_eq!(read_native_level_contents(&catalog[key]).unwrap(), text);
        }

        let selected = &catalog["unavailable"];
        assert_eq!(*selected, unavailable);
        let error = match read_native_level_contents(selected) {
            Err(error) => error,
            Ok(_) => {
                // If this process can read the file anyway, remove it after indexing.
                std::fs::remove_file(&unavailable).unwrap();
                read_native_level_contents(selected).unwrap_err()
            }
        };
        assert!(error.starts_with(&format!("Cannot read {}:", unavailable.display())));
        temp.close().unwrap();
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn native_editor_save_replaces_catalog_file_and_keeps_double_extension_key() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let directory = root.join("levels");
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("room.lvl"), "old room").unwrap();

        save_native_level_to(&directory, "room.lvl", "edited room").unwrap();
        save_native_level_to(&directory, "bonus.lvl.lvl", "double extension").unwrap();
        save_native_level_to(&directory, "Sub/Room.LVL", "nested room").unwrap();
        save_native_level_to(&directory, "MiXeD.LvL", "lowercase filename").unwrap();
        save_native_level_to(&directory, "level+bonus.lvl", "plus room").unwrap();

        let mut accented = spelunky_core::level::Level::default();
        accented.author = "CAFÉ".into();
        let accented_text = accented.to_text();
        save_native_level_to(&directory, "cafe.lvl", &accented_text).unwrap();
        assert_eq!(
            std::fs::read(directory.join("cafe.lvl")).unwrap(),
            spelunky_core::level::encode_classic_level_bytes(&accented_text).unwrap()
        );

        let mut ambiguous = spelunky_core::level::Level::default();
        ambiguous.author = "MÃ©".into();
        let ambiguous_text = ambiguous.to_text();
        save_native_level_to(&directory, "ambiguous.lvl", &ambiguous_text).unwrap();
        let ambiguous_bytes = std::fs::read(directory.join("ambiguous.lvl")).unwrap();
        assert!(ambiguous_bytes.ends_with(b"00"));
        assert!(!ambiguous_bytes.ends_with(b"\n#SPelunky-Rust-Encoding=Windows-1252"));
        assert_eq!(
            spelunky_core::level::Level::parse(&spelunky_core::level::decode_classic_text_bytes(
                &ambiguous_bytes
            ))
            .unwrap(),
            ambiguous
        );

        assert!(directory.join("sub/room.lvl").is_file());
        assert!(directory.join("level+bonus.lvl").is_file());

        let catalog = index_native_level_directory(&directory).unwrap();
        assert_eq!(catalog["mixed"], directory.join("mixed.lvl"));
        let expected = [
            ("ambiguous", ambiguous_text.as_str()),
            ("bonus.lvl", "double extension"),
            ("cafe", accented_text.as_str()),
            ("level+bonus", "plus room"),
            ("mixed", "lowercase filename"),
            ("room", "edited room"),
            ("sub/room", "nested room"),
        ];
        assert_eq!(catalog.len(), expected.len());
        for (key, text) in expected {
            assert_eq!(read_native_level_contents(&catalog[key]).unwrap(), text);
        }
        temp.close().unwrap();
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn native_editor_save_updates_selected_mixed_case_path_without_duplicate() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let original = root.join("RoomA.LVL");
        std::fs::write(&original, "old room").unwrap();

        let catalog = index_native_level_directory(root).unwrap();
        let key = canonical_level_path_key("RoomA.LVL");
        let selected = catalog.get(&key).unwrap();
        save_native_level_at_path(selected, "edited room").unwrap();

        assert_eq!(std::fs::read_to_string(&original).unwrap(), "edited room");
        let catalog = index_native_level_directory(root).unwrap();
        assert_eq!(catalog.len(), 1);
        assert_eq!(catalog[&key], original);
        temp.close().unwrap();
    }

    #[test]
    fn prior_custom_level_aliases_collapse_to_the_classic_filename_key() {
        let levels = BTreeMap::<String, String>::from([
            ("Rooms/Example.LVL".into(), "path variant".into()),
            ("EXAMPLE".into(), "case variant".into()),
            ("example".into(), "canonical file".into()),
            ("!Hidden".into(), "hidden".into()),
            ("double.lvl".into(), "double extension".into()),
            (".lvl".into(), "empty name".into()),
        ]);
        let canonical = canonical_level_sources(levels, SavedLevelKeys::LegacyBasenames);
        assert_eq!(canonical.len(), 3);
        assert_eq!(canonical["example"], "canonical file");
        assert_eq!(canonical["!hidden"], "hidden");
        assert_eq!(canonical["double.lvl"], "double extension");
    }

    #[test]
    fn directory_import_preserves_relative_level_paths_and_rejects_escapes() {
        assert_eq!(
            strip_selected_directory("levels/start.lvl").unwrap(),
            "start.lvl"
        );
        assert_eq!(
            strip_selected_directory("levels/sub/next.lvl").unwrap(),
            "sub/next.lvl"
        );
        assert!(strip_selected_directory("start.lvl").is_err());
        assert_eq!(imported_level_key("Start.LVL").unwrap(), "start");
        assert_eq!(imported_level_key(".lvl.lvl").unwrap(), ".lvl");
        assert!(imported_level_key(".lvl").is_err());
        assert_eq!(imported_level_key("Sub\\Next.LVL").unwrap(), "sub/next");
        assert_eq!(imported_level_key("sub/../Next.LVL").unwrap(), "next");
        for unsafe_path in [
            "../outside.lvl",
            "sub/../../outside.lvl",
            "/outside.lvl",
            "C:\\outside.lvl",
        ] {
            assert!(imported_level_key(unsafe_path).is_err(), "{unsafe_path}");
        }
        assert!(imported_level_key("sub/notes.txt").is_err());
    }

    #[test]
    fn v2_level_source_normalization_preserves_safe_nested_paths() {
        let levels = BTreeMap::<String, String>::from([
            ("Sub\\Room".into(), "nested".into()),
            ("ROOM".into(), "root".into()),
            (".lvl".into(), "double extension root".into()),
            ("../escape".into(), "unsafe".into()),
        ]);
        assert_eq!(
            canonical_level_sources(levels, SavedLevelKeys::RelativePaths),
            std::collections::BTreeMap::from([
                (".lvl".into(), "double extension root".into()),
                ("room".into(), "root".into()),
                ("sub/room".into(), "nested".into()),
            ])
        );
    }

    #[test]
    fn editor_level_filename_keeps_safe_nested_paths() {
        assert_eq!(
            relative_level_filename("Sub/Room"),
            Ok("Sub/Room.lvl".into())
        );
        assert_eq!(
            relative_level_filename(r"sub\room.lvl"),
            Ok("sub/room.lvl".into())
        );
        assert_eq!(
            relative_level_filename("level+bonus.lvl"),
            Ok("level+bonus.lvl".into())
        );
        assert!(relative_level_filename("../room").is_err());
        assert!(relative_level_filename("C:\\room").is_err());
        assert!(relative_level_filename("/tmp/room").is_err());
        let long_name = "x".repeat(101);
        assert_eq!(
            relative_level_filename(&long_name),
            Ok(format!("{long_name}.lvl"))
        );
        let at_limit = format!("{}.lvl", "x".repeat(251));
        assert_eq!(relative_level_filename(&at_limit), Ok(at_limit));
        assert!(relative_level_filename(&"x".repeat(252)).is_err());
    }
}

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(module = "/src/browser.js")]
extern "C" {
    #[wasm_bindgen(catch, js_name = chooseFiles)]
    async fn choose_files(accept: &str, folder: bool) -> Result<web_sys::FileList, JsValue>;
    #[wasm_bindgen(catch, js_name = downloadFile)]
    fn download_file(name: &str, bytes: &[u8], mime_type: &str) -> Result<(), JsValue>;
}

#[derive(Clone, Copy)]
pub(crate) enum Picker {
    Level,
    Folder,
    Stats,
}

#[cfg(target_arch = "wasm32")]
pub(crate) enum Import {
    Level(String, String),
    Folder(Vec<(String, String)>),
    Stats(String),
}

#[cfg(target_arch = "wasm32")]
impl Picker {
    pub(crate) async fn read(self) -> Result<Import, String> {
        let accept = match self {
            Self::Stats => ".txt,text/plain",
            Self::Level | Self::Folder => ".lvl,text/plain",
        };
        let files = choose_files(accept, matches!(self, Self::Folder))
            .await
            .map_err(|error| error.as_string().unwrap_or_else(|| format!("{error:?}")))?;
        if matches!(self, Self::Folder) {
            return read_browser_directory(files).await.map(Import::Folder);
        }
        let file = files.get(0).ok_or("No file selected")?;
        if matches!(self, Self::Stats) && file.size() > (1024 * 1024) as f64 {
            return Err("Stats report exceeds the 1024 KiB import limit".into());
        }
        let name = file.name();
        let text = read_browser_text_file(file).await?;
        Ok(if matches!(self, Self::Stats) {
            Import::Stats(text)
        } else {
            Import::Level(name, text)
        })
    }
}

#[cfg(target_arch = "wasm32")]
async fn read_browser_directory(files: web_sys::FileList) -> Result<Vec<(String, String)>, String> {
    let mut imported = Vec::new();
    let mut total = 0;
    for index in 0..files.length() {
        let Some(file) = files.get(index) else {
            continue;
        };
        let relative_path = js_sys::Reflect::get(file.as_ref(), &"webkitRelativePath".into())
            .ok()
            .and_then(|value| value.as_string())
            .filter(|path| !path.is_empty())
            .ok_or("Browser did not provide a folder-relative file path")?;
        let name = strip_selected_directory(&relative_path)?;
        if level_stem(name).is_none() {
            continue;
        }
        let text = read_browser_text_file(file).await?;
        total = add_folder_import_text_size(total, &text, imported.len())?;
        imported.push((name.to_owned(), text));
    }
    if imported.is_empty() {
        return Err("No .lvl files found in the selected folder".into());
    }
    Ok(imported)
}

#[cfg(target_arch = "wasm32")]
async fn read_browser_text_file(file: web_sys::File) -> Result<String, String> {
    let buffer = wasm_bindgen_futures::JsFuture::from(file.array_buffer())
        .await
        .map_err(|error| format!("Cannot read {}: {error:?}", file.name()))?;
    let bytes = js_sys::Uint8Array::new(&buffer).to_vec();
    Ok(spelunky_core::level::decode_classic_level_file_bytes(&bytes).into_owned())
}

#[cfg(target_arch = "wasm32")]
fn download_bytes(name: &str, bytes: &[u8], mime_type: &str) -> Result<(), String> {
    download_file(name, bytes, mime_type)
        .map_err(|error| format!("Cannot create download: {error:?}"))
}
