use super::{EditorCommand, EditorUi};
use spelunky_core::{Vec2, level::source_real};
use winit::keyboard::KeyCode;

const METADATA_FIELDS: [Field; 6] = [
    Field::Author,
    Field::Music,
    Field::Life,
    Field::Bombs,
    Field::Ropes,
    Field::Next,
];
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

#[derive(Clone)]
pub(super) struct Entry {
    pub(super) field: Field,
    pub(super) value: String,
    pub(super) replace: bool,
}

impl Entry {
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
}

impl EditorUi {
    /// Begin Classic's F2 filename prompt. Enter asks the host to open the
    /// named catalog entry, or to keep editing a blank document under that
    /// name when no entry exists.
    pub fn begin_open_level_name(&mut self, value: String) {
        self.status.clear();
        self.metadata_wizard_step = None;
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
                    self.metadata_wizard_step = None;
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
            KeyCode::Enter | KeyCode::NumpadEnter => {
                self.commit_entry();
                if self.entry.is_none()
                    && let Some(step) = self.metadata_wizard_step
                {
                    self.advance_metadata_wizard(step);
                }
            }
            // Classic sign/door prompts and the mouse Edit flow ignore Tab.
            KeyCode::Tab if self.metadata_wizard_step.is_none() && !entry.field.is_record() => {
                self.commit_entry();
                if self.entry.is_none() {
                    self.metadata_tab_index = (self.metadata_tab_index + 1) % METADATA_FIELDS.len();
                    self.begin_metadata_field(METADATA_FIELDS[self.metadata_tab_index]);
                }
            }
            KeyCode::Tab => {}
            KeyCode::Backspace | KeyCode::Delete => entry.erase(),
            KeyCode::KeyA if control => entry.replace = true,
            _ if !control => {
                if let Some(text) = typed {
                    entry.append_typed_text(text);
                }
            }
            _ => {}
        }
        EditorCommand::None
    }

    pub(super) fn begin_entry(&mut self, field: Field, value: String) {
        self.stroke = None;
        self.state.previews.room_instance_destroyed();
        self.entry = Some(Entry {
            field,
            value,
            // Classic appends typed characters and removes one at a time in
            // existing metadata, sign, and door strings. The host filename
            // prompt keeps its select-on-first-input convenience.
            replace: matches!(field, Field::Name | Field::OpenName),
        });
    }

    pub(super) fn begin_tabbed_metadata(&mut self) {
        self.metadata_wizard_step = None;
        self.metadata_tab_index = 0;
        self.begin_metadata_field(METADATA_FIELDS[0]);
    }

    pub(super) fn begin_metadata_wizard(&mut self) {
        self.metadata_wizard_step = Some(0);
        let stem = level_name_stem(self.level_name()).to_owned();
        self.begin_entry(Field::Name, stem);
        // The mouse Edit flow edits the current name one character at a time.
        if let Some(entry) = self.entry.as_mut() {
            entry.replace = false;
        }
    }

    fn advance_metadata_wizard(&mut self, step: usize) {
        if let Some(&field) = METADATA_FIELDS.get(step) {
            self.metadata_wizard_step = Some(step + 1);
            self.begin_metadata_field(field);
        } else {
            self.metadata_wizard_step = None;
        }
    }

    fn begin_metadata_field(&mut self, field: Field) {
        let level = &self.state.level;
        let [life, bombs, ropes] = self.state.raw_starting_inventory();
        let value = match field {
            Field::Author => &level.author,
            Field::Music => &level.music,
            Field::Life => life,
            Field::Bombs => bombs,
            Field::Ropes => ropes,
            Field::Next => &level.next_level,
            _ => unreachable!("only metadata fields can be selected"),
        };
        self.begin_entry(field, value.clone());
    }

    pub(super) fn record_at_cursor(&mut self, filter: Option<RecordKind>) {
        let Some((x, y)) = self.cursor else {
            self.status = "POINT AT A SIGN OR DOOR FIRST".into();
            return;
        };
        // E in the original selects the first precise preview, then checks its
        // type. It must not search behind an overlapping unrelated object.
        let point = Vec2::new(24.0 + x as f64 * 16.0, 28.0 + y as f64 * 16.0);
        let Some(instance) = self
            .state
            .previews
            .at_point(point, "oDrawnSprite")
            .and_then(|id| self.state.previews.instance(id))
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
        let Some(entry) = self.entry.take() else {
            return;
        };
        let result = match entry.field {
            Field::OpenName => {
                self.entry = Some(entry);
                return;
            }
            Field::Name => crate::editor_io::editor_entered_level_filename(&entry.value)
                .map(|name| self.state.rename_document(name)),
            Field::Sign(id) | Field::Link(id) => {
                self.state.set_preview_text(id, entry.value.clone())
            }
            _ => self.apply_metadata(&entry),
        };
        match result {
            Ok(()) => self.status = "UPDATED. CTRL+Z TO UNDO".into(),
            Err(error) => {
                self.status = error;
                self.entry = Some(entry);
            }
        }
    }

    fn apply_metadata(&mut self, entry: &Entry) -> Result<(), String> {
        if entry.value.is_empty() {
            let name = match entry.field {
                Field::Author => "AUTHOR",
                Field::Music => "MUSIC",
                Field::Next => "NEXT LEVEL",
                _ => "STARTING VALUE",
            };
            return Err(format!("{name} CANNOT BE EMPTY"));
        }

        let mut level = self.state.level.clone();
        let mut inventory = self.state.raw_starting_inventory().clone();
        let [life, bombs, ropes] = &mut inventory;
        let (text, starting_amount) = match entry.field {
            Field::Author => (&mut level.author, None),
            Field::Music => (&mut level.music, None),
            Field::Next => (&mut level.next_level, None),
            Field::Life => (life, Some((&mut level.starting_life, 1.0))),
            Field::Bombs => (bombs, Some((&mut level.starting_bombs, 0.0))),
            Field::Ropes => (ropes, Some((&mut level.starting_ropes, 0.0))),
            _ => unreachable!("only metadata fields can be applied"),
        };
        text.clone_from(&entry.value);
        // Invalid inventory stays in the saved text and raises real() at F5.
        if let Some((amount, minimum)) = starting_amount
            && let Ok(value) = source_real(text)
        {
            *amount = value.floor().clamp(minimum, 99.0) as i32;
        }
        self.state
            .replace_level_and_raw_starting_inventory(level, inventory);
        Ok(())
    }

    pub(super) fn source_display_name(&self) -> String {
        if let Some(entry) = self
            .entry
            .as_ref()
            .filter(|entry| matches!(entry.field, Field::OpenName))
        {
            return entry.value.to_ascii_uppercase();
        }
        level_name_stem(self.level_name()).to_ascii_uppercase()
    }

    pub(super) fn entry_help(&self, field: Field) -> &'static str {
        if matches!(field, Field::OpenName) {
            "ENTER OPEN OR CREATE   ESC TITLE"
        } else if self.metadata_wizard_step.is_some() || field.is_record() {
            "ENTER APPLY  ESC CANCEL"
        } else {
            "ENTER APPLY  TAB NEXT FIELD  ESC CANCEL"
        }
    }
}

fn level_name_stem(name: &str) -> &str {
    if name.to_ascii_lowercase().ends_with(".lvl") {
        &name[..name.len() - 4]
    } else {
        name
    }
}

fn classic_editor_character(ch: char) -> Option<char> {
    if ch.is_ascii_alphabetic() {
        Some(ch.to_ascii_uppercase())
    } else if ch == '/' {
        // Classic scrGetChar maps virtual key 191 to '?' regardless of Shift.
        // Browser/native text input reports the unshifted key as '/', so map
        // that text back to the source editor's character in every field.
        Some('?')
    } else if ch.is_ascii_digit()
        || matches!(
            ch,
            ' ' | '!' | '@' | '$' | '%' | '&' | '(' | ')' | '.' | '?'
        )
    {
        Some(ch)
    } else {
        None
    }
}
