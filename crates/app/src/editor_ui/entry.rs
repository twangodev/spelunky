use super::{EditorCommand, EditorUi};
use spelunky_core::{Vec2, editor::EditorState, level::source_real};
use winit::keyboard::KeyCode;

const MAX_RECORD_CHARACTERS: usize = 38;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RecordKind {
    Sign,
    Door,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Field {
    OpenName,
    Author,
    Music,
    Life,
    Bombs,
    Ropes,
    Next,
    Name,
    Sign(u64),
    Link(u64),
}
impl Field {
    fn is_record(self) -> bool {
        matches!(self, Self::Sign(_) | Self::Link(_))
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::OpenName => "EDIT LEVEL FILE NAME",
            Self::Author => "AUTHOR",
            Self::Music => "MUSIC: LUSH/ICE/TEMPLE/BOSS (ELSE CAVE)",
            Self::Life => "STARTING LIFE (1-99)",
            Self::Bombs => "STARTING BOMBS (0-99)",
            Self::Ropes => "STARTING ROPES (0-99)",
            Self::Next => "NEXT LEVEL FILE OR NONE",
            Self::Name => "LEVEL FILE NAME",
            Self::Sign(..) => "SIGN MESSAGE",
            Self::Link(..) => "DOOR TARGET FILE",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EntryFlow {
    Single,
    Tabbed,
    Wizard,
}

pub(super) struct Entry {
    pub(super) field: Field,
    pub(super) value: String,
    pub(super) replace: bool,
    flow: EntryFlow,
}

impl Entry {
    pub(super) fn help(&self) -> &'static str {
        match (self.field, self.flow) {
            (Field::OpenName, _) => "ENTER OPEN OR CREATE   ESC TITLE",
            (_, EntryFlow::Tabbed) => "ENTER APPLY  TAB NEXT FIELD  ESC CANCEL",
            _ => "ENTER APPLY  ESC CANCEL",
        }
    }

    fn erase(&mut self) {
        if self.replace {
            self.clear_selection();
        } else {
            self.value.pop();
        }
    }

    fn append_typed_text(&mut self, text: &str) {
        let mut characters = text.chars().filter_map(classic_editor_character).peekable();
        if characters.peek().is_none() {
            return;
        }
        self.clear_selection();
        if self.field.is_record() {
            let remaining = MAX_RECORD_CHARACTERS.saturating_sub(self.value.chars().count());
            self.value.extend(characters.take(remaining));
        } else {
            self.value.extend(characters);
        }
    }

    fn clear_selection(&mut self) {
        if self.replace {
            self.value.clear();
            self.replace = false;
        }
    }

    fn apply_metadata(&self, state: &mut EditorState) -> Result<(), String> {
        if self.value.is_empty() {
            let name = match self.field {
                Field::Author => "AUTHOR",
                Field::Music => "MUSIC",
                Field::Next => "NEXT LEVEL",
                _ => "STARTING VALUE",
            };
            return Err(format!("{name} CANNOT BE EMPTY"));
        }

        let mut level = state.level.clone();
        let mut inventory = state.raw_starting_inventory().clone();
        let [life, bombs, ropes] = &mut inventory;
        let (text, starting_amount) = match self.field {
            Field::Author => (&mut level.author, None),
            Field::Music => (&mut level.music, None),
            Field::Next => (&mut level.next_level, None),
            Field::Life => (life, Some((&mut level.starting_life, 1.0))),
            Field::Bombs => (bombs, Some((&mut level.starting_bombs, 0.0))),
            Field::Ropes => (ropes, Some((&mut level.starting_ropes, 0.0))),
            _ => unreachable!("only metadata fields can be applied"),
        };
        text.clone_from(&self.value);
        // Invalid inventory stays in the saved text and raises real() at F5.
        if let Some((amount, minimum)) = starting_amount
            && let Ok(value) = source_real(text)
        {
            *amount = value.floor().clamp(minimum, 99.0) as i32;
        }
        state.replace_level_and_raw_starting_inventory(level, inventory);
        Ok(())
    }
}

impl EditorUi {
    pub fn begin_open_level_name(&mut self, value: String) {
        self.status.clear();
        self.begin_entry(Field::OpenName, value);
    }

    pub(super) fn entry_key(
        &mut self,
        key: KeyCode,
        typed: Option<&str>,
        control: bool,
    ) -> EditorCommand {
        let Some(entry) = self.entry.as_mut() else {
            return EditorCommand::None;
        };
        match key {
            KeyCode::Escape => {
                let stays_in_editor = entry.field.is_record();
                self.entry = None;
                if !stays_in_editor {
                    return EditorCommand::Back;
                }
            }
            KeyCode::Enter | KeyCode::NumpadEnter if entry.field == Field::OpenName => {
                if !entry.value.is_empty() {
                    let name = std::mem::take(&mut entry.value);
                    self.entry = None;
                    return EditorCommand::OpenLevel { name };
                }
            }
            KeyCode::Tab if entry.flow != EntryFlow::Tabbed => {}
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Tab => {
                let (field, flow) = (entry.field, entry.flow);
                self.commit_entry();
                if self.entry.is_none() {
                    self.advance_metadata(field, flow, key);
                }
            }
            KeyCode::Backspace | KeyCode::Delete => entry.erase(),
            KeyCode::KeyA if control => entry.replace = true,
            _ if !control && let Some(text) = typed => entry.append_typed_text(text),
            _ => {}
        }
        EditorCommand::None
    }

    pub(super) fn begin_entry(&mut self, field: Field, value: String) {
        let flow = if field == Field::OpenName || field.is_record() {
            EntryFlow::Single
        } else {
            EntryFlow::Tabbed
        };
        self.begin_entry_in_flow(field, value, flow);
    }

    fn begin_entry_in_flow(&mut self, field: Field, value: String, flow: EntryFlow) {
        self.state.previews.room_instance_destroyed();
        self.entry = Some(Entry {
            field,
            value,
            replace: flow != EntryFlow::Wizard && matches!(field, Field::Name | Field::OpenName),
            flow,
        });
    }

    fn metadata_fields(&self) -> [(Field, &str); 6] {
        let level = &self.state.level;
        let [life, bombs, ropes] = self.state.raw_starting_inventory();
        [
            (Field::Author, &level.author),
            (Field::Music, &level.music),
            (Field::Life, life),
            (Field::Bombs, bombs),
            (Field::Ropes, ropes),
            (Field::Next, &level.next_level),
        ]
    }

    pub(super) fn begin_tabbed_metadata(&mut self) {
        let (field, value) = self.metadata_fields()[0];
        self.begin_entry(field, value.to_owned());
    }

    pub(super) fn begin_metadata_wizard(&mut self) {
        let stem = self.document_stem().to_owned();
        self.begin_entry_in_flow(Field::Name, stem, EntryFlow::Wizard);
    }

    fn advance_metadata(&mut self, field: Field, flow: EntryFlow, key: KeyCode) {
        let fields = self.metadata_fields();
        let current = fields.iter().position(|&(candidate, _)| candidate == field);
        let next = match (flow, key) {
            (EntryFlow::Tabbed, KeyCode::Tab) => (current.unwrap_or_default() + 1) % fields.len(),
            (EntryFlow::Wizard, KeyCode::Enter | KeyCode::NumpadEnter) => {
                current.map_or(0, |i| i + 1)
            }
            _ => return,
        };
        if let Some(&(field, value)) = fields.get(next) {
            self.begin_entry_in_flow(field, value.to_owned(), flow);
        }
    }

    pub(super) fn record_at_cursor(&mut self, filter: Option<RecordKind>) {
        let Some((x, y)) = self.cursor else {
            self.status = "POINT AT A SIGN OR DOOR FIRST".into();
            return;
        };
        // E in the original selects the first precise preview, then checks its
        // type. It must not search behind an overlapping unrelated object.
        let point = Vec2::new(24.0 + x as f64 * 16.0, 28.0 + y as f64 * 16.0);
        let previews = &self.state.previews;
        let Some(instance) = previews
            .at_point(point, "oDrawnSprite")
            .and_then(|id| previews.instance(id))
        else {
            return;
        };
        let field = if instance.is_door() && filter != Some(RecordKind::Sign) {
            Field::Link(instance.id)
        } else if instance.is_sign() && filter != Some(RecordKind::Door) {
            Field::Sign(instance.id)
        } else {
            self.status = "POINT AT A SIGN OR DOOR FIRST".into();
            return;
        };
        self.begin_entry(field, instance.text.clone());
    }

    pub(super) fn commit_entry(&mut self) {
        let Some(entry) = &self.entry else {
            return;
        };
        let result = match entry.field {
            Field::OpenName => return,
            Field::Name => crate::editor_io::editor_entered_level_filename(&entry.value)
                .map(|name| self.state.rename_document(name)),
            Field::Sign(id) | Field::Link(id) => {
                self.state.set_preview_text(id, entry.value.clone())
            }
            _ => entry.apply_metadata(&mut self.state),
        };
        match result {
            Ok(()) => {
                self.entry = None;
                self.status = "UPDATED. CTRL+Z TO UNDO".into();
            }
            Err(error) => self.status = error,
        }
    }

    pub(super) fn source_display_name(&self) -> String {
        match &self.entry {
            Some(entry) if entry.field == Field::OpenName => &entry.value,
            _ => self.document_stem(),
        }
        .to_ascii_uppercase()
    }

    fn document_stem(&self) -> &str {
        let name = self.level_name();
        crate::editor_io::level_stem(name).unwrap_or(name)
    }
}

fn classic_editor_character(ch: char) -> Option<char> {
    // Classic scrGetChar maps virtual key 191 to '?' regardless of Shift.
    crate::editor_io::classic_level_text_character(if ch == '/' { '?' } else { ch })
}
