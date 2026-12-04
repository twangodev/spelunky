use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

use winit::keyboard::KeyCode;

use super::{
    App, GOLD, Screen, WHITE, editor_preview_context, hydrate_run_with_session,
    load_custom_catalog, mark_source_custom_level_entry, new_custom_game,
    prepare_source_selector_return, truncate, tunnel_session_state, wall_seed,
};
use crate::{atlas::Atlas, renderer::DrawQuad, scene::text};

const CUSTOM_ROW_X: f32 = 14.0;
const CUSTOM_ROW_WIDTH: f32 = 292.0;
const CUSTOM_ROW_TOP: f32 = 40.0;
const CUSTOM_ROW_HEIGHT: f32 = 14.0;
const CUSTOM_ROW_STEP: f32 = 15.0;
const CUSTOM_LEVELS_PER_PAGE: usize = 10;
const CUSTOM_PAGE_CONTROL_Y: f32 = 14.0;
const CUSTOM_PAGE_CONTROL_TOP: f32 = 10.0;
const CUSTOM_PAGE_CONTROL_BOTTOM: f32 = 27.0;
const CUSTOM_PAGE_PREV_LEFT: f32 = 230.0;
const CUSTOM_PAGE_PREV_RIGHT: f32 = 248.0;
const CUSTOM_PAGE_PREV_TEXT_X: f32 = 234.0;
const CUSTOM_PAGE_NEXT_LEFT: f32 = 302.0;
const CUSTOM_PAGE_NEXT_RIGHT: f32 = 320.0;
const CUSTOM_PAGE_NEXT_TEXT_X: f32 = 306.0;
const CUSTOM_PAGE_LABEL_MAX_WIDTH: f32 = CUSTOM_PAGE_NEXT_LEFT - CUSTOM_PAGE_PREV_RIGHT;
const CUSTOM_LOAD_BUTTON_LEFT: f32 = 252.0;
const CUSTOM_LOAD_BUTTON_RIGHT: f32 = 302.0;
const CUSTOM_LOAD_BUTTON_TOP: f32 = 28.0;
const CUSTOM_LOAD_BUTTON_BOTTOM: f32 = 40.0;
const CUSTOM_LOAD_BUTTON_TEXT_X: f32 = 266.0;
const CUSTOM_LOAD_BUTTON_TEXT_Y: f32 = 29.0;

pub(super) fn visible_custom_level_names(
    levels: &BTreeMap<String, String>,
    unreadable: &BTreeSet<String>,
) -> Vec<String> {
    levels
        .keys()
        .chain(unreadable.iter())
        .filter(|name| {
            !name.starts_with('!') && crate::editor_io::relative_level_filename(name).is_ok()
        })
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn source_custom_level_path_key(name: &str) -> Option<String> {
    (!name.is_empty()).then(|| crate::editor_io::canonical_level_path_key(&format!("{name}.lvl")))
}

fn source_custom_level_text(input: &mut String, key: KeyCode, text: Option<&str>) -> bool {
    if matches!(key, KeyCode::Backspace | KeyCode::Delete) {
        input.pop();
        return true;
    }
    let typed = match (key, text) {
        (KeyCode::Period, _) => ".",
        // scrGetChar maps virtual key 191 to '?' independently of Shift.
        (KeyCode::Slash, _) => "?",
        (_, Some(text)) => text,
        (_, None) => match key {
            KeyCode::Space => " ",
            KeyCode::Digit0 => "0",
            KeyCode::Digit1 => "1",
            KeyCode::Digit2 => "2",
            KeyCode::Digit3 => "3",
            KeyCode::Digit4 => "4",
            KeyCode::Digit5 => "5",
            KeyCode::Digit6 => "6",
            KeyCode::Digit7 => "7",
            KeyCode::Digit8 => "8",
            KeyCode::Digit9 => "9",
            KeyCode::KeyA => "A",
            KeyCode::KeyB => "B",
            KeyCode::KeyC => "C",
            KeyCode::KeyD => "D",
            KeyCode::KeyE => "E",
            KeyCode::KeyF => "F",
            KeyCode::KeyG => "G",
            KeyCode::KeyH => "H",
            KeyCode::KeyI => "I",
            KeyCode::KeyJ => "J",
            KeyCode::KeyK => "K",
            KeyCode::KeyL => "L",
            KeyCode::KeyM => "M",
            KeyCode::KeyN => "N",
            KeyCode::KeyO => "O",
            KeyCode::KeyP => "P",
            KeyCode::KeyQ => "Q",
            KeyCode::KeyR => "R",
            KeyCode::KeyS => "S",
            KeyCode::KeyT => "T",
            KeyCode::KeyU => "U",
            KeyCode::KeyV => "V",
            KeyCode::KeyW => "W",
            KeyCode::KeyX => "X",
            KeyCode::KeyY => "Y",
            KeyCode::KeyZ => "Z",
            _ => "",
        },
    };
    let previous_length = input.len();
    for character in typed.chars() {
        let character = character.to_ascii_uppercase();
        if character.is_ascii_alphanumeric()
            || matches!(
                character,
                ' ' | '!' | '@' | '$' | '%' | '&' | '(' | ')' | '.' | '?'
            )
        {
            input.push(character);
        }
    }
    input.len() != previous_length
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

impl LevelRow {
    fn from_index(index: usize, level_count: usize) -> Self {
        match index.cmp(&level_count) {
            std::cmp::Ordering::Less => Self::Level(index),
            std::cmp::Ordering::Equal => Self::Import,
            std::cmp::Ordering::Greater => Self::Back,
        }
    }

    fn index(self, level_count: usize) -> usize {
        match self {
            Self::Level(index) => index,
            Self::Import => level_count,
            Self::Back => level_count + 1,
        }
    }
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
        self.levels.clone().map(LevelRow::Level).chain(
            (self.index == self.last)
                .then_some([LevelRow::Import, LevelRow::Back])
                .into_iter()
                .flatten(),
        )
    }

    fn turn(&self, direction: PageDirection) -> Option<usize> {
        match direction {
            PageDirection::Previous => self.index.checked_sub(1),
            PageDirection::Next => (self.index < self.last).then_some(self.index + 1),
        }
    }

    fn pointer_action(&self, [x, y]: [f32; 2]) -> Option<SelectorPointerAction> {
        if (CUSTOM_PAGE_CONTROL_TOP..CUSTOM_PAGE_CONTROL_BOTTOM).contains(&y) {
            let direction = if (CUSTOM_PAGE_PREV_LEFT..CUSTOM_PAGE_PREV_RIGHT).contains(&x) {
                Some(PageDirection::Previous)
            } else if (CUSTOM_PAGE_NEXT_LEFT..CUSTOM_PAGE_NEXT_RIGHT).contains(&x) {
                Some(PageDirection::Next)
            } else {
                None
            };
            return direction
                .and_then(|direction| self.turn(direction))
                .map(SelectorPointerAction::Page);
        }
        if !(CUSTOM_ROW_X..CUSTOM_ROW_X + CUSTOM_ROW_WIDTH).contains(&x) || y < CUSTOM_ROW_TOP {
            return None;
        }
        let slot = ((y - CUSTOM_ROW_TOP) / CUSTOM_ROW_STEP) as usize;
        if y >= CUSTOM_ROW_TOP + slot as f32 * CUSTOM_ROW_STEP + CUSTOM_ROW_HEIGHT {
            return None;
        }
        self.rows().nth(slot).map(SelectorPointerAction::Row)
    }
}

fn load_button_contains([x, y]: [f32; 2]) -> bool {
    (CUSTOM_LOAD_BUTTON_LEFT..CUSTOM_LOAD_BUTTON_RIGHT).contains(&x)
        && (CUSTOM_LOAD_BUTTON_TOP..CUSTOM_LOAD_BUTTON_BOTTOM).contains(&y)
}

impl App {
    pub(super) fn enter_custom_levels(&mut self) {
        self.editor_play = false;
        self.editor_test_previous_level.clear();
        // Classic's F3 entry clears firstCustomLevel. Returning after a run
        // instead keeps the filename so the same level can be loaded again.
        self.level_selector.filename.clear();
        self.source_message = None;
        self.drawn_source_message = None;
        if let Some(game) = &mut self.game {
            mark_source_custom_level_entry(game);
        }
        self.screen(Screen::Custom);
    }

    fn selectable_level_names(&self) -> Vec<String> {
        visible_custom_level_names(&self.custom_level_catalog, &self.unreadable_custom_levels)
    }

    pub(super) fn custom_level_key(
        &mut self,
        key: KeyCode,
        text_value: Option<&str>,
        _control: bool,
    ) {
        #[cfg(target_arch = "wasm32")]
        if _control && key == KeyCode::KeyF {
            self.import_level_directory_dialog();
            return;
        }

        match key {
            KeyCode::Escape => self.return_from_custom_selector(),
            KeyCode::F2 => self.edit_selected_custom_level(),
            KeyCode::Enter | KeyCode::NumpadEnter
                if self.level_selector.highlighted_row.is_none() =>
            {
                self.load_custom_filename();
            }
            KeyCode::Enter => {
                let names = self.selectable_level_names();
                if let Some(index) = self.level_selector.highlighted_row {
                    self.activate_custom_row(LevelRow::from_index(index, names.len()), &names);
                }
            }
            KeyCode::NumpadEnter => {}
            KeyCode::ArrowUp | KeyCode::ArrowDown => {
                let direction = if key == KeyCode::ArrowUp {
                    PageDirection::Previous
                } else {
                    PageDirection::Next
                };
                let page = LevelPage::new(
                    self.level_selector.page,
                    self.selectable_level_names().len(),
                );
                self.level_selector.page = page.turn(direction).unwrap_or(page.index);
                // Classic's Key Any event clears the highlight even at a page boundary.
                self.level_selector.highlighted_row = None;
            }
            _ => {
                source_custom_level_text(&mut self.level_selector.filename, key, text_value);
                self.level_selector.highlighted_row = None;
            }
        }
    }

    pub(super) fn custom_level_pointer_release(&mut self, load_pressed: bool) {
        if load_pressed {
            self.load_custom_filename();
            return;
        }

        let names = self.selectable_level_names();
        let page = LevelPage::new(self.level_selector.page, names.len());
        match page.pointer_action(self.cursor) {
            Some(SelectorPointerAction::Page(index)) => {
                self.level_selector.page = index;
                self.level_selector.highlighted_row = None;
            }
            Some(SelectorPointerAction::Row(LevelRow::Level(index))) => {
                self.level_selector.filename.clone_from(&names[index]);
                self.level_selector.highlighted_row = Some(index);
            }
            Some(SelectorPointerAction::Row(row)) => {
                self.level_selector.highlighted_row = None;
                self.activate_custom_row(row, &names);
            }
            None => {}
        }
    }

    fn activate_custom_row(&mut self, row: LevelRow, names: &[String]) {
        match row {
            LevelRow::Level(index) => self.play_custom(&names[index]),
            LevelRow::Import => self.import_dialog(),
            LevelRow::Back => self.return_from_custom_selector(),
        }
    }

    fn edit_selected_custom_level(&mut self) {
        let names = self.selectable_level_names();
        let Some(name) = self
            .level_selector
            .highlighted_row
            .and_then(|index| names.get(index))
        else {
            return;
        };
        if self.unreadable_custom_levels.contains(name) {
            self.toast("NO SUCH LEVEL EXISTS!");
            return;
        }
        let contents = match self.custom_level_contents(name) {
            Ok(contents) => contents,
            Err(error) => {
                self.toast(error);
                return;
            }
        };
        if let Some(game) = &self.game {
            self.editor.set_source_rng(game.rng.clone());
            self.editor.set_source_context(editor_preview_context(game));
        }
        let result = self.editor.load_catalog_key(name, &contents);
        if let Some(game) = &mut self.game {
            game.rng = self.editor.source_rng().clone();
        }
        match result {
            Ok(()) => self.screen(Screen::Editor),
            Err(error) => self.toast(error),
        }
    }

    fn load_custom_filename(&mut self) {
        let Some(name) = source_custom_level_path_key(&self.level_selector.filename) else {
            self.toast("NO SUCH LEVEL EXISTS!");
            return;
        };
        self.play_custom(&name);
    }

    fn return_from_custom_selector(&mut self) {
        if self
            .game
            .as_mut()
            .is_some_and(prepare_source_selector_return)
        {
            self.open_hub(spelunky_core::hub::HubKind::Title);
        } else {
            self.screen(Screen::Title);
        }
    }

    fn play_custom(&mut self, name: &str) {
        // Save firstCustomLevel before loading, so both failures and completed
        // runs keep the same filename for retries.
        self.level_selector.filename = name.to_owned();
        if self.unreadable_custom_levels.contains(name) {
            self.toast("NO SUCH LEVEL EXISTS!");
            return;
        }
        self.flush_source_music();
        self.snapshot_lifetime_stats();
        self.source_message = None;
        self.drawn_source_message = None;
        let contents = match self.custom_level_contents(name) {
            Ok(contents) => contents,
            Err(error) => {
                self.toast(error);
                return;
            }
        };
        match spelunky_core::level::Level::parse(&contents) {
            Ok(level) => {
                let tunnel_session = self.game.as_ref().map(tunnel_session_state);
                let mut game = new_custom_game(
                    wall_seed(),
                    self.store.data.settings.rules,
                    &self.source_music,
                    self.store.data.settings.graphics_high,
                );
                hydrate_run_with_session(&mut game, &self.store.data, tunnel_session);
                load_custom_catalog(&mut game, &level, name, "");
                self.game = Some(game);
                self.editor_play = false;
                self.recorded = false;
                self.screen(Screen::Playing);
            }
            Err(error) => self.toast(error),
        }
    }

    pub(super) fn draw_custom_levels(&self, quads: &mut Vec<DrawQuad>, atlas: &Atlas) {
        text(quads, atlas, "CUSTOM LEVELS", 74., 12., 1.5, GOLD);
        let names = self.selectable_level_names();
        let page = LevelPage::new(self.level_selector.page, names.len());
        let label = format!("PAGE {}/{}", page.index + 1, page.last + 1);
        let label_width = label.len() as f32 * 8.0;
        let label_scale = (CUSTOM_PAGE_LABEL_MAX_WIDTH / (label_width * 0.65)).min(0.65);
        let label_x =
            (CUSTOM_PAGE_PREV_RIGHT + CUSTOM_PAGE_NEXT_LEFT - label_width * label_scale) / 2.0;
        if page.turn(PageDirection::Previous).is_some() {
            text(
                quads,
                atlas,
                "<",
                CUSTOM_PAGE_PREV_TEXT_X,
                CUSTOM_PAGE_CONTROL_Y,
                0.7,
                GOLD,
            );
        }
        text(
            quads,
            atlas,
            &label,
            label_x,
            CUSTOM_PAGE_CONTROL_Y,
            label_scale,
            WHITE,
        );
        text(
            quads,
            atlas,
            "LOAD",
            CUSTOM_LOAD_BUTTON_TEXT_X,
            CUSTOM_LOAD_BUTTON_TEXT_Y,
            0.65,
            GOLD,
        );
        if page.turn(PageDirection::Next).is_some() {
            text(
                quads,
                atlas,
                ">",
                CUSTOM_PAGE_NEXT_TEXT_X,
                CUSTOM_PAGE_CONTROL_Y,
                0.7,
                GOLD,
            );
        }
        for (slot, row) in page.rows().enumerate() {
            let selected = self.level_selector.highlighted_row == Some(row.index(names.len()));
            let name = match row {
                LevelRow::Level(index) => truncate(&names[index].to_ascii_uppercase(), 32),
                LevelRow::Import => "IMPORT .LVL".to_owned(),
                LevelRow::Back => "BACK".to_owned(),
            };
            let marker = if selected { ">" } else { " " };
            let color = if selected { GOLD } else { WHITE };
            text(
                quads,
                atlas,
                &format!("{marker} {name}"),
                30.,
                43. + slot as f32 * CUSTOM_ROW_STEP,
                1.,
                color,
            );
        }
        let filename = truncate(&self.level_selector.filename, 34).to_ascii_uppercase();
        text(
            quads,
            atlas,
            &format!("LOAD LEVEL: {filename}"),
            14.,
            201.,
            0.65,
            WHITE,
        );
        #[cfg(target_arch = "wasm32")]
        let help = "TYPE / CLICK SELECT / ARROWS PAGE / ENTER LOAD / F2 EDIT / CTRL-F";
        #[cfg(not(target_arch = "wasm32"))]
        let help = "TYPE / CLICK SELECT / ARROWS PAGE / ENTER LOAD / F2 EDIT / DROP LVL";
        text(quads, atlas, help, 14., 223., 0.5, WHITE);
    }
}

#[cfg(test)]
mod tests;
