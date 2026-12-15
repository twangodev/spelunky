//! Classic tile editor. Coordinates use the renderer's 320x240 logical viewport.
use crate::{
    atlas::{Atlas, AtlasFrame},
    renderer::DrawQuad,
    scene::{Panel, text},
};
use spelunky_core::{
    Vec2,
    editor::{
        BLOCK_PALETTE, ENEMY_PALETTE, EditorPaletteProgress, EditorState, ITEM_PALETTE,
        TRAP_PALETTE,
        preview::{self, PreviewContext, cursor_sprite as editor_icon},
    },
    level::{LEVEL_HEIGHT, LEVEL_WIDTH, Level, tile_spawn_specs},
};
use winit::keyboard::KeyCode;

mod entry;

use entry::{Entry, Field, RecordKind};

const WHITE: [f32; 4] = [1.0; 4];
const GOLD: [f32; 4] = [1.0, 0.8, 0.2, 1.0];
const MAP_Y: f32 = 36.0;
const CELL: f32 = 8.0;
const COLS: usize = 30;
const ROWS: usize = 21;
const MAP_RIGHT: f32 = COLS as f32 * CELL;
const MAP_BOTTOM: f32 = MAP_Y + ROWS as f32 * CELL;
const MAP_SCALE: f32 = CELL / 16.0;
const PALETTE_X: f32 = 244.0;
const PALETTE_COLS: usize = 7;
const PALETTE_STEP: f32 = 10.0;
const PALETTE_RIGHT: f32 = PALETTE_X + PALETTE_COLS as f32 * PALETTE_STEP;
const BUTTON_TOP_Y: f32 = 16.0;
const BUTTON_BOTTOM_Y: f32 = 208.0;

fn map_contains(x: f32, y: f32) -> bool {
    (0.0..MAP_RIGHT).contains(&x) && (MAP_Y..MAP_BOTTOM).contains(&y)
}

pub enum EditorCommand {
    None,
    OpenLevel { name: String },
    Save { name: String, text: String },
    Export { name: String, text: String },
    Import,
    ImportDirectory,
    Play(EditorPlay),
    Back,
}

pub struct EditorPlay {
    pub level: Level,
    pub starting_inventory: [f64; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Confirmation {
    Exit,
    New,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToolbarButton {
    New,
    Edit,
    Test,
}

impl ToolbarButton {
    const DRAW_ORDER: [Self; 3] = [Self::New, Self::Edit, Self::Test];

    fn horizontal_bounds(self) -> std::ops::Range<f32> {
        match self {
            Self::New => 232.0..264.0,
            Self::Edit => 16.0..32.0,
            Self::Test => 272.0..304.0,
        }
    }

    fn sprite(self, pressed: bool) -> &'static str {
        match (self, pressed) {
            (Self::New, false) => "sNewButton",
            (Self::New, true) => "sNewButtonPressed",
            (Self::Edit, false) => "sEditButton",
            (Self::Edit, true) => "sEditButtonPressed",
            (Self::Test, false) => "sTestButton",
            (Self::Test, true) => "sTestButtonPressed",
        }
    }

    fn at_pointer(x: f32, y: f32, top: f32) -> Option<Self> {
        if !(top..top + 16.0).contains(&y) {
            return None;
        }
        Self::DRAW_ORDER
            .into_iter()
            .find(|button| button.horizontal_bounds().contains(&x))
    }
}

#[derive(Clone, Copy)]
struct PointerSample {
    x: f32,
    y: f32,
    left: bool,
    right: bool,
}

pub struct EditorUi {
    state: EditorState,
    palette_progress: EditorPaletteProgress,
    pan: [f32; 2],
    cursor: Option<(usize, usize)>,
    entry: Option<Entry>,
    confirmation: Option<Confirmation>,
    armed_button: Option<ToolbarButton>,
    pointer_left: bool,
    status: String,
    play_snapshot: Option<(Level, [String; 3])>,
    pointer_sample: Option<PointerSample>,
}

impl Default for EditorUi {
    fn default() -> Self {
        Self::new()
    }
}

impl EditorUi {
    pub fn new() -> Self {
        Self::with_context(PreviewContext::default())
    }

    pub fn with_context(context: PreviewContext) -> Self {
        Self::with_source_rng(context, spelunky_core::Rng::new_canonical(0))
    }
    pub fn with_source_rng(context: PreviewContext, rng: spelunky_core::Rng) -> Self {
        Self {
            state: EditorState::with_source_rng(Level::default(), context, rng),
            palette_progress: EditorPaletteProgress::all_unlocked(),
            pan: [0.0, 0.0],
            cursor: None,
            entry: None,
            confirmation: None,
            armed_button: None,
            pointer_left: false,
            status: "PAINT: LEFT   ERASE: RIGHT   ARROWS: PAN".into(),
            play_snapshot: None,
            pointer_sample: None,
        }
    }

    pub fn load(&mut self, name: &str, source: &str) -> Result<(), String> {
        let state = self.prepare_level(
            name,
            source,
            self.state.previews.context,
            self.source_rng().clone(),
        )?;
        self.install_loaded_level(state);
        Ok(())
    }

    fn prepare_level(
        &self,
        name: &str,
        source: &str,
        context: PreviewContext,
        rng: spelunky_core::Rng,
    ) -> Result<EditorState, String> {
        let (level, inventory) = Level::parse_for_editor_with_inventory(source)?;
        let name = file_name(name)?;
        Ok(self.document_state(level, inventory, name, context, rng))
    }

    pub(crate) fn install_loaded_level(&mut self, state: EditorState) {
        self.state = state;
        self.entry = None;
        self.confirmation = None;
        self.armed_button = None;
        self.pointer_left = false;
        self.cursor = None;
        self.pan = [0.0, 0.0];
        self.play_snapshot = None;
        self.status = format!("LOADED {}", self.level_name());
    }

    pub(crate) fn validate_source(source: &str) -> Result<(), String> {
        Level::parse_for_editor(source).map(|_| ())
    }

    pub fn load_catalog_key(&mut self, key: &str, source: &str) -> Result<(), String> {
        self.load(&catalog_filename(key), source)
    }

    pub(crate) fn prepare_catalog_level(
        &self,
        key: &str,
        source: &str,
        context: PreviewContext,
        rng: spelunky_core::Rng,
    ) -> Result<EditorState, String> {
        self.prepare_level(&catalog_filename(key), source, context, rng)
    }

    pub fn message(&mut self, value: String) {
        self.status = value;
    }

    pub fn set_source_context(&mut self, context: PreviewContext) {
        self.state.previews.context = context;
    }
    pub fn set_source_rng(&mut self, rng: spelunky_core::Rng) {
        self.state.previews.rng = rng;
    }
    pub fn take_source_sounds(&mut self) -> Vec<&'static str> {
        std::mem::take(&mut self.state.previews.sounds)
    }
    pub fn source_check_water(&self) -> bool {
        self.state.previews.check_water
    }
    pub fn source_error(&self) -> Option<preview::PreviewSourceError> {
        self.state.previews.source_error
    }
    pub fn source_rng(&self) -> &spelunky_core::Rng {
        &self.state.previews.rng
    }

    pub fn set_palette_progress(&mut self, progress: EditorPaletteProgress) {
        self.palette_progress = progress;
        self.state.set_palette_progress(progress);
    }

    pub fn level_name(&self) -> &str {
        self.state.document_name()
    }

    /// Focus loss and leaving the editor terminate a stroke even when the
    /// operating system delivers no matching mouse-button release event.
    pub fn cancel_pointer(&mut self) {
        self.armed_button = None;
        self.pointer_left = false;
        self.pointer_sample = None;
    }

    pub fn key(&mut self, key: KeyCode, typed: Option<&str>, control: bool) -> EditorCommand {
        if let Some(confirmation) = self.confirmation {
            return match key {
                KeyCode::KeyY => self.save_command(),
                KeyCode::KeyN => self.complete_confirmation(),
                KeyCode::Escape if confirmation == Confirmation::Exit => {
                    self.confirmation = None;
                    EditorCommand::None
                }
                // Source Escape cancels EXIT, but leaves the editor from NEW.
                KeyCode::Escape => {
                    self.restart_document(Field::Name);
                    EditorCommand::Back
                }
                _ => EditorCommand::None,
            };
        }
        if self.entry.is_some() {
            return self.entry_key(key, typed, control);
        }
        if control {
            match key {
                KeyCode::KeyN => self.confirm(Confirmation::New),
                KeyCode::KeyS => return self.save_command(),
                KeyCode::KeyE => {
                    return EditorCommand::Export {
                        name: self.level_name().to_owned(),
                        text: self.document_text(),
                    };
                }
                KeyCode::KeyI | KeyCode::KeyO => return EditorCommand::Import,
                KeyCode::KeyD => return EditorCommand::ImportDirectory,
                KeyCode::KeyZ => {
                    self.state.undo();
                }
                KeyCode::KeyY => {
                    self.state.redo();
                }
                _ => {}
            }
        } else {
            match key {
                KeyCode::Escape => self.confirm(Confirmation::Exit),
                KeyCode::F5 => return self.playtest(),
                KeyCode::ArrowLeft => self.pan[0] = (self.pan[0] - 1.0).max(0.0),
                KeyCode::ArrowRight => {
                    self.pan[0] = (self.pan[0] + 1.0).min((LEVEL_WIDTH - COLS) as f32)
                }
                KeyCode::ArrowUp => self.pan[1] = (self.pan[1] - 1.0).max(0.0),
                KeyCode::ArrowDown => {
                    self.pan[1] = (self.pan[1] + 1.0).min((LEVEL_HEIGHT - ROWS) as f32)
                }
                KeyCode::KeyM => self.begin_tabbed_metadata(),
                KeyCode::KeyE => self.record_at_cursor(None),
                KeyCode::Digit1 => self.select_palette_group(BLOCK_PALETTE),
                KeyCode::Digit2 => self.select_palette_group(ENEMY_PALETTE),
                KeyCode::Digit3 => self.select_palette_group(TRAP_PALETTE),
                KeyCode::Digit4 => self.select_palette_group(ITEM_PALETTE),
                KeyCode::KeyA | KeyCode::PageUp => self.cycle_palette(-1),
                KeyCode::KeyS | KeyCode::PageDown => self.cycle_palette(1),
                KeyCode::KeyL => self.record_at_cursor(Some(RecordKind::Door)),
                _ => {}
            }
        }
        EditorCommand::None
    }

    /// Classic's mouse wheel steps the selected tile just like its A/S
    /// shortcuts within the selected category. Positive values follow
    /// wheel-up/PageDown; negative values follow wheel-down/PageUp.
    pub fn wheel(&mut self, vertical: f32) {
        if !self.is_source_edit_mode() || !vertical.is_finite() {
            return;
        }
        if vertical > 0.0 {
            self.cycle_palette(1);
        } else if vertical < 0.0 {
            self.cycle_palette(-1);
        }
    }

    fn cycle_palette(&mut self, delta: isize) {
        let selected = self.state.selected_tile;
        let group = [BLOCK_PALETTE, ENEMY_PALETTE, TRAP_PALETTE, ITEM_PALETTE]
            .into_iter()
            .find(|group| group.contains(selected))
            .unwrap_or(BLOCK_PALETTE);
        let tiles = self.palette_group(group);
        let len = tiles.len();
        if len == 0 {
            return;
        }
        let index = tiles.iter().position(|&tile| tile == selected).unwrap_or(0);
        self.state.selected_tile =
            tiles[(index as isize + delta).rem_euclid(len as isize) as usize];
    }

    fn palette_group(&self, group: &str) -> &[char] {
        self.state
            .palette
            .split(|&tile| !group.contains(tile))
            .find(|tiles| !tiles.is_empty())
            .unwrap_or_default()
    }

    fn select_palette_group(&mut self, group: &str) {
        if let Some(&tile) = self.palette_group(group).first() {
            self.state.selected_tile = tile;
        }
    }

    fn playtest(&mut self) -> EditorCommand {
        let starting_inventory = match self.starting_inventory_values() {
            Ok(values) => values,
            Err(error) => {
                self.status = error;
                return EditorCommand::None;
            }
        };
        // Classic serializes test.tmp, then scrLoadLevel reads that file to
        // start the test run and again when the editor room returns. Preserve
        // those observable writer/reader quirks in both paths.
        let source = self.document_text();
        let document = match Level::parse_for_editor(&source) {
            Ok(document) => document,
            Err(error) => {
                self.status = error;
                return EditorCommand::None;
            }
        };
        self.play_snapshot = Some((
            document.clone(),
            self.state.raw_starting_inventory().clone(),
        ));
        EditorCommand::Play(EditorPlay {
            level: document,
            starting_inventory,
        })
    }

    fn document_text(&self) -> String {
        self.state
            .document()
            .to_editor_text(self.state.raw_starting_inventory())
    }

    fn save_command(&self) -> EditorCommand {
        EditorCommand::Save {
            name: self.level_name().to_owned(),
            text: self.document_text(),
        }
    }

    fn starting_inventory_values(&self) -> Result<[f64; 3], String> {
        use spelunky_core::level::source_real;

        let [life, bombs, ropes] = self.state.raw_starting_inventory();
        Ok([source_real(life)?, source_real(bombs)?, source_real(ropes)?])
    }

    pub fn can_playtest_action(&self) -> bool {
        self.is_source_edit_mode()
    }

    /// Classic shows the system cursor only while the level editor is in its
    /// normal `EDIT` state; text-entry and confirmation states hide it.
    pub fn is_source_edit_mode(&self) -> bool {
        self.entry.is_none() && self.confirmation.is_none()
    }

    fn confirm(&mut self, confirmation: Confirmation) {
        self.cancel_pointer();
        self.confirmation = Some(confirmation);
        self.state.previews.room_instance_destroyed();
        self.status.clear();
    }

    fn restart_document(&mut self, filename_field: Field) {
        let context = self.state.previews.context;
        let rng = self.state.previews.rng.clone();
        let palette_progress = self.palette_progress;
        *self = Self::with_source_rng(context, rng);
        self.set_palette_progress(palette_progress);
        self.begin_entry(filename_field, String::new());
    }

    fn complete_confirmation(&mut self) -> EditorCommand {
        match self.confirmation {
            Some(Confirmation::Exit) => {
                self.restart_document(Field::Name);
                EditorCommand::Back
            }
            Some(Confirmation::New) => {
                // Classic restarts into the filename prompt: an existing name
                // opens that level, while a new name starts a blank document.
                self.restart_document(Field::OpenName);
                EditorCommand::None
            }
            None => EditorCommand::None,
        }
    }

    /// Only the host's successful persistence result may finish a Y response.
    pub fn saved(&mut self) -> EditorCommand {
        self.complete_confirmation()
    }

    /// The authored editor room is recreated from test.tmp on actual return.
    /// Focus changes only cancel input and must not recreate preview objects.
    pub fn return_from_playtest(&mut self) {
        if let Some((document, starting_inventory)) = self.play_snapshot.take() {
            self.state = self.document_state(
                document,
                starting_inventory,
                self.level_name().to_owned(),
                PreviewContext::default(),
                self.source_rng().clone(),
            );
            self.entry = None;
            self.confirmation = None;
            self.cursor = None;
            // rLevelEditor is nonpersistent and reopens at its source view
            // origin when the test level returns.
            self.pan = [0.0, 0.0];
            self.cancel_pointer();
        }
    }
    fn document_state(
        &self,
        level: Level,
        inventory: [String; 3],
        name: String,
        context: PreviewContext,
        rng: spelunky_core::Rng,
    ) -> EditorState {
        let mut state = EditorState::with_source_rng(level, context, rng);
        state.set_palette_progress(self.palette_progress);
        state.set_raw_starting_inventory(inventory);
        state.set_document_name_for_load(name);
        state
    }

    #[cfg(test)]
    pub fn pointer(&mut self, x: f32, y: f32, left: bool, right: bool) -> EditorCommand {
        self.step_with_pointer(Some(PointerSample { x, y, left, right }))
    }
    pub fn stage_pointer(&mut self, x: f32, y: f32, left: bool, right: bool) -> EditorCommand {
        let pointer = PointerSample { x, y, left, right };
        self.pointer_sample = Some(pointer);
        // Modern palette/New chrome retains edge-driven interaction; map edits
        // belong exclusively to the source fixed Step, including stationary holds.
        if !map_contains(x, y) {
            self.pointer_step(pointer)
        } else {
            // Classic's button Mouse Leave events clear the pressed sprite
            // immediately, even though map editing is sampled only at the
            // fixed source Step. Do not let a held drag leave and re-enter a
            // button between source ticks and turn into a click on release.
            self.armed_button = None;
            EditorCommand::None
        }
    }

    /// Stop using the last in-view sample when the pointer exits the window.
    /// Keep the left-button latch so re-entry while held cannot arm a button.
    pub fn pointer_leave(&mut self) {
        self.armed_button = None;
        self.cursor = None;
        self.pointer_sample = None;
    }

    pub fn source_tick(&mut self) -> EditorCommand {
        let command = self.step_with_pointer(self.pointer_sample);
        if self.source_error() == Some(preview::PreviewSourceError::MissingGameClock) {
            self.status = "SOURCE ERROR: oGame.time IS UNAVAILABLE".into();
        }
        command
    }

    fn step_with_pointer(&mut self, pointer: Option<PointerSample>) -> EditorCommand {
        if let Some(pointer) = pointer {
            self.pan_to_pointer_edge(pointer.x, pointer.y);
        }
        self.state.previews.step_effects(Vec2::new(
            16.0 + f64::from(self.pan[0]) * 16.0,
            16.0 + f64::from(self.pan[1]) * 16.0,
        ));
        let command = pointer.map_or(EditorCommand::None, |pointer| self.pointer_step(pointer));
        self.state.previews.finish_source_frame();
        command
    }
    fn pan_to_pointer_edge(&mut self, x: f32, y: f32) {
        if !self.is_source_edit_mode() || !map_contains(x, y) {
            return;
        }
        // Classic moves the room camera four source pixels per 30 Hz editor
        // step when the cursor enters the outer 16-pixel band. The editor
        // preview is half size, so that is a quarter tile.
        const CAMERA_STEP_TILES: f32 = 0.25;
        if x > MAP_RIGHT - CELL {
            self.pan[0] = (self.pan[0] + CAMERA_STEP_TILES).min((LEVEL_WIDTH - COLS) as f32);
        } else if x < CELL {
            self.pan[0] = (self.pan[0] - CAMERA_STEP_TILES).max(0.0);
        }
        if y > MAP_BOTTOM - CELL {
            self.pan[1] = (self.pan[1] + CAMERA_STEP_TILES).min((LEVEL_HEIGHT - ROWS) as f32);
        } else if y < MAP_Y + CELL {
            self.pan[1] = (self.pan[1] - CAMERA_STEP_TILES).max(0.0);
        }
    }
    fn pointer_step(
        &mut self,
        PointerSample { x, y, left, right }: PointerSample,
    ) -> EditorCommand {
        let pressed = left && !self.pointer_left;
        let released = !left && self.pointer_left;
        self.pointer_left = left;
        if !x.is_finite() || !y.is_finite() {
            return EditorCommand::None;
        }
        let cell = map_contains(x, y).then(|| {
            (
                (x / CELL + self.pan[0]).floor() as usize,
                ((y - MAP_Y) / CELL + self.pan[1]).floor() as usize,
            )
        });
        self.cursor = cell;
        if !self.is_source_edit_mode() {
            return EditorCommand::None;
        }
        let button = ToolbarButton::at_pointer(x, y, self.button_y());
        if pressed {
            self.armed_button = button;
        } else if self.armed_button != button {
            self.armed_button = None;
        }
        if released && let Some(button) = self.armed_button.take() {
            return match button {
                ToolbarButton::New => {
                    self.confirm(Confirmation::New);
                    EditorCommand::None
                }
                ToolbarButton::Edit => {
                    self.begin_metadata_wizard();
                    EditorCommand::None
                }
                ToolbarButton::Test => self.playtest(),
            };
        }
        if button.is_some() {
            return EditorCommand::None;
        }
        if let Some((col, row)) = cell {
            // The source Step edits only the sampled cursor cell.
            let result = if left {
                self.state.paint(col, row)
            } else if right {
                self.state.erase(col, row)
            } else {
                Ok(())
            };
            if let Err(error) = result {
                self.status = error;
            }
        } else if left
            && (PALETTE_X..PALETTE_RIGHT).contains(&x)
            && (MAP_Y..MAP_BOTTOM).contains(&y)
        {
            let row = ((y - MAP_Y) / PALETTE_STEP) as usize;
            let index = row * PALETTE_COLS + ((x - PALETTE_X) / PALETTE_STEP) as usize;
            if let Some(&tile) = self.state.palette.get(index) {
                self.state.selected_tile = tile;
            }
        }
        EditorCommand::None
    }

    fn button_y(&self) -> f32 {
        if self.pan[1] == 0.0 {
            BUTTON_BOTTOM_Y
        } else {
            BUTTON_TOP_Y
        }
    }

    pub fn draw(&self, atlas: &Atlas, quads: &mut Vec<DrawQuad>) {
        let mut ui = Panel::new(quads, atlas);
        ui.rect([0.0, 0.0, 320.0, 240.0], [0.025, 0.025, 0.035, 1.0]);
        ui.scaled(
            &format!("EDITOR: {}", self.source_display_name()),
            [3.0, 2.0],
            0.75,
            GOLD,
        );
        if self.pan[1] == 0.0 {
            ui.scaled(
                "CTRL N NEW  CTRL S SAVE  CTRL+E EXPORT  CTRL+I IMPORT  CTRL+D FOLDER",
                [3.0, 12.0],
                0.5,
                WHITE,
            );
            ui.scaled(
                "F5 PLAY  1-4 GROUP  A/S TILE  E TEXT  L LINK",
                [3.0, 21.0],
                0.5,
                WHITE,
            );
        }
        self.draw_map(atlas, &mut ui);
        for (index, &tile) in self.state.palette.iter().enumerate() {
            let x = PALETTE_X + (index % PALETTE_COLS) as f32 * PALETTE_STEP;
            let y = MAP_Y + (index / PALETTE_COLS) as f32 * PALETTE_STEP;
            if tile == self.state.selected_tile {
                ui.rect([x - 1.0, y - 1.0, PALETTE_STEP, PALETTE_STEP], GOLD);
            }
            ui.rect([x, y, 8.0, 8.0], [0.15, 0.15, 0.16, 1.0]);
            draw_tile(ui.quads, atlas, tile, x, y, 8.0);
        }
        let label = tile_spawn_specs(self.state.selected_tile)
            .first()
            .map_or("ERASER", |spawn| spawn.object);
        if self.is_source_edit_mode() {
            let button_y = self.button_y();
            for button in ToolbarButton::DRAW_ORDER {
                let sprite = button.sprite(self.armed_button == Some(button));
                if let Some(frame) = atlas.sprite(sprite, 0.0) {
                    let pos = [button.horizontal_bounds().start, button_y];
                    ui.quads.push(sprite_quad(frame, pos, 1.0));
                }
            }
        }
        ui.scaled(
            &format!("{}  PAN {:.2},{:.2}", label, self.pan[0], self.pan[1]),
            [38.0, 207.0],
            0.5,
            GOLD,
        );
        ui.scaled(
            "CTRL Z/Y UNDO/REDO  PGUP/DN TILE  ESC EXIT",
            [38.0, 218.0],
            0.5,
            WHITE,
        );
        let status = |limit| {
            self.status
                .char_indices()
                .nth(limit)
                .map_or(self.status.as_str(), |(end, _)| &self.status[..end])
        };
        ui.scaled(status(62), [3.0, 229.0], 0.5, WHITE);
        if let Some(confirmation) = self.confirmation {
            ui.rect([6.0, 88.0, 308.0, 88.0], [0.02, 0.02, 0.03, 0.98]);
            ui.label("SAVE LEVEL? (Y/N)", [92.0, 103.0], WHITE);
            let escape = if confirmation == Confirmation::Exit {
                "ESC CANCEL"
            } else {
                "ESC RETURN TO TITLE"
            };
            ui.scaled(escape, [72.0, 119.0], 0.75, WHITE);
            let mut y = 134.0;
            for (object, warning) in [
                ("oEntrance", "WARNING: NO ENTRANCE!"),
                ("oExit", "WARNING: NO EXIT!"),
            ] {
                if !self
                    .state
                    .previews
                    .draw_instances()
                    .any(|instance| instance.object == object)
                {
                    ui.scaled(warning, [72.0, y], 0.75, GOLD);
                    y += 10.0;
                }
            }
        }
        if let Some(entry) = &self.entry {
            ui.rect([4.0, 70.0, 312.0, 94.0], [0.02, 0.02, 0.04, 1.0]);
            ui.scaled(entry.field.label(), [10.0, 78.0], 0.65, GOLD);
            let start = entry
                .value
                .char_indices()
                .rev()
                .nth(47)
                .map_or(0, |(i, _)| i);
            let value = &entry.value[start..];
            ui.rect(
                [9.0, 95.0, 301.0, 21.0],
                if entry.replace {
                    [0.12, 0.22, 0.3, 1.0]
                } else {
                    [0.1, 0.1, 0.13, 1.0]
                },
            );
            ui.scaled(&format!("{value}|"), [11.0, 100.0], 0.6, WHITE);
            ui.scaled(entry.help(), [10.0, 126.0], 0.5, WHITE);
            ui.scaled(status(60), [10.0, 145.0], 0.5, GOLD);
        }
    }

    fn draw_map(&self, atlas: &Atlas, ui: &mut Panel<'_>) {
        let [fractional_x, fractional_y] = self.pan.map(|offset| offset.fract() * CELL);
        for sy in 0..=ROWS {
            let y = MAP_Y + sy as f32 * CELL - fractional_y;
            for sx in 0..=COLS {
                let x = sx as f32 * CELL - fractional_x;
                if let Some(rect) = map_intersection([x, y, CELL - 0.25, CELL - 0.25]) {
                    ui.rect(rect, [0.12, 0.11, 0.10, 1.0]);
                }
            }
        }
        let draw_map_sprite = |ui: &mut Panel<'_>, sprite: &str, animation, pos| {
            let Some(frame) = atlas.sprite(sprite, animation) else {
                return;
            };
            let mut quad = sprite_quad(frame, pos, MAP_SCALE);
            if clip_to_map(&mut quad) {
                ui.quads.push(quad);
            }
        };
        for instance in self.state.previews.draw_instances() {
            let pos = [
                ((instance.pos.x - 16.0) / 16.0 - f64::from(self.pan[0])) as f32 * CELL,
                MAP_Y + ((instance.pos.y - 16.0) / 16.0 - f64::from(self.pan[1])) as f32 * CELL,
            ];
            draw_map_sprite(ui, instance.sprite, instance.animation(), pos);
            if !instance.text.is_empty() {
                let start = ui.quads.len();
                ui.scaled(&instance.text, pos, MAP_SCALE, WHITE);
                ui.quads
                    .extract_if(start.., |quad| !clip_to_map(quad))
                    .for_each(drop);
            }
        }
        if let Some([x, y]) = self.visible_cursor() {
            if let Some(sprite) = editor_icon(self.state.selected_tile) {
                draw_map_sprite(ui, sprite, 0.0, [x, y]);
            }
            for edge in [
                [x, y, CELL, 0.5],
                [x, y, 0.5, CELL],
                [x, y + CELL - 0.5, CELL, 0.5],
                [x + CELL - 0.5, y, 0.5, CELL],
            ] {
                if let Some(rect) = map_intersection(edge) {
                    ui.rect(rect, GOLD);
                }
            }
        }
    }

    fn visible_cursor(&self) -> Option<[f32; 2]> {
        let (column, row) = self.cursor.filter(|_| self.is_source_edit_mode())?;
        let x = (column as f32 - self.pan[0]) * CELL;
        let y = MAP_Y + (row as f32 - self.pan[1]) * CELL;
        map_intersection([x, y, CELL, CELL]).map(|_| [x, y])
    }
}

fn file_name(name: &str) -> Result<String, String> {
    crate::editor_io::relative_level_filename(name)
        .map_err(|_| "ENTER A VALID RELATIVE FILE NAME".into())
}

// Restore the final extension removed by catalog indexing, including for keys like `room.lvl`.
fn catalog_filename(key: &str) -> String {
    format!("{key}.lvl")
}

fn sprite_quad(frame: AtlasFrame, [x, y]: [f32; 2], scale: f32) -> DrawQuad {
    DrawQuad {
        rect: [
            x - frame.origin[0] * scale,
            y - frame.origin[1] * scale,
            frame.size[0] * scale,
            frame.size[1] * scale,
        ],
        uv: frame.uv,
        color: WHITE,
        ..DrawQuad::default()
    }
}

fn map_intersection([x, y, width, height]: [f32; 4]) -> Option<[f32; 4]> {
    let left = x.max(0.0);
    let top = y.max(MAP_Y);
    let right = (x + width).min(MAP_RIGHT);
    let bottom = (y + height).min(MAP_BOTTOM);
    (left < right && top < bottom).then_some([left, top, right - left, bottom - top])
}

fn clip_to_map(quad: &mut DrawQuad) -> bool {
    let [x, y, width, height] = quad.rect;
    let Some(rect) = map_intersection(quad.rect) else {
        return false;
    };
    if rect == quad.rect {
        return true;
    }
    quad.uv = [
        quad.uv[0] + (rect[0] - x) / width * quad.uv[2],
        quad.uv[1] + (rect[1] - y) / height * quad.uv[3],
        rect[2] / width * quad.uv[2],
        rect[3] / height * quad.uv[3],
    ];
    quad.rect = rect;
    true
}

fn draw_tile(quads: &mut Vec<DrawQuad>, atlas: &Atlas, tile: char, x: f32, y: f32, size: f32) {
    if tile == '0' {
        return;
    }
    if let Some(frame) = preview::preview_sprite(tile).and_then(|sprite| atlas.sprite(sprite, 0.0))
    {
        quads.push(DrawQuad {
            rect: [x, y, size, size],
            uv: frame.uv,
            color: WHITE,
            ..DrawQuad::default()
        });
    } else {
        text(quads, atlas, &tile.to_string(), x, y, 0.65, GOLD);
    }
}

#[cfg(test)]
mod tests;
