use std::ops::Range;

use winit::keyboard::KeyCode;

use super::{
    App, GOLD, MISSING_CUSTOM_LEVEL, Screen, WHITE, editor_preview_context, load_custom_catalog,
    mark_source_custom_level_entry, prepare_source_selector_return, read_custom_level_contents,
};
use crate::{editor_io::Picker, scene::Panel};

const CUSTOM_LEVELS_PER_PAGE: usize = 10;
const CUSTOM_ROW_TOP: f32 = 40.0;
const CUSTOM_ROW_STEP: f32 = 15.0;
const ROW_HEIGHT: f32 = 14.0;
const ROW_X: Range<f32> = 14.0..306.0;

const CUSTOM_PAGE_CONTROL_TOP: f32 = 10.0;
const CUSTOM_PAGE_PREV_LEFT: f32 = 230.0;
const CUSTOM_PAGE_NEXT_LEFT: f32 = 302.0;
const PAGE_Y: Range<f32> = CUSTOM_PAGE_CONTROL_TOP..27.0;
const PREV_X: Range<f32> = CUSTOM_PAGE_PREV_LEFT..248.0;
const NEXT_X: Range<f32> = CUSTOM_PAGE_NEXT_LEFT..320.0;
const LOAD_X: Range<f32> = 252.0..NEXT_X.start;
const LOAD_Y: Range<f32> = 28.0..CUSTOM_ROW_TOP;
const LOAD_LABEL: [f32; 2] = [LOAD_X.start + 14.0, LOAD_Y.start + 1.0];

pub(super) fn visible_custom_level_names<'a>(
    names: impl Iterator<Item = &'a String>,
) -> Vec<&'a str> {
    let mut visible: Vec<_> = names
        .filter(|name| {
            !name.starts_with('!') && crate::editor_io::relative_level_filename(name).is_ok()
        })
        .map(String::as_str)
        .collect();
    visible.sort_unstable();
    visible.dedup();
    visible
}

fn source_custom_level_path_key(name: &str) -> Option<String> {
    (!name.is_empty()).then(|| crate::editor_io::canonical_level_target_key(name))
}

fn source_custom_level_text(input: &mut String, key: KeyCode, text: Option<&str>) {
    use crate::{editor_io::classic_level_text_character, input::classic_filename_key};

    match (key, text) {
        (KeyCode::Backspace | KeyCode::Delete, _) => {
            input.pop();
        }
        // These physical keys keep the source character regardless of Shift.
        (KeyCode::Period | KeyCode::Slash, _) | (_, None) => {
            input.extend(classic_filename_key(key));
        }
        (_, Some(text)) => input.extend(text.chars().filter_map(classic_level_text_character)),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LevelAction {
    Edit,
    Play,
}

#[derive(Default)]
pub(super) struct LevelSelector {
    page: usize,
    highlighted_row: Option<usize>,
    filename: String,
    load_pressed: bool,
}

impl LevelSelector {
    pub(super) fn reset_navigation(&mut self) {
        self.page = 0;
        self.highlighted_row = None;
    }

    pub(super) fn cancel_pointer(&mut self) {
        self.load_pressed = false;
    }

    pub(super) fn press_load(&mut self, cursor: [f32; 2]) {
        self.load_pressed = load_button_contains(cursor);
    }

    pub(super) fn move_pointer(&mut self, pressed: bool, cursor: [f32; 2]) {
        if pressed && !load_button_contains(cursor) {
            self.cancel_pointer();
        }
    }

    pub(super) fn release_load(&mut self, cursor: [f32; 2]) -> bool {
        std::mem::take(&mut self.load_pressed) && load_button_contains(cursor)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LevelRow {
    Level(usize),
    Import,
    Back,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PageDirection {
    Previous,
    Next,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SelectorPointerAction {
    Page(usize),
    Row(LevelRow),
}

struct LevelPage {
    index: usize,
    last: usize,
    levels: Range<usize>,
}

impl LevelPage {
    fn new(requested_page: usize, level_count: usize) -> Self {
        let last = level_count.saturating_sub(1) / CUSTOM_LEVELS_PER_PAGE;
        let index = requested_page.min(last);
        let start = index * CUSTOM_LEVELS_PER_PAGE;
        let end = (start + CUSTOM_LEVELS_PER_PAGE).min(level_count);
        Self {
            index,
            last,
            levels: start..end,
        }
    }

    fn rows(&self) -> impl Iterator<Item = LevelRow> + '_ {
        // Keep Import and Back on the final page, including an empty catalog.
        let levels = self.levels.clone().map(LevelRow::Level);
        let footer = (self.index == self.last).then_some([LevelRow::Import, LevelRow::Back]);
        levels.chain(footer.into_iter().flatten())
    }

    fn turn(&self, direction: PageDirection) -> Option<usize> {
        match direction {
            PageDirection::Previous => self.index.checked_sub(1),
            PageDirection::Next => (self.index < self.last).then_some(self.index + 1),
        }
    }

    fn pointer_action(&self, [x, y]: [f32; 2]) -> Option<SelectorPointerAction> {
        use PageDirection::{Next, Previous};
        if PAGE_Y.contains(&y) {
            let controls = [(PREV_X, Previous), (NEXT_X, Next)];
            let (_, direction) = controls
                .into_iter()
                .find(|(bounds, _)| bounds.contains(&x))?;
            return self.turn(direction).map(SelectorPointerAction::Page);
        }
        if !ROW_X.contains(&x) || y < CUSTOM_ROW_TOP {
            return None;
        }
        let slot = ((y - CUSTOM_ROW_TOP) / CUSTOM_ROW_STEP) as usize;
        if y >= CUSTOM_ROW_TOP + slot as f32 * CUSTOM_ROW_STEP + ROW_HEIGHT {
            return None;
        }
        self.rows().nth(slot).map(SelectorPointerAction::Row)
    }
}

fn load_button_contains([x, y]: [f32; 2]) -> bool {
    LOAD_X.contains(&x) && LOAD_Y.contains(&y)
}

impl App {
    pub(super) fn enter_custom_levels(&mut self) {
        self.editor_play = false;
        self.editor_test_previous_level.clear();
        // Classic's F3 entry clears firstCustomLevel. Returning after a run
        // instead keeps the filename so the same level can be loaded again.
        self.level_selector.filename.clear();
        self.messages.clear_dialogue();
        mark_source_custom_level_entry(&mut self.game);
        self.screen(Screen::Custom);
    }

    fn selectable_level_names(&self) -> Vec<&str> {
        visible_custom_level_names(self.custom_level_sources().names())
    }

    pub(super) fn custom_level_key(
        &mut self,
        key: KeyCode,
        text_value: Option<&str>,
        _control: bool,
    ) {
        #[cfg(target_arch = "wasm32")]
        if _control && key == KeyCode::KeyF {
            self.open_picker(Picker::Folder);
            return;
        }

        use KeyCode::{ArrowDown, ArrowUp, Enter, Escape, F2, NumpadEnter};
        use PageDirection::{Next, Previous};
        match (key, self.level_selector.highlighted_row) {
            (Escape, _) => return self.return_from_custom_selector(),
            (Enter, row) => return self.open_custom_level(row, LevelAction::Play),
            (NumpadEnter, None) => return self.open_custom_level(None, LevelAction::Play),
            (F2, row @ Some(_)) => return self.open_custom_level(row, LevelAction::Edit),
            (F2 | NumpadEnter, _) => return,
            (ArrowUp | ArrowDown, _) => {
                let direction = if key == ArrowUp { Previous } else { Next };
                let count = self.selectable_level_names().len();
                let page = LevelPage::new(self.level_selector.page, count);
                self.level_selector.page = page.turn(direction).unwrap_or(page.index);
            }
            _ => source_custom_level_text(&mut self.level_selector.filename, key, text_value),
        }
        // Classic's Key Any event clears the highlight even at a page boundary.
        self.level_selector.highlighted_row = None;
    }

    pub(super) fn custom_level_pointer_release(&mut self, load_pressed: bool) {
        if load_pressed {
            return self.open_custom_level(None, LevelAction::Play);
        }

        use SelectorPointerAction::{Page, Row};
        let names = self.selectable_level_names();
        let page = LevelPage::new(self.level_selector.page, names.len());
        match page.pointer_action(self.cursor) {
            Some(Row(LevelRow::Level(index))) => {
                self.level_selector.filename = names[index].to_owned();
                self.level_selector.highlighted_row = Some(index);
            }
            Some(Page(index)) => {
                self.level_selector.page = index;
                self.level_selector.highlighted_row = None;
            }
            Some(Row(LevelRow::Import)) => {
                self.level_selector.highlighted_row = None;
                self.open_picker(Picker::Level);
            }
            Some(Row(LevelRow::Back)) => {
                self.level_selector.highlighted_row = None;
                self.return_from_custom_selector();
            }
            None => {}
        }
    }

    fn return_from_custom_selector(&mut self) {
        if prepare_source_selector_return(&mut self.game) {
            self.open_hub(spelunky_core::hub::HubKind::Title);
        } else {
            self.screen(Screen::Title);
        }
    }

    fn open_custom_level(&mut self, row: Option<usize>, action: LevelAction) {
        let name = if let Some(index) = row {
            let names = self.selectable_level_names();
            match names.get(index) {
                Some(&name) => name.to_owned(),
                None if action == LevelAction::Edit => return,
                None if index == names.len() => return self.open_picker(Picker::Level),
                None => return self.return_from_custom_selector(),
            }
        } else if let Some(name) = source_custom_level_path_key(&self.level_selector.filename) {
            name
        } else {
            return self.toast(MISSING_CUSTOM_LEVEL);
        };
        if let Err(error) = self.try_open_custom_level(&name, action) {
            self.toast(error);
        }
    }

    fn try_open_custom_level(&mut self, name: &str, action: LevelAction) -> Result<(), String> {
        if action == LevelAction::Play {
            // Save firstCustomLevel before loading, so failed runs can be retried.
            self.level_selector.filename = name.to_owned();
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self
            .native_levels
            .get(name)
            .is_some_and(super::NativeLevel::blocks_selector_read)
        {
            return Err(MISSING_CUSTOM_LEVEL.into());
        }
        if action == LevelAction::Play {
            self.flush_source_music();
            self.prepare_new_run();
        }
        let contents = read_custom_level_contents(
            name,
            &self.store.data.custom_levels,
            #[cfg(not(target_arch = "wasm32"))]
            &mut self.native_levels,
        )?
        .ok_or(MISSING_CUSTOM_LEVEL)?;
        match action {
            LevelAction::Edit => {
                self.editor.set_source_rng(self.game.rng.clone());
                self.editor
                    .set_source_context(editor_preview_context(&self.game));
                let result = self.editor.load_catalog_key(name, contents);
                self.game.rng = self.editor.source_rng().clone();
                result?;
                self.screen(Screen::Editor);
            }
            LevelAction::Play => {
                let level = spelunky_core::level::Level::parse(contents)?;
                let mut game = self.new_custom_run();
                load_custom_catalog(&mut game, &level, name, "");
                self.game = game;
                self.show_new_run();
            }
        }
        Ok(())
    }

    pub(super) fn draw_custom_levels(&self, ui: &mut Panel<'_>) {
        ui.scaled("CUSTOM LEVELS", [74., 12.], 1.5, GOLD);
        let names = self.selectable_level_names();
        let page = LevelPage::new(self.level_selector.page, names.len());
        let label = format!("PAGE {}/{}", page.index + 1, page.last + 1);
        let label_width = label.len() as f32 * 8.0;
        let gap = PREV_X.end..NEXT_X.start;
        let label_scale = ((gap.end - gap.start) / (label_width * 0.65)).min(0.65);
        let label_x = (gap.start + gap.end - label_width * label_scale) / 2.0;
        let y = PAGE_Y.start + 4.0;
        if page.turn(PageDirection::Previous).is_some() {
            ui.scaled("<", [PREV_X.start + 4.0, y], 0.7, GOLD);
        }
        ui.scaled(&label, [label_x, y], label_scale, WHITE);
        ui.scaled("LOAD", LOAD_LABEL, 0.65, GOLD);
        if page.turn(PageDirection::Next).is_some() {
            ui.scaled(">", [NEXT_X.start + 4.0, y], 0.7, GOLD);
        }
        for (slot, row) in page.rows().enumerate() {
            let selected = self.level_selector.highlighted_row == Some(page.levels.start + slot);
            let name = match row {
                LevelRow::Level(index) => names[index],
                LevelRow::Import => "IMPORT .LVL",
                LevelRow::Back => "BACK",
            };
            let (marker, color) = if selected { (">", GOLD) } else { (" ", WHITE) };
            let y = CUSTOM_ROW_TOP + slot as f32 * CUSTOM_ROW_STEP + 3.0;
            ui.label(&format!("{marker} {name:.32}"), [30., y], color);
        }
        let filename = format!("LOAD LEVEL: {:.34}", self.level_selector.filename);
        ui.scaled(&filename, [14., 201.], 0.65, WHITE);
        #[cfg(target_arch = "wasm32")]
        let help = "TYPE / CLICK SELECT / ARROWS PAGE / ENTER LOAD / F2 EDIT / CTRL-F";
        #[cfg(not(target_arch = "wasm32"))]
        let help = "TYPE / CLICK SELECT / ARROWS PAGE / ENTER LOAD / F2 EDIT / DROP LVL";
        ui.scaled(help, [14., 223.], 0.5, WHITE);
    }
}

#[cfg(test)]
mod tests;
