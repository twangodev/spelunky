//! Platform-independent level editing, with reversible tile and metadata edits.
use crate::{
    level::{LEVEL_HEIGHT, LEVEL_WIDTH, Level},
    model::World,
};

pub mod preview;
use crate::Vec2;
use preview::{PreviewContext, PreviewRoom};

/// Original palette groups. Eraser is `0` and is a port convenience.
pub const BLOCK_PALETTE: &str = "@XI1LPB&rjk2wvt|x)q3di4l";
pub const ENEMY_PALETTE: &str = "bnsSKh!fFzAMmp{aUEyYHT";
pub const TRAP_PALETTE: &str = "^<>][_+";
pub const ITEM_PALETTE: &str = "$*#O5678cCD.:uR`o/~V}-=W%Gg?(\\J";

/// Completed shortcut stages control which source editor palette entries are
/// available. Later stages imply their earlier prerequisites.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorPaletteProgress {
    pub shortcut_5: bool,
    pub shortcut_9: bool,
    pub shortcut_13: bool,
}

impl EditorPaletteProgress {
    pub const fn all_unlocked() -> Self {
        Self {
            shortcut_5: true,
            shortcut_9: true,
            shortcut_13: true,
        }
    }

    pub const fn from_shortcuts(shortcut_5: bool, shortcut_9: bool, shortcut_13: bool) -> Self {
        Self {
            shortcut_5: shortcut_5 || shortcut_9 || shortcut_13,
            shortcut_9: shortcut_9 || shortcut_13,
            shortcut_13,
        }
    }

    fn palette(self) -> Vec<char> {
        let (blocks, enemies, traps) = if self.shortcut_13 {
            (23, 21, 6)
        } else if self.shortcut_9 {
            (21, 19, 5)
        } else if self.shortcut_5 {
            (18, 14, 4)
        } else {
            (10, 6, 2)
        };
        let mut palette = vec!['0'];
        palette.extend(BLOCK_PALETTE.chars().take(blocks + 1));
        palette.extend(ENEMY_PALETTE.chars().take(enemies + 1));
        palette.extend(TRAP_PALETTE.chars().take(traps + 1));
        palette.extend(ITEM_PALETTE.chars());
        palette
    }
}

#[derive(Debug, Clone)]
pub struct EditorState {
    pub level: Level,
    pub selected_tile: char,
    pub palette: Vec<char>,
    pub previews: PreviewRoom,
    document_name: String,
    raw_starting_inventory: [String; 3],
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
}

#[derive(Debug, Clone)]
struct Snapshot {
    level: Level,
    previews: PreviewRoom,
    document_name: String,
    raw_starting_inventory: [String; 3],
}

impl Default for EditorState {
    fn default() -> Self {
        Self::new(Level::default())
    }
}

impl EditorState {
    pub fn new(level: Level) -> Self {
        Self::with_context(level, PreviewContext::default())
    }

    pub fn with_context(level: Level, context: PreviewContext) -> Self {
        Self::with_source_rng(level, context, crate::Rng::new_canonical(0))
    }
    pub fn with_source_rng(level: Level, context: PreviewContext, rng: crate::Rng) -> Self {
        let previews = build_previews(&level, context, rng);
        let palette_progress = EditorPaletteProgress::all_unlocked();
        let raw_starting_inventory = [
            level.starting_life.to_string(),
            level.starting_bombs.to_string(),
            level.starting_ropes.to_string(),
        ];
        Self {
            level,
            selected_tile: '@',
            palette: palette_progress.palette(),
            previews,
            document_name: "custom.lvl".into(),
            raw_starting_inventory,
            undo: vec![],
            redo: vec![],
        }
    }

    /// Set the source strings when loading a document. Use
    /// `replace_level_and_raw_starting_inventory` for undoable edits.
    pub fn set_raw_starting_inventory(&mut self, inventory: [String; 3]) {
        self.raw_starting_inventory = inventory;
    }

    pub fn raw_starting_inventory(&self) -> &[String; 3] {
        &self.raw_starting_inventory
    }

    pub fn document_name(&self) -> &str {
        &self.document_name
    }

    /// Set a filename as part of editor history.
    pub fn rename_document(&mut self, name: String) {
        self.commit_snapshot(Snapshot {
            level: self.level.clone(),
            previews: self.previews.clone(),
            document_name: name,
            raw_starting_inventory: self.raw_starting_inventory.clone(),
        });
    }

    /// Initialize the filename while loading or recreating a document.
    pub fn set_document_name_for_load(&mut self, name: String) {
        self.document_name = name;
        self.undo.clear();
        self.redo.clear();
    }

    pub fn set_palette_progress(&mut self, progress: EditorPaletteProgress) {
        self.palette = progress.palette();
        if !self.palette.contains(&self.selected_tile) {
            self.selected_tile = self
                .palette
                .iter()
                .copied()
                .find(|&tile| tile != '0')
                .unwrap_or('0');
        }
    }

    pub fn select(&mut self, tile: char) -> Result<(), String> {
        if !self.palette.contains(&tile) {
            return Err("Tile is not in the Classic palette".into());
        }
        self.selected_tile = tile;
        Ok(())
    }

    pub fn set_tile(&mut self, x: usize, y: usize, tile: char) -> Result<(), String> {
        self.edit_tile(x, y, tile, false)
    }

    fn edit_tile(&mut self, x: usize, y: usize, tile: char, fresh: bool) -> Result<(), String> {
        let mut next = self.level.clone();
        next.set_tile(x, y, tile)?;
        // Keep door/sign records attached to their cells when row-major order changes.
        let previous = self.level.get_tile(x, y).and_then(RecordKind::for_tile);
        let record = RecordKind::for_tile(tile);
        if previous != record {
            for kind in previous.into_iter().chain(record) {
                kind.remap(&self.level, &mut next);
            }
        }
        let mut previews = self.previews.clone();
        let preview = previews.create_tile(tile, x, y);
        if let Some(kind) = record
            && let Some(index) = kind.index(&next, x, y)
        {
            if fresh {
                // scrCreateTile creates a new door/sign, whose Create clears its text.
                kind.record_mut(&mut next, index).clear();
            } else if let Some(id) = preview {
                previews.instance_mut(id).unwrap().text = kind.text(&next, index).to_owned();
            }
        }
        self.commit(next, previews, self.raw_starting_inventory.clone());
        Ok(())
    }

    pub fn paint(&mut self, x: usize, y: usize) -> Result<(), String> {
        self.edit_tile(x, y, self.selected_tile, true)
    }
    pub fn erase(&mut self, x: usize, y: usize) -> Result<(), String> {
        let mut next = self.level.clone();
        next.set_tile(x, y, '0')?;
        for kind in [RecordKind::Door, RecordKind::Sign] {
            kind.remap(&self.level, &mut next);
        }
        let mut previews = self.previews.clone();
        previews.erase(x, y);
        self.commit(next, previews, self.raw_starting_inventory.clone());
        Ok(())
    }

    pub fn set_exit_target(&mut self, x: usize, y: usize, target: String) -> Result<(), String> {
        self.set_record_text(RecordKind::Door, x, y, target)
    }

    pub fn set_sign(&mut self, x: usize, y: usize, message: String) -> Result<(), String> {
        self.set_record_text(RecordKind::Sign, x, y, message)
    }

    fn set_record_text(
        &mut self,
        kind: RecordKind,
        x: usize,
        y: usize,
        text: String,
    ) -> Result<(), String> {
        let (multiline, wrong_tile) = match kind {
            RecordKind::Door => (
                "Door target must be a single line",
                "Cell is not an entrance or exit",
            ),
            RecordKind::Sign => ("Sign message must be a single line", "Cell is not a sign"),
        };
        if text.contains(['\r', '\n']) {
            return Err(multiline.into());
        }
        let index = kind.index(&self.level, x, y).ok_or(wrong_tile)?;
        if kind.text(&self.level, index) == text {
            return Ok(());
        }
        let mut next = self.level.clone();
        *kind.record_mut(&mut next, index) = text.clone();
        let mut previews = self.previews.clone();
        if let Some(id) = kind.preview_at(&previews, x, y) {
            previews.instance_mut(id).unwrap().text = text;
        }
        self.commit(next, previews, self.raw_starting_inventory.clone());
        Ok(())
    }

    /// Metadata changes preserve live previews; explicit grid replacement rebuilds
    /// the authored room. Painting and erasing use their distinct source queries.
    pub fn replace_level(&mut self, next: Level) {
        let raw_starting_inventory = self.raw_starting_inventory.clone();
        self.replace_level_and_raw_starting_inventory(next, raw_starting_inventory);
    }

    /// Replace a document and its original inventory strings as one undoable edit.
    pub fn replace_level_and_raw_starting_inventory(
        &mut self,
        next: Level,
        raw_starting_inventory: [String; 3],
    ) {
        let previews = if next.tiles == self.level.tiles {
            self.previews.clone()
        } else {
            build_previews(&next, self.previews.context, self.previews.rng.clone())
        };
        self.commit(next, previews, raw_starting_inventory);
    }
    fn replace_snapshot(&mut self, next: Snapshot) -> Snapshot {
        Snapshot {
            level: std::mem::replace(&mut self.level, next.level),
            previews: std::mem::replace(&mut self.previews, next.previews),
            document_name: std::mem::replace(&mut self.document_name, next.document_name),
            raw_starting_inventory: std::mem::replace(
                &mut self.raw_starting_inventory,
                next.raw_starting_inventory,
            ),
        }
    }
    fn commit(&mut self, next: Level, previews: PreviewRoom, raw_starting_inventory: [String; 3]) {
        self.commit_snapshot(Snapshot {
            level: next,
            previews,
            document_name: self.document_name.clone(),
            raw_starting_inventory,
        });
    }
    fn commit_snapshot(&mut self, next: Snapshot) {
        if next.level == self.level
            && next.previews == self.previews
            && next.raw_starting_inventory == self.raw_starting_inventory
            && next.document_name == self.document_name
        {
            return;
        }
        let previous = self.replace_snapshot(next);
        self.undo.push(previous);
        if self.undo.len() > 256 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
    pub fn set_preview_text(&mut self, id: u64, text: String) -> Result<(), String> {
        if text.contains(['\r', '\n']) {
            return Err("Text must be a single line".into());
        }
        let instance = self
            .previews
            .instance(id)
            .ok_or("Preview no longer exists")?;
        let kind = if instance.is_door() {
            RecordKind::Door
        } else if instance.is_sign() {
            RecordKind::Sign
        } else {
            return Err("Preview is not a sign or door".into());
        };
        let (x, y) = instance.cell();
        let mut next = self.level.clone();
        if let Some(index) = kind.index(&next, x, y) {
            *kind.record_mut(&mut next, index) = text.clone();
        }
        let mut previews = self.previews.clone();
        previews.instance_mut(id).unwrap().text = text;
        self.commit(next, previews, self.raw_starting_inventory.clone());
        Ok(())
    }
    /// Classic writes text only for door and sign cells with a surviving preview.
    pub fn document(&self) -> Level {
        let mut next = self.level.clone();
        next.exit_targets = Vec::new();
        next.signs = Vec::new();
        for y in 0..LEVEL_HEIGHT {
            for x in 0..LEVEL_WIDTH {
                let Some(kind) = self.level.get_tile(x, y).and_then(RecordKind::for_tile) else {
                    continue;
                };
                if let Some(id) = kind.preview_at(&self.previews, x, y)
                    && let Some(instance) = self.previews.instance(id)
                {
                    kind.records_mut(&mut next).push(instance.text.clone());
                }
            }
        }
        next
    }
    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.undo.pop() else {
            return false;
        };
        let next = self.replace_snapshot(previous);
        self.redo.push(next);
        true
    }
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        let previous = self.replace_snapshot(next);
        self.undo.push(previous);
        true
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn test_play(&self) -> World {
        self.document().to_world()
    }
}

fn anchor(x: usize, y: usize) -> Vec2 {
    Vec2::new(16.0 + x as f64 * 16.0, 16.0 + y as f64 * 16.0)
}
fn build_previews(level: &Level, context: PreviewContext, rng: crate::Rng) -> PreviewRoom {
    let mut previews = PreviewRoom::with_rng(context, rng);
    let mut door_index = 0;
    let mut sign_index = 0;
    // The source creates every cell, including zero: a later empty cell may
    // remove an earlier overlapping preview while its saved anchor remains.
    for y in 0..LEVEL_HEIGHT {
        for x in 0..LEVEL_WIDTH {
            let tile = level.get_tile(x, y).unwrap_or('0');
            previews.create_tile(tile, x, y);
            let (family, records, index) = match tile {
                '@' => ("oEntrance", &level.exit_targets, &mut door_index),
                'X' => ("oExit", &level.exit_targets, &mut door_index),
                'I' => ("oMsgSign", &level.signs, &mut sign_index),
                _ => continue,
            };
            if !records.is_empty() {
                if let Some(id) = previews.at_point(anchor(x, y), family) {
                    // Retain the port's final-record fallback for malformed
                    // short lists; valid original files never need this adapter.
                    previews.instance_mut(id).unwrap().text = records
                        .get(*index)
                        .or_else(|| records.last())
                        .cloned()
                        .unwrap();
                    *index += 1;
                }
            }
        }
    }
    previews.finish_source_frame();
    previews
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RecordKind {
    Door,
    Sign,
}

impl RecordKind {
    fn for_tile(tile: char) -> Option<Self> {
        match tile {
            '@' | 'X' => Some(Self::Door),
            'I' => Some(Self::Sign),
            _ => None,
        }
    }

    fn matches(self, tile: char) -> bool {
        Self::for_tile(tile) == Some(self)
    }

    fn records(self, level: &Level) -> &[String] {
        match self {
            Self::Door => &level.exit_targets,
            Self::Sign => &level.signs,
        }
    }

    fn records_mut(self, level: &mut Level) -> &mut Vec<String> {
        match self {
            Self::Door => &mut level.exit_targets,
            Self::Sign => &mut level.signs,
        }
    }

    fn text(self, level: &Level, index: usize) -> &str {
        match self {
            Self::Door => level.exit_target(index),
            Self::Sign => level.sign_message(index),
        }
    }

    fn index(self, level: &Level, x: usize, y: usize) -> Option<usize> {
        self.matches(level.get_tile(x, y)?).then(|| {
            let cell = y * LEVEL_WIDTH + x;
            level.tiles[..cell]
                .iter()
                .filter(|&&tile| self.matches(tile))
                .count()
        })
    }

    fn record_mut(self, level: &mut Level, index: usize) -> &mut String {
        let cell_count = level
            .tiles
            .iter()
            .take(LEVEL_WIDTH * LEVEL_HEIGHT)
            .filter(|&&tile| self.matches(tile))
            .count();
        let records = self.records_mut(level);
        if records.len() < cell_count {
            records.resize(cell_count, records.last().cloned().unwrap_or_default());
        }
        &mut records[index]
    }

    fn preview_at(self, previews: &PreviewRoom, x: usize, y: usize) -> Option<u64> {
        let point = anchor(x, y);
        match self {
            Self::Door => previews
                .at_point(point, "oExit")
                .or_else(|| previews.at_point(point, "oEntrance")),
            Self::Sign => previews.at_point(point, "oMsgSign"),
        }
    }

    fn remap(self, old: &Level, next: &mut Level) {
        let mut records = Vec::new();
        let mut old_index = 0;
        for cell in 0..LEVEL_WIDTH * LEVEL_HEIGHT {
            let had_record = old.tiles.get(cell).is_some_and(|&tile| self.matches(tile));
            if next.tiles.get(cell).is_some_and(|&tile| self.matches(tile)) {
                records.push(if had_record {
                    self.text(old, old_index).to_owned()
                } else {
                    String::new()
                });
            }
            old_index += usize::from(had_record);
        }
        // Extra imported records belong to the custom file even without cells.
        records.extend(self.records(old).iter().skip(old_index).cloned());
        *self.records_mut(next) = records;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_progress_exposes_classic_palette_prefixes_in_source_order() {
        let cases = [
            (false, false, false, 11, 7, 3),
            (true, false, false, 19, 15, 5),
            (true, true, false, 22, 20, 6),
            (false, true, false, 22, 20, 6),
            (true, true, true, 24, 22, 7),
        ];
        for (first, second, third, block_count, enemy_count, trap_count) in cases {
            let progress = EditorPaletteProgress::from_shortcuts(first, second, third);
            let mut editor = EditorState::default();
            editor.set_palette_progress(progress);
            let expected: Vec<_> = std::iter::once('0')
                .chain(BLOCK_PALETTE.chars().take(block_count))
                .chain(ENEMY_PALETTE.chars().take(enemy_count))
                .chain(TRAP_PALETTE.chars().take(trap_count))
                .chain(ITEM_PALETTE.chars())
                .collect();
            assert_eq!(editor.palette, expected);
        }

        let implied = EditorPaletteProgress::from_shortcuts(false, false, true);
        let mut editor = EditorState::default();
        editor.select('J').unwrap();
        editor.set_palette_progress(implied);
        assert_eq!(editor.palette.len(), 85);
        assert_eq!(editor.selected_tile, 'J');
    }

    #[test]
    fn locking_a_selected_tile_moves_selection_to_first_available_source_tile() {
        let mut editor = EditorState::default();
        editor.select('q').unwrap();
        editor.set_palette_progress(EditorPaletteProgress::from_shortcuts(false, false, false));
        assert_eq!(editor.selected_tile, '@');
        assert!(!editor.palette.contains(&'q'));
        assert!(editor.palette.contains(&'$'));
    }

    #[test]
    fn raw_starting_inventory_edits_undo_even_when_the_numeric_level_is_unchanged() {
        let mut editor = EditorState::default();
        let level = editor.level.clone();

        editor.replace_level_and_raw_starting_inventory(
            level,
            ["4.25".into(), "4".into(), "4".into()],
        );

        assert_eq!(editor.level.starting_life, 4);
        assert_eq!(editor.raw_starting_inventory()[0], "4.25");
        assert!(editor.undo());
        assert_eq!(editor.raw_starting_inventory()[0], "4");
        assert!(editor.redo());
        assert_eq!(editor.raw_starting_inventory()[0], "4.25");
    }

    #[test]
    fn document_renames_share_level_undo_and_redo_order() {
        let mut editor = EditorState::default();
        editor.set_tile(0, 0, 'X').unwrap();
        editor.rename_document("renamed.lvl".into());

        assert_eq!(editor.document_name(), "renamed.lvl");
        assert!(editor.undo());
        assert_eq!(editor.document_name(), "custom.lvl");
        assert_eq!(editor.level.get_tile(0, 0), Some('X'));
        assert!(editor.redo());
        assert_eq!(editor.document_name(), "renamed.lvl");
    }

    #[test]
    fn first_paint_creates_the_classic_entrance() {
        let mut editor = EditorState::default();

        assert_eq!(editor.selected_tile, '@');
        editor.paint(0, 0).unwrap();

        assert_eq!(editor.level.get_tile(0, 0), Some('@'));
        let id = editor
            .previews
            .at_point(Vec2::new(16.0, 16.0), "oEntrance")
            .expect("first paint should create an entrance preview");
        let entrance = editor.previews.instance(id).unwrap();
        assert_eq!(entrance.tile, '@');
        assert_eq!(entrance.object, "oEntrance");
    }
}
