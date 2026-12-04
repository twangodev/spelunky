//! Read and write Classic's custom level text and legacy port encodings.

use super::{DEFAULT_STARTING_INVENTORY, EMPTY_SOURCE_CELL, LEVEL_HEIGHT, LEVEL_WIDTH, Level};
use std::{borrow::Cow, ops::Range};

const INVENTORY_START: usize = LEVEL_HEIGHT + 2;
const METADATA_END: usize = LEVEL_HEIGHT + 6;
// GM8 arrays allow indices 0 through 32,000, including unused exit/sign records.
const MAX_LEVEL_RECORDS: usize = 32_001;
const CLASSIC_CP1252_TRAILER: &[u8] = b"\n#SPelunky-Rust-Encoding=Windows-1252";

/// Decode a `.lvl` using Classic's Windows-1252 text format, accepting
/// the port's UTF-8 BOM and legacy Windows-1252 marker.
pub fn decode_classic_text_bytes(bytes: &[u8]) -> Cow<'_, str> {
    if let Some(text) = decode_legacy_marked_level(bytes) {
        return text;
    }
    if let Some(text) = bytes
        .strip_prefix(b"\xef\xbb\xbf")
        .and_then(|utf8| std::str::from_utf8(utf8).ok())
    {
        return Cow::Borrowed(text);
    }
    encoding_rs::WINDOWS_1252
        .decode_without_bom_handling(bytes)
        .0
}

fn decode_legacy_marked_level(bytes: &[u8]) -> Option<Cow<'_, str>> {
    let unmarked = bytes.strip_suffix(CLASSIC_CP1252_TRAILER)?;
    if unmarked.is_ascii() {
        return None;
    }

    // The marker can also be the text of the last declared sign.
    let (full_text, _) = encoding_rs::WINDOWS_1252.decode_without_bom_handling(bytes);
    let marker_is_record = {
        let lines = normalized_level_lines(&full_text);
        declared_records_end(&lines) == Some(lines.len())
    };
    if marker_is_record {
        return Some(full_text);
    }

    let utf8 = std::str::from_utf8(unmarked).ok()?;
    let utf8 = utf8.strip_prefix('\u{feff}').unwrap_or(utf8);
    declared_records_end(&normalized_level_lines(utf8))?;
    Some(
        encoding_rs::WINDOWS_1252
            .decode_without_bom_handling(unmarked)
            .0,
    )
}

pub use decode_classic_text_bytes as decode_classic_level_file_bytes;

/// Split decoded level text at LF, remove carriage returns, and pad missing metadata rows.
pub fn classic_level_lines(text: &str) -> Vec<String> {
    normalized_level_lines(text)
        .into_iter()
        .map(Cow::into_owned)
        .collect()
}

fn normalized_level_lines(text: &str) -> Vec<Cow<'_, str>> {
    let mut lines: Vec<_> = text
        .split('\n')
        .map(|line| {
            let line = line.trim_matches('\r');
            if line.contains('\r') {
                Cow::Owned(line.replace('\r', ""))
            } else {
                Cow::Borrowed(line)
            }
        })
        .collect();
    if lines.len() < METADATA_END {
        lines.resize(METADATA_END, Cow::Borrowed(""));
    }
    lines
}

fn declared_records_end(lines: &[Cow<'_, str>]) -> Option<usize> {
    let (_, signs) = record_ranges(lines).ok()?;
    let end = signs.end;
    (end <= lines.len()).then_some(end)
}

/// Encode `.lvl` text in Classic's Windows-1252 format. The source editor
/// writes text files without an encoding marker, so silently replacing a
/// character would make an exported level lose metadata when reopened.
pub fn encode_classic_text_bytes(text: &str) -> Result<Vec<u8>, String> {
    let (bytes, _, had_errors) = encoding_rs::WINDOWS_1252.encode(text);
    if had_errors {
        return Err(
            "Level text contains characters that Classic's Windows-1252 format cannot represent"
                .into(),
        );
    }
    Ok(bytes.into_owned())
}

pub use encode_classic_text_bytes as encode_classic_level_bytes;

impl Level {
    pub fn parse(text: &str) -> Result<Self, String> {
        Self::parse_lines(&normalized_level_lines(text), InventoryMode::NewRun)
    }

    /// Read a level with the editor's permissive inventory rules.
    /// Classic's `oLoadLevel` opens the editor via `scrLoadLevel(-1)`.
    pub fn parse_for_editor(text: &str) -> Result<Self, String> {
        Self::parse_lines(
            &normalized_level_lines(text),
            InventoryMode::ExistingRunOrEditor,
        )
    }

    /// Read the numeric level and the original life, bomb and rope text in one pass.
    pub fn parse_for_editor_with_inventory(text: &str) -> Result<(Self, [String; 3]), String> {
        let lines = normalized_level_lines(text);
        let level = Self::parse_lines(&lines, InventoryMode::ExistingRunOrEditor)?;
        let inventory = std::array::from_fn(|index| lines[INVENTORY_START + index].to_string());
        Ok((level, inventory))
    }

    /// Parse a linked level using Classic's `scrLoadLevel(-1)` semantics.
    /// Continuations retain the current run inventory, so malformed starting
    /// values do not prevent the linked level from loading.
    pub fn parse_for_linked_load(text: &str) -> Result<Self, String> {
        Self::parse_lines(
            &normalized_level_lines(text),
            InventoryMode::ExistingRunOrEditor,
        )
    }

    fn parse_lines(lines: &[Cow<'_, str>], inventory: InventoryMode) -> Result<Self, String> {
        let mut tiles = vec![EMPTY_SOURCE_CELL; LEVEL_WIDTH * LEVEL_HEIGHT];
        // Classic reads exactly 40 cells per row. Empty source cells stay
        // distinct from an explicit '0' when we serialize the level again.
        for (row, line) in tiles.chunks_exact_mut(LEVEL_WIDTH).zip(lines) {
            for (cell, symbol) in row.iter_mut().zip(line.chars()) {
                *cell = symbol;
            }
        }

        let starting_life = parse_inventory(&lines[INVENTORY_START], 1, inventory)?;
        let starting_bombs = parse_inventory(&lines[INVENTORY_START + 1], 0, inventory)?;
        let starting_ropes = parse_inventory(&lines[INVENTORY_START + 2], 0, inventory)?;
        let (exits, signs) = record_ranges(lines)?;
        Ok(Self {
            tiles,
            author: lines[LEVEL_HEIGHT].to_string(),
            music: lines[LEVEL_HEIGHT + 1].to_string(),
            starting_life,
            starting_bombs,
            starting_ropes,
            next_level: lines[METADATA_END - 1].to_string(),
            exit_targets: read_records(lines, exits),
            signs: read_records(lines, signs),
        })
    }

    /// Emit editor save text using Classic's record count serialization.
    /// Embedded newlines in programmatically supplied metadata become spaces.
    pub fn to_text(&self) -> String {
        let inventory = [
            self.starting_life.clamp(1, 99),
            self.starting_bombs.clamp(0, 99),
            self.starting_ropes.clamp(0, 99),
        ]
        .map(|amount| amount.to_string());
        self.to_editor_text(&inventory)
    }

    /// Serialize the editor's raw life, bomb and rope fields verbatim.
    pub fn to_editor_text(&self, inventory: &[String; 3]) -> String {
        let mut lines = Vec::new();
        for y in 0..LEVEL_HEIGHT {
            let mut row = String::new();
            for x in 0..LEVEL_WIDTH {
                match self.get_tile(x, y) {
                    Some(EMPTY_SOURCE_CELL) => {}
                    Some(c) if !matches!(c, '\n' | '\r') => row.push(c),
                    Some(_) => {}
                    None => row.push('0'),
                }
            }
            lines.push(row);
        }
        lines.extend([one_line(&self.author), one_line(&self.music)]);
        lines.extend(inventory.iter().cloned());
        lines.push(one_line(&self.next_level));
        if self.exit_targets.is_empty() {
            // Both Classic's Y-save and test.tmp writer omit the newline after
            // a zero exit count. The following sign count is therefore parsed
            // as part of the exit count when the level is loaded again.
            lines.push(format!("0{}", self.signs.len()));
        } else {
            lines.push(self.exit_targets.len().to_string());
            lines.extend(self.exit_targets.iter().map(|v| one_line(v)));
            lines.push(self.signs.len().to_string());
        }
        lines.extend(self.signs.iter().map(|v| one_line(v)));
        // No trailing newline: this preserves an empty final record unambiguously.
        lines.join("\n")
    }
}

fn one_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}
/// Converts editor metadata using the behavior of the bundled GM8 runtime.
/// Empty and whitespace-only input becomes zero; malformed nonempty text raises
/// the runtime's `real()` conversion error. The bundled GM8.0 RC executable's
/// `real()` wrapper at VA `0x551200` establishes this behavior.
pub fn source_real(text: &str) -> Result<f64, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(0.0);
    }
    let number = text
        .parse::<f64>()
        .map_err(|_| "Error in function real().".to_owned())?;
    if !number.is_finite() {
        return Err("Error in function real().".to_owned());
    }
    Ok(number)
}

#[derive(Clone, Copy)]
enum InventoryMode {
    NewRun,
    ExistingRunOrEditor,
}

fn parse_inventory(text: &str, min: i32, mode: InventoryMode) -> Result<i32, String> {
    match source_real(text) {
        Ok(value) => Ok(value.floor().clamp(f64::from(min), 99.0) as i32),
        Err(_) if matches!(mode, InventoryMode::ExistingRunOrEditor) => {
            Ok(DEFAULT_STARTING_INVENTORY)
        }
        Err(error) => Err(error),
    }
}

fn record_ranges(lines: &[Cow<'_, str>]) -> Result<(Range<usize>, Range<usize>), String> {
    let exits = record_range(lines, METADATA_END, "exit")?;
    let signs = record_range(lines, exits.end, "sign")?;
    Ok((exits, signs))
}

fn record_range(
    lines: &[Cow<'_, str>],
    count_index: usize,
    name: &str,
) -> Result<Range<usize>, String> {
    let tail = lines.get(count_index..).unwrap_or_default();
    if tail.iter().all(|line| line.is_empty()) {
        return Ok(count_index..count_index);
    }

    let count = parse_count(&tail[0], name)?;
    let start = count_index + 1;
    Ok(start..start + count)
}

fn parse_count(text: &str, name: &str) -> Result<usize, String> {
    let count = source_real(text).map_err(|_| format!("Invalid {name} count"))?;
    // Classic uses `real()` and loops while the integer index is less than
    // this value, so an empty count means zero and a positive fraction reads
    // the next whole number of records.
    let count = if count > 0.0 {
        count.ceil() as usize
    } else {
        0
    };
    if count > MAX_LEVEL_RECORDS {
        return Err(format!("Too many {name} records"));
    }
    // Classic permits unused records. Their count can exceed the number of
    // cells, especially after editing an imported file while preserving its
    // extra records. The source-derived array index bound keeps the allocation
    // bounded even when the file itself has no imposed size limit.
    Ok(count)
}
fn read_records(lines: &[Cow<'_, str>], range: Range<usize>) -> Vec<String> {
    // Classic fills declared records beyond EOF with empty strings.
    range
        .map(|index| {
            lines
                .get(index)
                .map(ToString::to_string)
                .unwrap_or_default()
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::{
        CLASSIC_CP1252_TRAILER, EMPTY_SOURCE_CELL, LEVEL_HEIGHT, Level,
        decode_classic_level_file_bytes, decode_classic_text_bytes, encode_classic_level_bytes,
        encode_classic_text_bytes, parse_count,
    };

    #[test]
    fn classic_text_encoding_roundtrips_windows_1252_and_rejects_lossy_text() {
        let text = "Café – €";
        let encoded = encode_classic_text_bytes(text).unwrap();
        assert_eq!(encoded, [b'C', b'a', b'f', 0xe9, b' ', 0x96, b' ', 0x80]);
        assert_eq!(decode_classic_text_bytes(&encoded), text);
        assert!(encode_classic_text_bytes("emoji 🧗").is_err());
    }

    #[test]
    fn long_classic_record_text_roundtrips_without_truncation() {
        let mut level = Level::default();
        level.author = "é".repeat(512);
        level
            .exit_targets
            .push("exit-".to_owned() + &"x".repeat(512));
        level.signs.push("sign-".to_owned() + &"x".repeat(512));
        let text = level.to_text();
        let bytes = encode_classic_level_bytes(&text).unwrap();
        let decoded = decode_classic_level_file_bytes(&bytes);
        assert_eq!(decoded, text);
        assert_eq!(Level::parse(&decoded).unwrap(), level);
    }

    #[test]
    fn large_trailing_data_after_declared_records_is_ignored() {
        let mut level = Level::default();
        level.exit_targets.push("destination".into());
        level.signs.push("message".into());
        let mut text = level.to_text();
        text.push('\n');
        text.push_str(&"ignored".repeat(600_000));
        assert!(text.len() > 4 * 1024 * 1024);

        assert_eq!(Level::parse(&text).unwrap(), level);
    }

    #[test]
    fn classic_level_output_is_source_compatible_and_roundtrips_ambiguous_cp1252() {
        let mut level = Level::default();
        level.author = "MÃ©".into();
        let text = level.to_text();
        let encoded = encode_classic_level_bytes(&text).unwrap();
        // Classic's record reader sees the combined zero-exit/zero-sign count
        // as its final record. An extra marker line would be read as a sign
        // count, so saved files must end exactly where Classic's records end.
        assert_eq!(encoded, encode_classic_text_bytes(&text).unwrap());
        assert!(encoded.ends_with(b"00"));
        assert!(!encoded.ends_with(CLASSIC_CP1252_TRAILER));
        assert_eq!(decode_classic_text_bytes(&encoded), text);
        assert_eq!(
            Level::parse(&decode_classic_text_bytes(&encoded)).unwrap(),
            level
        );

        // Files from earlier Rust versions may still have the trailer. Keep
        // them readable even though new saves no longer emit it.
        let mut legacy_encoded = encoded;
        legacy_encoded.extend_from_slice(CLASSIC_CP1252_TRAILER);
        assert_eq!(decode_classic_text_bytes(&legacy_encoded), text);
    }

    #[test]
    fn marker_looking_final_sign_roundtrips_without_being_stripped() {
        let marker_sign = "#SPelunky-Rust-Encoding=Windows-1252";
        for author in ["Café", "ASCII", "MÃ©"] {
            let mut level = Level::default();
            level.author = author.into();
            level.set_tile(4, 4, 'I').unwrap();
            // Keep the source's zero-exit count concatenation from consuming
            // this sign as an exit target; this test isolates trailer parsing.
            level.exit_targets.push("DESTINATION".into());
            level.signs.push(marker_sign.into());

            let text = level.to_text();
            let encoded = encode_classic_level_bytes(&text).unwrap();
            let decoded = decode_classic_text_bytes(&encoded);
            let loaded = Level::parse(&decoded).unwrap();

            assert_eq!(decoded, text, "author encoding {author:?}");
            assert_eq!(loaded, level, "author encoding {author:?}");

            if author == "MÃ©" {
                // Existing Rust versions wrote this extension for CP1252
                // bytes that are also valid UTF-8. Keep those files readable.
                let mut legacy = encode_classic_text_bytes(&text).unwrap();
                legacy.extend_from_slice(CLASSIC_CP1252_TRAILER);
                assert_eq!(decode_classic_text_bytes(&legacy), text);
            }
        }
    }

    #[test]
    fn marker_decoding_accepts_editor_raw_inventory_fields() {
        let mut level = Level::default();
        level.author = "MÃ©".into();
        level
            .signs
            .push("#SPelunky-Rust-Encoding=Windows-1252".into());
        let mut lines: Vec<_> = level.to_text().lines().map(str::to_owned).collect();
        lines[34] = "12A".into();
        let text = lines.join("\n");

        let mut encoded = encode_classic_text_bytes(&text).unwrap();
        encoded.extend_from_slice(CLASSIC_CP1252_TRAILER);
        assert_eq!(decode_classic_text_bytes(&encoded), text);
        assert!(Level::parse_for_editor(&decode_classic_text_bytes(&encoded)).is_ok());
        assert!(Level::parse(&decode_classic_text_bytes(&encoded)).is_err());
    }

    #[test]
    fn classic_text_decoding_uses_source_cp1252_and_explicit_utf8_bom() {
        let mut level = Level::default();
        level.author = "CAFÉ".into();
        let text = level.to_text();

        let (windows_1252, _, had_errors) = encoding_rs::WINDOWS_1252.encode(&text);
        assert!(!had_errors);
        let decoded = decode_classic_text_bytes(&windows_1252);
        assert_eq!(decoded, text);
        assert_eq!(Level::parse(&decoded).unwrap().author, "CAFÉ");

        // `Ã©` is encoded as C3 A9 in Windows-1252, which is also valid UTF-8.
        // Classic has no encoding marker and reads those bytes as `Ã©`.
        level.author = "Ã©".into();
        let ambiguous = level.to_text();
        let (legacy, _, had_errors) = encoding_rs::WINDOWS_1252.encode(&ambiguous);
        assert!(!had_errors);
        assert!(std::str::from_utf8(&legacy).is_ok());
        let decoded = decode_classic_text_bytes(&legacy);
        assert_eq!(decoded, ambiguous);
        assert_eq!(Level::parse(&decoded).unwrap().author, "Ã©");

        let mut utf8_bom = b"\xef\xbb\xbf".to_vec();
        utf8_bom.extend_from_slice(text.as_bytes());
        assert_eq!(decode_classic_text_bytes(&utf8_bom), text);
        assert_eq!(decode_classic_text_bytes(&[0xff, 0xfe]), "ÿþ");
        assert_eq!(decode_classic_text_bytes(b"\xef\xbb\xbfLEVEL"), "LEVEL");
    }

    #[test]
    fn linked_level_load_skips_start_inventory_conversion() {
        let mut lines: Vec<String> = Level::default()
            .to_text()
            .lines()
            .map(str::to_owned)
            .collect();
        lines[34] = "not-a-number".into();
        lines[35] = "not-a-number".into();
        lines[36] = "not-a-number".into();
        let source = lines.join("\n");

        assert!(Level::parse(&source).is_err());
        let linked = Level::parse_for_linked_load(&source).unwrap();
        assert_eq!(
            (
                linked.starting_life,
                linked.starting_bombs,
                linked.starting_ropes,
            ),
            (4, 4, 4)
        );
    }

    #[test]
    fn short_classic_levels_default_unread_rows_and_metadata_from_eof() {
        let level = Level::parse("X").unwrap();

        assert_eq!(level.get_tile(0, 0), Some('X'));
        assert_eq!(level.get_tile(1, 0), Some(EMPTY_SOURCE_CELL));
        assert_eq!(level.get_tile(0, 31), Some(EMPTY_SOURCE_CELL));
        assert_eq!(level.author, "");
        assert_eq!(level.music, "");
        assert_eq!(
            (
                level.starting_life,
                level.starting_bombs,
                level.starting_ropes,
            ),
            (1, 0, 0)
        );
        assert_eq!(level.next_level, "");
        assert!(level.exit_targets.is_empty());
        assert!(level.signs.is_empty());
        assert_eq!(level.to_text().lines().next(), Some("X"));
    }

    #[test]
    fn classic_text_reads_drop_carriage_returns_and_preserve_long_lines() {
        let mut lines: Vec<_> = Level::default()
            .to_text()
            .lines()
            .map(str::to_owned)
            .collect();
        lines[32] = format!("{}\rTAIL", "A".repeat(400));

        let parsed = Level::parse(&lines.join("\n")).unwrap();
        assert_eq!(parsed.author, format!("{}TAIL", "A".repeat(400)));

        lines[32] = "AUTHOR\rNAME".into();
        assert_eq!(
            Level::parse(&lines.join("\n")).unwrap().author,
            "AUTHORNAME"
        );
    }

    #[test]
    fn declared_records_beyond_eof_are_read_as_empty_strings() {
        let mut lines: Vec<_> = Level::default()
            .to_text()
            .lines()
            .take(LEVEL_HEIGHT + 6)
            .map(str::to_owned)
            .collect();
        lines.push("3".into());
        lines.push("first-target".into());

        let parsed = Level::parse(&lines.join("\n")).unwrap();
        assert_eq!(
            parsed.exit_targets,
            vec!["first-target".to_owned(), String::new(), String::new()]
        );
        assert!(parsed.signs.is_empty());
    }

    #[test]
    fn declared_record_count_respects_classic_array_index_limit() {
        assert_eq!(parse_count("32001", "exit").unwrap(), 32_001);
        assert_eq!(parse_count("32001", "sign").unwrap(), 32_001);
        assert_eq!(
            parse_count("32002", "exit").unwrap_err(),
            "Too many exit records"
        );
        assert_eq!(
            parse_count("32002", "sign").unwrap_err(),
            "Too many sign records"
        );
    }
}
