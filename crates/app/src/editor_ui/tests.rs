use super::*;

fn editor_with_block_selected() -> EditorUi {
    let mut ui = EditorUi::new();
    // Keep pointer-cell tests on a deliberately scrolled source view.
    ui.pan[1] = 11.0;
    ui.state.select('1').unwrap();
    ui
}

#[test]
fn editor_opens_at_classic_origin_and_edge_pans_quarter_tile_per_source_step() {
    let mut ui = EditorUi::new();
    assert_eq!(ui.pan, [0.0, 0.0]);
    ui.stage_pointer(236.0, 200.0, true, false);
    ui.source_tick();
    assert_eq!(ui.pan, [0.25, 0.25]);
    assert_eq!(ui.state.level.get_tile(29, 20), Some('@'));

    ui.source_tick();
    assert_eq!(ui.pan, [0.5, 0.5]);
    assert_eq!(ui.state.level.get_tile(30, 21), Some('@'));

    ui.stage_pointer(4.0, 40.0, false, false);
    ui.source_tick();
    ui.source_tick();
    assert_eq!(ui.pan, [0.0, 0.0], "top and left camera edges clamp");
}

#[test]
fn source_editor_buttons_require_release_inside_and_mouse_leave_cancels() {
    let mut ui = EditorUi::new();
    let point = (280.0, BUTTON_BOTTOM_Y + 5.0);

    assert!(matches!(
        ui.stage_pointer(point.0, point.1, true, false),
        EditorCommand::None
    ));
    assert_eq!(ui.armed_button, Some(ToolbarButton::Test));
    ui.pointer_leave();
    assert_eq!(ui.armed_button, None);
    assert!(
        matches!(
            ui.stage_pointer(point.0, point.1, false, false),
            EditorCommand::None
        ),
        "releasing after leaving and re-entering does not activate TEST"
    );

    assert!(matches!(
        ui.stage_pointer(point.0, point.1, true, false),
        EditorCommand::None
    ));
    assert!(matches!(
        ui.stage_pointer(point.0, point.1, false, false),
        EditorCommand::Play(_)
    ));
}

#[test]
fn leaving_the_window_stops_the_sampled_map_edit_and_edge_pan() {
    let mut ui = EditorUi::new();
    // The right edge pans one quarter tile and paints the current source
    // cell on each 30 Hz Step while the mouse remains held.
    ui.stage_pointer(236.0, 100.0, true, false);
    ui.source_tick();
    let level = ui.state.level.clone();
    let pan = ui.pan;
    assert_eq!(pan[0], 0.25);

    // Classic's editor Step stops its camera and brush work as soon as
    // mouse_x/y leave the viewport. CursorLeft has no newer in-view sample.
    ui.pointer_leave();
    assert!(matches!(ui.source_tick(), EditorCommand::None));
    assert_eq!(ui.pan, pan);
    assert_eq!(ui.state.level, level);
    assert_eq!(ui.cursor, None);

    // Re-entering over a button with the same held press is not a new
    // Mouse Pressed event, so the release must not activate New.
    ui.stage_pointer(240.0, BUTTON_BOTTOM_Y + 5.0, true, false);
    ui.stage_pointer(240.0, BUTTON_BOTTOM_Y + 5.0, false, false);
    assert_eq!(ui.confirmation, None);
}

#[test]
fn f2_filename_prompt_requires_a_name_and_routes_open_or_escape() {
    let mut ui = EditorUi::new();
    ui.begin_open_level_name(String::new());

    assert!(matches!(
        ui.key(KeyCode::Enter, None, false),
        EditorCommand::None
    ));
    assert!(
        ui.entry.is_some(),
        "empty Enter keeps the filename prompt open"
    );

    ui.key(KeyCode::KeyM, Some("mine"), false);
    assert!(matches!(
        ui.key(KeyCode::Enter, None, false),
        EditorCommand::OpenLevel { name } if name == "MINE"
    ));

    ui.begin_open_level_name(String::new());
    assert!(matches!(
        ui.key(KeyCode::Escape, None, false),
        EditorCommand::Back
    ));
}

#[test]
fn editor_header_matches_classic_name_without_filename_extension() {
    let mut ui = EditorUi::new();
    ui.begin_open_level_name(String::new());
    assert_eq!(ui.source_display_name(), "");

    ui.load("mine.lvl", &Level::default().to_text()).unwrap();
    assert_eq!(ui.level_name(), "mine.lvl");
    assert_eq!(ui.source_display_name(), "MINE");
}

#[test]
fn preparing_an_import_keeps_the_active_editor_until_installation() {
    let mut active = EditorUi::new();
    let mut existing = Level::default();
    existing.author = "ACTIVE DRAFT".into();
    active.load("active.lvl", &existing.to_text()).unwrap();

    let mut imported = Level::default();
    imported.author = "IMPORTED LEVEL".into();
    let prepared = active
        .prepare_catalog_level(
            "imported",
            &imported.to_text(),
            active.state.previews.context,
            active.source_rng().clone(),
        )
        .unwrap();

    assert_eq!(active.level_name(), "active.lvl");
    assert_eq!(active.state.level.author, "ACTIVE DRAFT");
    active.install_loaded_level(prepared);
    assert_eq!(active.level_name(), "imported.lvl");
    assert_eq!(active.state.level.author, "IMPORTED LEVEL");
}

#[test]
fn simultaneous_mouse_buttons_paint_before_right_only_erase() {
    let mut ui = editor_with_block_selected();
    ui.pointer(4.0, 48.0, true, true);
    assert_eq!(ui.state.level.get_tile(0, 12), Some('1'));
    ui.pointer(20.0, 48.0, true, true);
    assert_eq!(ui.state.level.get_tile(0, 12), Some('1'));
    assert_eq!(ui.state.level.get_tile(1, 12), Some('0'));
    assert_eq!(ui.state.level.get_tile(2, 12), Some('1'));
    // Switching to right-only starts a new erasing stroke at that cell.
    ui.pointer(28.0, 48.0, false, true);
    assert_eq!(ui.state.level.get_tile(2, 12), Some('1'));
    assert_eq!(ui.state.level.get_tile(3, 12), Some('0'));
    ui.pointer(20.0, 48.0, false, true);
    assert_eq!(ui.state.level.get_tile(2, 12), Some('0'));
    assert_eq!(ui.state.level.get_tile(1, 12), Some('0'));
}

#[test]
fn mouse_wheel_cycles_the_palette_in_classic_order_and_wraps() {
    let mut ui = EditorUi::new();
    assert_eq!(ui.state.selected_tile, '@');
    ui.wheel(1.0);
    assert_eq!(ui.state.selected_tile, 'X');
    ui.wheel(-1.0);
    assert_eq!(ui.state.selected_tile, '@');
    ui.wheel(f32::NEG_INFINITY);
    assert_eq!(ui.state.selected_tile, '@');

    ui.state.select('0').unwrap();
    ui.wheel(-1.0);
    assert_eq!(ui.state.selected_tile, 'l');
    ui.wheel(1.0);
    assert_eq!(ui.state.selected_tile, '@');
}

#[test]
fn source_palette_keys_select_categories_and_cycle_only_that_category() {
    let mut ui = EditorUi::new();
    ui.key(KeyCode::Digit2, None, false);
    assert_eq!(ui.state.selected_tile, 'b');
    ui.key(KeyCode::KeyA, None, false);
    assert_eq!(ui.state.selected_tile, 'T');
    ui.key(KeyCode::KeyS, None, false);
    assert_eq!(ui.state.selected_tile, 'b');

    ui.key(KeyCode::Digit3, None, false);
    assert_eq!(ui.state.selected_tile, '^');
    ui.key(KeyCode::Digit4, None, false);
    assert_eq!(ui.state.selected_tile, '$');
    ui.key(KeyCode::Digit1, None, false);
    assert_eq!(ui.state.selected_tile, '@');

    ui.set_palette_progress(EditorPaletteProgress::from_shortcuts(false, false, false));
    ui.key(KeyCode::PageUp, None, false);
    assert_eq!(ui.state.selected_tile, 'k');
    ui.key(KeyCode::PageDown, None, false);
    assert_eq!(ui.state.selected_tile, '@');
}

#[test]
fn source_playtest_shortcut_is_f5_and_enter_remains_an_editing_key() {
    let mut ui = EditorUi::new();
    assert!(ui.can_playtest_action());
    assert!(matches!(
        ui.key(KeyCode::F5, None, false),
        EditorCommand::Play(_)
    ));
    assert!(matches!(
        ui.key(KeyCode::Enter, None, false),
        EditorCommand::None
    ));
    assert!(matches!(
        ui.key(KeyCode::NumpadEnter, None, false),
        EditorCommand::None
    ));
}

#[test]
fn repainting_doors_and_signs_creates_fresh_text_and_undo_restores_it() {
    for (tile, replacement) in [('@', '@'), ('X', 'X'), ('I', 'I'), ('@', 'X'), ('X', '@')] {
        let mut ui = EditorUi::new();
        ui.state.select(tile).unwrap();
        ui.pointer(4.0, 40.0, true, false);
        ui.pointer(4.0, 40.0, false, false);
        // Customize through the ordinary editor text-entry keys.
        ui.key(
            if tile == 'I' {
                KeyCode::KeyE
            } else {
                KeyCode::KeyL
            },
            None,
            false,
        );
        ui.key(KeyCode::KeyA, Some("custom text"), false);
        ui.key(KeyCode::Enter, None, false);
        let customized = ui.state.level.clone();
        ui.state.select(replacement).unwrap();
        ui.pointer(4.0, 40.0, true, false);
        let index = 0;
        assert_eq!(
            if tile == 'I' {
                ui.state.level.sign_message(index)
            } else {
                ui.state.level.exit_target(index)
            },
            ""
        );
        ui.key(KeyCode::KeyZ, None, true);
        assert_eq!(
            ui.state.level, customized,
            "undo must restore the customized {tile}"
        );
        ui.key(KeyCode::KeyY, None, true);
        assert_eq!(
            if tile == 'I' {
                ui.state.level.sign_message(index)
            } else {
                ui.state.level.exit_target(index)
            },
            ""
        );
    }
}

#[test]
fn repainting_one_imported_record_preserves_other_cells_and_extra_records() {
    let mut authored = Level::default();
    authored.set_tile(0, 0, '@').unwrap();
    authored.set_tile(1, 0, 'X').unwrap();
    authored.set_tile(2, 0, 'I').unwrap();
    authored.set_tile(3, 0, 'I').unwrap();
    authored.exit_targets = vec!["first.lvl".into(), "other.lvl".into(), "extra-door".into()];
    authored.signs = vec![
        "first sign".into(),
        "other sign".into(),
        "extra-sign".into(),
    ];
    let mut ui = EditorUi::new();
    ui.load("records.lvl", &authored.to_text()).unwrap();
    ui.state.select('@').unwrap();
    ui.pointer(4.0, 40.0, true, false);
    assert_eq!(ui.state.level.exit_targets, ["", "other.lvl", "extra-door"]);
    assert_eq!(ui.state.level.signs, authored.signs);
    ui.pointer(12.0, 40.0, false, false);
    ui.state.select('I').unwrap();
    ui.pointer(12.0, 40.0, true, false);
    assert_eq!(ui.state.level.exit_targets, ["", "extra-door"]);
    assert_eq!(
        ui.state.level.signs,
        ["", "first sign", "other sign", "extra-sign"]
    );
    ui.key(KeyCode::KeyZ, None, true);
    assert_eq!(ui.state.level.exit_targets, ["", "other.lvl", "extra-door"]);
    assert_eq!(ui.state.level.signs, authored.signs);
}

#[test]
fn ordinary_palette_selection_uses_source_cursor_and_preview_artwork() {
    let source = include_str!(
        "../../../../references/classic-1.1/Scripts/Level Editor/scrSetCursorTile.gml"
    );
    let atlas = Atlas::load().unwrap();
    let mut checked = 0;
    for line in source
        .lines()
        .filter(|line| line.contains("oCursObj.sprite_index ="))
    {
        let tile = line.split('"').nth(1).unwrap().chars().next().unwrap();
        let sprite = line
            .split("sprite_index = ")
            .nth(1)
            .unwrap()
            .trim_end_matches(';');
        let expected_cursor = atlas.sprite(sprite, 0.0).unwrap();
        let preview = match tile {
            '&' => "sWebTile",
            'b' => "sBatHang",
            's' => "sSpiderHang",
            'E' => "sAlienBossTile",
            _ => sprite,
        };
        let expected_preview = atlas.sprite(preview, 0.0).unwrap();
        let mut ui = EditorUi::new();
        let index = ui
            .state
            .palette
            .iter()
            .position(|&value| value == tile)
            .unwrap();
        let palette = [
            244.0 + (index % 7) as f32 * 10.0,
            MAP_Y + (index / 7) as f32 * 10.0,
            8.0,
            8.0,
        ];
        // Use palette clicks, paint, and hover through the normal editor path.
        ui.pointer(palette[0] + 4.0, palette[1] + 4.0, true, false);
        ui.pointer(36.0, 48.0, false, false);
        ui.pointer(36.0, 48.0, true, false);
        ui.pointer(44.0, 48.0, false, false);
        let mut quads = Vec::new();
        ui.draw(&atlas, &mut quads);
        for rect in [
            [
                32.0 - expected_preview.origin[0] * 0.5,
                44.0 - expected_preview.origin[1] * 0.5,
                expected_preview.size[0] * 0.5,
                expected_preview.size[1] * 0.5,
            ],
            palette,
        ] {
            assert!(
                quads
                    .iter()
                    .any(|quad| quad.rect == rect && quad.uv == expected_preview.uv),
                "source preview for {tile} must be {preview} at {rect:?}"
            );
        }
        assert!(
            quads.iter().any(|quad| quad.rect
                == [
                    40.0 - expected_cursor.origin[0] * 0.5,
                    44.0 - expected_cursor.origin[1] * 0.5,
                    expected_cursor.size[0] * 0.5,
                    expected_cursor.size[1] * 0.5
                ]
                && quad.uv == expected_cursor.uv),
            "source cursor for {tile} must be {sprite}"
        );
        checked += 1;
    }
    assert_eq!(
        checked, 84,
        "every authored selectable tile must be exercised"
    );
}

#[test]
fn authored_fish_icons_render_in_map_palette_and_selected_cursor() {
    let atlas = Atlas::load().unwrap();
    let water = atlas.sprite("sWater", 0.0).unwrap();
    for (tile, sprite) in [('p', "sPiranhaTile"), ('{', "sMegaMouthTile")] {
        let icon = atlas.sprite(sprite, 0.0).unwrap();
        assert_ne!(icon.uv, water.uv);
        let mut ui = EditorUi::new();
        ui.state.select(tile).unwrap();
        // Paint through the normal pointer path, then hover an empty cell.
        ui.pointer(36.0, 48.0, true, false);
        ui.pointer(44.0, 48.0, false, false);
        let mut quads = Vec::new();
        ui.draw(&atlas, &mut quads);
        let index = ui
            .state
            .palette
            .iter()
            .position(|&value| value == tile)
            .unwrap();
        for rect in [
            [
                32.0 - icon.origin[0] * 0.5,
                44.0 - icon.origin[1] * 0.5,
                icon.size[0] * 0.5,
                icon.size[1] * 0.5,
            ],
            [
                40.0 - icon.origin[0] * 0.5,
                44.0 - icon.origin[1] * 0.5,
                icon.size[0] * 0.5,
                icon.size[1] * 0.5,
            ],
            [
                244.0 + (index % 7) as f32 * 10.0,
                MAP_Y + (index / 7) as f32 * 10.0,
                8.0,
                8.0,
            ],
        ] {
            assert!(
                quads
                    .iter()
                    .any(|quad| quad.rect == rect && quad.uv == icon.uv),
                "{tile} must use its authored icon at {rect:?}"
            );
            assert!(
                !quads
                    .iter()
                    .any(|quad| quad.rect == rect && quad.uv == water.uv)
            );
        }
        let EditorCommand::Play(test) = ui.key(KeyCode::F5, None, false) else {
            panic!("F5 must preserve the edited document");
        };
        let world = test.level.to_world();
        let count = |object| {
            world
                .entities
                .iter()
                .filter(|entity| entity.object == object)
                .count()
                + world
                    .tiles
                    .iter()
                    .filter(|tile| tile.object == object)
                    .count()
        };
        assert_eq!(count("oWaterSwim"), if tile == 'p' { 1 } else { 8 });
        assert_eq!(count(if tile == 'p' { "oPiranha" } else { "oJaws" }), 1);
        assert_eq!(
            count("oPiranhaTile") + count("oMegaMouthTile"),
            0,
            "editor artwork must not replace gameplay actors"
        );
    }
}

#[test]
fn paint_erase_history_and_play() {
    let mut ui = editor_with_block_selected();
    ui.pointer(4.0, 40.0, true, false);
    assert_eq!(ui.state.level.get_tile(0, 11), Some('1'));
    ui.pointer(4.0, 40.0, false, true);
    assert_eq!(ui.state.level.get_tile(0, 11), Some('0'));
    ui.key(KeyCode::KeyZ, None, true);
    assert_eq!(ui.state.level.get_tile(0, 11), Some('1'));
    assert!(matches!(
        ui.key(KeyCode::F5, None, false),
        EditorCommand::Play(_)
    ));
    ui.pointer(4.0, 48.0, false, false);
    ui.pointer(4.0, 48.0, true, false);
    ui.pointer(44.0, 48.0, true, false);
    assert_eq!(ui.state.level.get_tile(0, 12), Some('1'));
    assert_eq!(ui.state.level.get_tile(5, 12), Some('1'));
    for x in 1..5 {
        assert_eq!(ui.state.level.get_tile(x, 12), Some('0'));
    }
}
#[test]
fn interrupted_pointer_stroke_does_not_connect_the_next_click() {
    let mut ui = editor_with_block_selected();
    ui.pointer(4., 40., true, false);
    ui.cancel_pointer();
    ui.pointer(44., 40., true, false);
    assert_eq!(ui.state.level.get_tile(0, 11), Some('1'));
    assert_eq!(ui.state.level.get_tile(5, 11), Some('1'));
    for x in 1..5 {
        assert_eq!(ui.state.level.get_tile(x, 11), Some('0'));
    }
}
#[test]
fn metadata_validation_and_zero_exit_sign_save_matches_classic() {
    let mut ui = EditorUi::new();
    ui.begin_entry(Field::Life, "0".into());
    ui.commit_entry();
    assert!(ui.entry.is_none());
    assert_eq!(ui.state.level.starting_life, 1);
    ui.begin_entry(Field::Bombs, "12.9".into());
    ui.commit_entry();
    assert_eq!(ui.state.level.starting_bombs, 12);
    ui.begin_entry(Field::Ropes, "1000".into());
    ui.commit_entry();
    assert_eq!(ui.state.level.starting_ropes, 99);
    ui.begin_entry(Field::Author, String::new());
    ui.commit_entry();
    assert!(
        ui.entry.is_some(),
        "Classic does not advance on empty metadata"
    );
    ui.entry = None;
    ui.state.set_tile(0, 0, 'I').unwrap();
    ui.pointer(4.0, 40.0, false, false);
    ui.record_at_cursor(Some(RecordKind::Sign));
    ui.key(KeyCode::KeyH, Some("hello"), false);
    ui.key(KeyCode::Enter, None, false);
    let saved = ui.document_text();
    let reloaded = Level::parse(&saved).unwrap();
    assert_eq!(reloaded.exit_targets, ["HELLO"]);
    assert!(reloaded.signs.is_empty());
    ui.key(KeyCode::KeyZ, None, true);
    assert_eq!(ui.state.level.sign_message(0), "");
    ui.key(KeyCode::KeyY, None, true);
    assert_eq!(ui.state.level.sign_message(0), "HELLO");
    assert!(matches!(
        ui.key(KeyCode::Escape, None, false),
        EditorCommand::None
    ));
    let EditorCommand::Save { text, .. } = ui.key(KeyCode::KeyY, None, false) else {
        panic!("Y must save the confirmed editor document");
    };
    assert_eq!(text, saved);
}

#[test]
fn classic_test_play_reloads_zero_exit_sign_count_as_an_exit_record() {
    let mut ui = EditorUi::new();
    ui.state.set_tile(0, 0, 'I').unwrap();
    ui.pointer(4.0, 40.0, false, false);
    ui.key(KeyCode::KeyE, None, false);
    ui.key(KeyCode::KeyH, Some("hello"), false);
    ui.key(KeyCode::Enter, None, false);

    let EditorCommand::Play(test) = ui.key(KeyCode::F5, None, false) else {
        panic!("F5 must test the saved editor document");
    };
    assert_eq!(test.level.exit_targets, ["HELLO"]);
    assert!(test.level.signs.is_empty());

    ui.return_from_playtest();
    assert_eq!(ui.state.level.get_tile(0, 0), Some('I'));
    assert!(ui.state.level.signs.is_empty());
}

#[test]
fn classic_metadata_is_unbounded_while_sign_text_keeps_its_source_limit() {
    let long = "X".repeat(1025);
    let mut ui = EditorUi::new();
    ui.begin_entry(Field::Author, String::new());
    ui.key(KeyCode::KeyA, Some(&long), false);
    assert_eq!(ui.entry.as_ref().unwrap().value.chars().count(), 1025);

    ui.begin_entry(Field::Sign(1), String::new());
    ui.key(KeyCode::KeyA, Some(&long), false);
    assert_eq!(ui.entry.as_ref().unwrap().value.chars().count(), 38);
}

#[test]
fn source_inventory_fields_keep_invalid_text_and_report_real_error_on_f5() {
    let mut ui = EditorUi::new();
    for (field, initial, key, typed) in [
        (Field::Life, "4", KeyCode::KeyA, "A"),
        (Field::Bombs, "4", KeyCode::KeyB, "B"),
        (Field::Ropes, "4", KeyCode::KeyC, "C"),
    ] {
        ui.begin_entry(field, initial.into());
        ui.key(KeyCode::Backspace, None, false);
        ui.key(key, Some(typed), false);
        ui.key(KeyCode::Enter, None, false);
    }

    let text = ui.document_text();
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(&lines[34..37], &["A", "B", "C"]);
    assert!(
        Level::parse(&text).is_err(),
        "normal gameplay loading converts and rejects malformed metadata"
    );
    assert!(matches!(
        ui.key(KeyCode::F5, None, false),
        EditorCommand::None
    ));
    assert_eq!(ui.status, "Error in function real().");

    let mut reloaded = EditorUi::new();
    reloaded.load("non-numeric.lvl", &text).unwrap();
    assert_eq!(
        &reloaded.document_text().lines().collect::<Vec<_>>()[34..37],
        &["A", "B", "C"],
        "the editor preserves source text through save/load"
    );
}

#[test]
fn source_empty_inventory_strings_convert_to_zero_for_editor_testplay() {
    let mut lines: Vec<String> = Level::default()
        .to_text()
        .lines()
        .map(str::to_owned)
        .collect();
    lines[34..37].fill(String::new());
    let mut ui = EditorUi::new();
    ui.load("empty-inventory.lvl", &lines.join("\n")).unwrap();

    let EditorCommand::Play(test) = ui.key(KeyCode::F5, None, false) else {
        panic!("empty strings convert to zero in the source real() function");
    };
    assert_eq!(test.starting_inventory, [0.0, 0.0, 0.0]);
}

#[test]
fn editor_testplay_and_save_preserve_raw_inventory_values() {
    let mut ui = EditorUi::new();
    ui.begin_entry(Field::Life, "0.75".into());
    ui.commit_entry();
    ui.begin_entry(Field::Bombs, "12.9".into());
    ui.commit_entry();
    ui.begin_entry(Field::Ropes, "1000.25".into());
    ui.commit_entry();

    assert_eq!(ui.state.level.starting_life, 1);
    assert_eq!(ui.state.level.starting_bombs, 12);
    assert_eq!(ui.state.level.starting_ropes, 99);
    let saved: Vec<_> = ui.document_text().lines().map(str::to_owned).collect();
    assert_eq!(&saved[34..37], &["0.75", "12.9", "1000.25"]);

    ui.pan = [32.0, -16.0];
    let EditorCommand::Play(test) = ui.key(KeyCode::F5, None, false) else {
        panic!("F5 must launch editor test play");
    };
    assert_eq!(test.starting_inventory, [0.75, 12.9, 1000.25]);
    assert_eq!(test.level.starting_life, 1);
    assert_eq!(test.level.starting_bombs, 12);
    assert_eq!(test.level.starting_ropes, 99);

    ui.return_from_playtest();
    assert_eq!(ui.document_text(), saved.join("\n"));
    assert_eq!(ui.pan, [0.0, 0.0]);
}

#[test]
fn editor_load_preserves_empty_raw_inventory_fields_at_eof() {
    let mut ui = EditorUi::new();

    ui.load("short.lvl", "X").unwrap();

    assert_eq!(ui.state.level.get_tile(0, 0), Some('X'));
    assert!(
        ui.state
            .raw_starting_inventory()
            .iter()
            .all(String::is_empty)
    );
}

#[test]
fn undo_and_redo_restore_raw_starting_inventory_text() {
    let mut ui = EditorUi::new();
    ui.begin_entry(Field::Life, "4".into());
    ui.key(KeyCode::Backspace, None, false);
    ui.key(KeyCode::Digit0, Some("0.75"), false);
    assert!(matches!(
        ui.key(KeyCode::Enter, None, false),
        EditorCommand::None
    ));
    assert_eq!(ui.document_text().lines().nth(34), Some("0.75"));

    ui.key(KeyCode::KeyZ, None, true);
    assert_eq!(ui.document_text().lines().nth(34), Some("4"));
    assert_eq!(ui.state.level.starting_life, 4);

    ui.key(KeyCode::KeyY, None, true);
    assert_eq!(ui.document_text().lines().nth(34), Some("0.75"));
    assert_eq!(ui.state.level.starting_life, 1);

    let EditorCommand::Play(test) = ui.key(KeyCode::F5, None, false) else {
        panic!("F5 must launch editor test play");
    };
    assert_eq!(test.starting_inventory[0], 0.75);
}

#[test]
fn import_failure_preserves_document_and_palette_is_complete() {
    let mut ui = EditorUi::new();
    let before = ui.state.level.clone();
    ui.pan = [7.0, 9.0];
    assert!(ui.load("../broken.lvl", "X").is_err());
    assert_eq!(ui.state.level, before);
    assert_eq!(ui.pan, [7.0, 9.0], "failed loads preserve the current view");

    ui.load("loaded.lvl", &Level::default().to_text()).unwrap();
    assert_eq!(
        ui.pan,
        [0.0, 0.0],
        "Classic opens a loaded editor room at its source camera origin"
    );
    for tile in ui.state.palette.clone() {
        ui.state.select(tile).unwrap();
    }
    assert_eq!(file_name("sub/map").unwrap(), "sub/map.lvl");
    assert_eq!(
        file_name("  leading space ").unwrap(),
        "  leading space .lvl",
        "Classic preserves spaces entered in the filename"
    );
    assert_eq!(
        file_name(&"x".repeat(101)).unwrap(),
        format!("{}.lvl", "x".repeat(101)),
        "Classic accepts filenames longer than the old 100-character guard"
    );
    assert!(file_name("../../map").is_err());
    assert!(file_name("..").is_err());
    assert!(file_name(".lvl").is_err());
}

#[test]
fn keyboard_shortcuts_save_export_import_and_edit_links() {
    let mut ui = EditorUi::new();
    ui.state.set_tile(0, 0, 'X').unwrap();
    ui.pointer(4.0, 40.0, false, false);
    ui.key(KeyCode::KeyL, Some("l"), false);
    ui.key(KeyCode::KeyN, Some("next.lvl"), false);
    ui.key(KeyCode::Enter, None, false);
    assert_eq!(ui.state.level.exit_target(0), "NEXT.LVL");
    let EditorCommand::Save { name, text } = ui.key(KeyCode::KeyS, Some("s"), true) else {
        panic!("Ctrl+S must save");
    };
    assert_eq!(name, "custom.lvl");
    assert_eq!(Level::parse(&text).unwrap(), ui.state.level);
    assert!(matches!(
        ui.key(KeyCode::KeyE, None, true),
        EditorCommand::Export { .. }
    ));
    assert!(matches!(
        ui.key(KeyCode::KeyI, None, true),
        EditorCommand::Import
    ));
    ui.key(KeyCode::KeyM, None, false);
    ui.key(KeyCode::KeyA, Some("Ada"), false);
    ui.key(KeyCode::Tab, None, false);
    assert_eq!(ui.state.level.author, "ANONYMOUSADA");
    ui.key(KeyCode::KeyJ, Some("jungle"), false);
    ui.key(KeyCode::Enter, None, false);
    assert_eq!(ui.state.level.music, "CAVEJUNGLE");
}

#[test]
fn mouse_edit_button_walks_source_metadata_fields_in_order() {
    let mut ui = EditorUi::new();
    assert!(matches!(
        ui.stage_pointer(20.0, 212.0, true, false),
        EditorCommand::None
    ));
    assert!(ui.entry.is_none(), "the button activates on release");
    assert!(matches!(
        ui.stage_pointer(20.0, 212.0, false, false),
        EditorCommand::None
    ));
    assert!(matches!(
        ui.entry.as_ref().map(|entry| entry.field),
        Some(Field::Name)
    ));

    ui.key(KeyCode::Tab, None, false);
    assert_eq!(
        ui.entry.as_ref().map(|entry| entry.field),
        Some(Field::Name),
        "Tab is not a commit or advance key in the source Edit flow"
    );

    for field in [
        Field::Author,
        Field::Music,
        Field::Life,
        Field::Bombs,
        Field::Ropes,
        Field::Next,
    ] {
        assert!(matches!(
            ui.key(KeyCode::Enter, None, false),
            EditorCommand::None
        ));
        assert_eq!(ui.entry.as_ref().map(|entry| entry.field), Some(field));
    }
    ui.key(KeyCode::Enter, None, false);
    assert!(ui.entry.is_none());
}

#[test]
fn edit_metadata_name_edits_the_level_stem_without_its_extension() {
    let mut ui = EditorUi::new();
    ui.load("room.lvl", &Level::default().to_text()).unwrap();

    ui.stage_pointer(20.0, 212.0, true, false);
    ui.stage_pointer(20.0, 212.0, false, false);

    assert_eq!(ui.entry.as_ref().unwrap().value, "room");
    ui.key(KeyCode::Backspace, None, false);
    ui.key(KeyCode::Enter, None, false);
    assert_eq!(ui.level_name(), "roo.lvl");
}

#[test]
fn edit_metadata_keeps_a_entered_lvl_suffix_as_a_double_extension() {
    let mut ui = EditorUi::new();
    ui.load("room.lvl.lvl", &Level::default().to_text())
        .unwrap();
    ui.begin_metadata_wizard();

    assert_eq!(ui.entry.as_ref().unwrap().value, "room.lvl");
    ui.key(KeyCode::Enter, None, false);

    assert_eq!(ui.level_name(), "room.lvl.lvl");
}

#[test]
fn mouse_test_button_emits_play_command_on_release() {
    let mut ui = EditorUi::new();
    assert!(matches!(
        ui.stage_pointer(280.0, 212.0, true, false),
        EditorCommand::None
    ));
    assert!(ui.play_snapshot.is_none());
    assert!(matches!(
        ui.stage_pointer(280.0, 212.0, false, false),
        EditorCommand::Play(_)
    ));
    assert!(ui.play_snapshot.is_some());
}

#[test]
fn leaving_editor_buttons_for_map_cancels_click_before_next_source_tick() {
    let mut edit = EditorUi::new();
    edit.stage_pointer(20.0, 212.0, true, false);
    edit.stage_pointer(100.0, 100.0, true, false);
    edit.stage_pointer(20.0, 212.0, true, false);
    edit.stage_pointer(20.0, 212.0, false, false);
    assert!(edit.entry.is_none());

    let mut test = EditorUi::new();
    test.stage_pointer(280.0, 212.0, true, false);
    test.stage_pointer(100.0, 100.0, true, false);
    test.stage_pointer(280.0, 212.0, true, false);
    assert!(matches!(
        test.stage_pointer(280.0, 212.0, false, false),
        EditorCommand::None
    ));
    assert!(test.play_snapshot.is_none());

    let mut new = EditorUi::new();
    new.stage_pointer(240.0, 212.0, true, false);
    new.stage_pointer(100.0, 100.0, true, false);
    new.stage_pointer(240.0, 212.0, true, false);
    new.stage_pointer(240.0, 212.0, false, false);
    assert_eq!(new.confirmation, None);
}

#[test]
fn editor_buttons_follow_classic_viewport_anchor_after_vertical_pan() {
    let mut edit = EditorUi::new();
    edit.pan[1] = 11.0;
    edit.stage_pointer(20.0, 20.0, true, false);
    edit.stage_pointer(20.0, 20.0, false, false);
    assert_eq!(
        edit.entry.as_ref().map(|entry| entry.field),
        Some(Field::Name)
    );

    let mut test = EditorUi::new();
    test.pan[1] = 11.0;
    test.stage_pointer(280.0, 20.0, true, false);
    assert!(matches!(
        test.stage_pointer(280.0, 20.0, false, false),
        EditorCommand::Play(_)
    ));

    let mut new = EditorUi::new();
    new.pan[1] = 11.0;
    new.stage_pointer(240.0, 20.0, true, false);
    new.stage_pointer(240.0, 20.0, false, false);
    assert_eq!(new.confirmation, Some(Confirmation::New));
}

#[test]
fn committing_unchanged_lowercase_music_preserves_the_saved_value() {
    let mut level = Level::default();
    level.music = "ice".into();
    let mut ui = EditorUi::new();
    ui.load("lowercase.lvl", &level.to_text()).unwrap();
    ui.key(KeyCode::KeyM, None, false);
    ui.key(KeyCode::Tab, None, false);
    ui.key(KeyCode::Enter, None, false);
    let EditorCommand::Save { text, .. } = ui.key(KeyCode::KeyS, None, true) else {
        panic!("Ctrl+S must save the edited level");
    };
    assert_eq!(text.lines().nth(33), Some("ice"));
}

#[test]
fn source_exit_confirmation_blocks_edits_cancels_and_discards_with_ordinary_keys() {
    let mut ui = editor_with_block_selected();
    let original = ui.state.level.clone();
    assert!(matches!(
        ui.key(KeyCode::Escape, None, false),
        EditorCommand::None
    ));
    ui.pointer(4., 40., true, false);
    ui.pointer(4., 40., false, false);
    ui.key(KeyCode::ArrowRight, None, false);
    assert!(matches!(
        ui.key(KeyCode::F5, None, false),
        EditorCommand::None
    ));
    assert!(matches!(
        ui.key(KeyCode::KeyS, None, true),
        EditorCommand::None
    ));
    assert_eq!(ui.state.level, original);
    assert_eq!(ui.pan[0], 0.0);
    ui.key(KeyCode::Escape, None, false);
    ui.pointer(4., 40., true, false);
    ui.pointer(4., 40., false, false);
    assert_eq!(ui.state.level.get_tile(0, 11), Some('1'));
    ui.key(KeyCode::Escape, None, false);
    assert!(matches!(
        ui.key(KeyCode::KeyN, None, false),
        EditorCommand::Back
    ));
    assert_eq!(
        ui.state.level,
        Level::default(),
        "discarded room must not reappear on editor reopen"
    );
}

#[test]
fn source_new_button_release_confirmation_and_escape_policy_are_preserved() {
    let mut ui = EditorUi::new();
    let original = ui.state.level.clone();
    ui.pointer(240., 212., true, false);
    // Releasing outside cancels the button, without opening a prompt.
    ui.pointer(270., 212., false, false);
    assert!(matches!(
        ui.key(KeyCode::KeyS, None, true),
        EditorCommand::Save { .. }
    ));
    ui.pointer(240., 212., true, false);
    ui.pointer(240., 212., false, false);
    ui.pointer(4., 40., true, false);
    assert_eq!(
        ui.state.level, original,
        "modal must block pointer painting"
    );
    assert!(matches!(
        ui.key(KeyCode::KeyN, None, false),
        EditorCommand::None
    ));
    assert_eq!(ui.state.level, Level::default());
    ui.key(KeyCode::KeyF, Some("fresh"), false);
    ui.key(KeyCode::Enter, None, false);
    ui.key(KeyCode::KeyN, None, true);
    // The source Escape NEW branch leaves the editor; EXIT Escape cancels.
    assert!(matches!(
        ui.key(KeyCode::Escape, None, false),
        EditorCommand::Back
    ));
}

#[test]
fn plain_n_is_ignored_in_edit_while_ctrl_n_opens_new_confirmation() {
    let mut ui = EditorUi::new();
    ui.load("custom.lvl", &Level::default().to_text()).unwrap();
    let original_name = ui.level_name().to_owned();
    let original_level = ui.state.level.clone();

    assert!(matches!(
        ui.key(KeyCode::KeyN, None, false),
        EditorCommand::None
    ));
    assert!(ui.entry.is_none());
    assert_eq!(ui.level_name(), original_name);
    assert_eq!(ui.state.level, original_level);

    assert!(matches!(
        ui.key(KeyCode::KeyN, None, true),
        EditorCommand::None
    ));
    assert_eq!(ui.confirmation, Some(Confirmation::New));
}

#[test]
fn delete_matches_backspace_and_input_uses_classic_character_set() {
    let mut ui = EditorUi::new();
    ui.begin_entry(Field::Name, ui.level_name().to_owned());
    ui.key(KeyCode::KeyC, Some("Cafe🦇"), false);
    ui.key(KeyCode::Delete, None, false);
    ui.key(KeyCode::Backspace, None, false);
    ui.key(KeyCode::Enter, None, false);
    assert_eq!(ui.level_name(), "CA.lvl");
    ui.key(KeyCode::KeyM, None, false);
    ui.key(KeyCode::KeyA, Some("Ada!"), false);
    ui.key(KeyCode::Delete, None, false);
    ui.key(KeyCode::Enter, None, false);
    assert_eq!(ui.state.level.author, "ANONYMOUSADA");
    ui.state.set_tile(0, 0, 'I').unwrap();
    ui.pointer(4., 40., false, false);
    ui.key(KeyCode::KeyE, None, false);
    ui.key(KeyCode::KeyH, Some("hello!"), false);
    ui.key(KeyCode::Delete, None, false);
    ui.key(KeyCode::Enter, None, false);
    assert_eq!(ui.state.level.sign_message(0), "HELLO");
    ui.state.set_tile(0, 0, 'X').unwrap();
    ui.key(KeyCode::KeyL, None, false);
    ui.key(KeyCode::KeyN, Some("next.lvl!"), false);
    ui.key(KeyCode::Delete, None, false);
    ui.key(KeyCode::Enter, None, false);
    assert_eq!(ui.state.level.exit_target(0), "NEXT.LVL");
    ui.begin_entry(Field::Name, ui.level_name().to_owned());
    ui.key(KeyCode::KeyA, None, true);
    ui.key(KeyCode::Delete, None, false);
    ui.key(KeyCode::Delete, None, false);
    ui.key(KeyCode::KeyN, Some("new"), false);
    ui.key(KeyCode::Enter, None, false);
    assert_eq!(ui.level_name(), "NEW.lvl");
}

#[test]
fn existing_sign_and_door_text_append_and_erase_one_character() {
    let mut sign = EditorUi::new();
    let mut level = Level::default();
    level.set_tile(0, 0, 'I').unwrap();
    level.set_tile(1, 0, 'X').unwrap();
    level.signs.push("hello".into());
    level.exit_targets.push("unused".into());
    sign.load("sign.lvl", &level.to_text()).unwrap();
    sign.pointer(4.0, 40.0, false, false);
    sign.key(KeyCode::KeyE, None, false);
    sign.key(KeyCode::KeyX, Some("!"), false);
    sign.key(KeyCode::Backspace, None, false);
    sign.key(KeyCode::KeyX, Some("?"), false);
    sign.key(KeyCode::Enter, None, false);
    assert_eq!(sign.state.level.sign_message(0), "hello?");

    let mut door = EditorUi::new();
    let mut level = Level::default();
    level.set_tile(0, 0, 'X').unwrap();
    level.exit_targets.push("next".into());
    door.load("door.lvl", &level.to_text()).unwrap();
    door.pointer(4.0, 40.0, false, false);
    door.key(KeyCode::KeyL, None, false);
    door.key(KeyCode::KeyJ, Some(".lvl"), false);
    door.key(KeyCode::Enter, None, false);
    assert_eq!(door.state.level.exit_target(0), "next.LVL");
}

#[test]
fn escape_leaves_metadata_for_title_and_cancels_sign_and_door_text() {
    let mut metadata = EditorUi::new();
    metadata.key(KeyCode::KeyM, None, false);
    assert!(matches!(
        metadata.key(KeyCode::Escape, None, false),
        EditorCommand::Back
    ));
    assert!(metadata.entry.is_none());

    let mut sign = EditorUi::new();
    let mut sign_level = Level::default();
    sign_level.set_tile(0, 0, 'I').unwrap();
    sign_level.set_tile(1, 0, 'X').unwrap();
    sign_level.signs.push("ORIGINAL".into());
    sign_level.exit_targets.push("unused".into());
    sign.load("sign.lvl", &sign_level.to_text()).unwrap();
    sign.pointer(4.0, 40.0, false, false);
    sign.key(KeyCode::KeyE, None, false);
    sign.key(KeyCode::KeyH, Some("pending"), false);
    assert!(matches!(
        sign.key(KeyCode::Escape, None, false),
        EditorCommand::None
    ));
    assert!(sign.entry.is_none());
    assert_eq!(sign.state.level.sign_message(0), "ORIGINAL");

    let mut door = EditorUi::new();
    let mut door_level = Level::default();
    door_level.set_tile(0, 0, 'X').unwrap();
    door_level.exit_targets.push("NEXT".into());
    door.load("door.lvl", &door_level.to_text()).unwrap();
    door.pointer(4.0, 40.0, false, false);
    door.key(KeyCode::KeyL, None, false);
    assert!(matches!(
        door.entry.as_ref().map(|entry| entry.field),
        Some(Field::Link(_))
    ));
    door.key(KeyCode::KeyA, Some("PENDING"), false);
    assert!(matches!(
        door.key(KeyCode::Escape, None, false),
        EditorCommand::None
    ));
    assert!(door.entry.is_none());
    assert_eq!(door.state.level.exit_target(0), "NEXT");
}

#[test]
fn classic_editor_character_filter_uppercases_and_ignores_unsupported_text() {
    let mut ui = EditorUi::new();
    ui.begin_entry(Field::Sign(0), String::new());
    ui.key(KeyCode::KeyA, Some("aé#2!?"), false);
    assert_eq!(ui.entry.as_ref().unwrap().value, "A2!?");
}

#[test]
fn slash_key_matches_classic_scr_get_char_in_every_editor_field() {
    for field in [
        Field::OpenName,
        Field::Name,
        Field::Author,
        Field::Music,
        Field::Life,
        Field::Bombs,
        Field::Ropes,
        Field::Next,
        Field::Sign(0),
        Field::Link(0),
    ] {
        let mut ui = EditorUi::new();
        ui.begin_entry(field, String::new());
        ui.key(KeyCode::Slash, Some("/"), false);
        assert_eq!(ui.entry.as_ref().unwrap().value, "?");
    }
}

#[test]
fn filename_edits_participate_in_level_undo_and_redo_order() {
    let mut ui = EditorUi::new();
    ui.state.set_tile(0, 0, 'X').unwrap();
    let original_name = ui.level_name().to_owned();
    ui.begin_entry(Field::Name, original_name);
    ui.key(KeyCode::KeyR, Some("renamed.lvl"), false);
    ui.key(KeyCode::Enter, None, false);
    assert_eq!(ui.level_name(), "RENAMED.LVL.lvl");
    assert_eq!(ui.source_display_name(), "RENAMED.LVL");

    ui.key(KeyCode::KeyZ, None, true);
    assert_eq!(ui.level_name(), "custom.lvl");
    assert_eq!(ui.state.level.get_tile(0, 0), Some('X'));

    ui.key(KeyCode::KeyY, None, true);
    assert_eq!(ui.level_name(), "RENAMED.LVL.lvl");
    ui.key(KeyCode::KeyZ, None, true);
    ui.key(KeyCode::KeyZ, None, true);
    assert_eq!(ui.state.level.get_tile(0, 0), Some('0'));
}

#[test]
fn tab_hint_matches_the_active_editor_flow() {
    let mut ui = EditorUi::new();
    ui.begin_open_level_name(String::new());
    assert_eq!(
        ui.entry.as_ref().unwrap().help(),
        "ENTER OPEN OR CREATE   ESC TITLE"
    );

    for field in [Field::Link(1), Field::Sign(1)] {
        ui.begin_entry(field, String::new());
        assert_eq!(ui.entry.as_ref().unwrap().help(), "ENTER APPLY  ESC CANCEL");
    }
    ui.begin_metadata_wizard();
    assert_eq!(ui.entry.as_ref().unwrap().help(), "ENTER APPLY  ESC CANCEL");

    ui.begin_tabbed_metadata();
    assert_eq!(
        ui.entry.as_ref().unwrap().help(),
        "ENTER APPLY  TAB NEXT FIELD  ESC CANCEL"
    );
}

#[test]
fn slash_keeps_classic_question_mark_mapping_in_link_and_next_level_fields() {
    let mut ui = EditorUi::new();
    let mut level = Level::default();
    level.set_tile(0, 0, 'X').unwrap();
    level.exit_targets.push("OLD".into());
    ui.load("room.lvl", &level.to_text()).unwrap();

    ui.begin_entry(Field::Next, "NONE".into());
    ui.key(KeyCode::KeyA, None, true);
    ui.key(KeyCode::KeyS, Some("sub/next"), false);
    assert_eq!(ui.entry.as_ref().unwrap().value, "SUB?NEXT");
    ui.key(KeyCode::Enter, None, false);

    let exit_id = ui
        .state
        .previews
        .draw_instances()
        .find(|instance| instance.is_door())
        .unwrap()
        .id;
    ui.begin_entry(Field::Link(exit_id), String::new());
    ui.key(KeyCode::KeyA, None, true);
    ui.key(KeyCode::KeyS, Some("sub/door"), false);
    assert_eq!(ui.entry.as_ref().unwrap().value, "SUB?DOOR");
    ui.key(KeyCode::Enter, None, false);

    let text = ui.document_text();
    let loaded = Level::parse(&text).unwrap();
    assert_eq!(loaded.next_level, "SUB?NEXT");
    assert_eq!(loaded.exit_target(0), "SUB?DOOR");
    let mut reloaded = EditorUi::new();
    reloaded.load("room.lvl", &text).unwrap();
    assert_eq!(reloaded.document_text(), text);

    ui.begin_entry(Field::Author, String::new());
    ui.key(KeyCode::KeyS, Some("sub/next"), false);
    assert_eq!(ui.entry.as_ref().unwrap().value, "SUB?NEXT");
}

#[test]
fn moving_pointer_out_of_map_clears_sign_text_target() {
    let mut sign = EditorUi::new();
    sign.state.set_tile(0, 0, 'I').unwrap();
    sign.pointer(4.0, 40.0, false, false);
    assert_eq!(sign.cursor, Some((0, 0)));

    sign.pointer(250.0, 40.0, false, false);
    assert_eq!(sign.cursor, None);
    sign.key(KeyCode::KeyE, None, false);

    assert!(sign.entry.is_none());
}

#[test]
fn sign_and_door_text_match_classics_38_character_limit() {
    for (tile, edit_key) in [('I', KeyCode::KeyE), ('X', KeyCode::KeyL)] {
        let mut ui = EditorUi::new();
        ui.state.select(tile).unwrap();
        ui.pointer(4.0, 40.0, true, false);
        ui.pointer(4.0, 40.0, false, false);
        ui.key(edit_key, None, false);
        assert!(ui.entry.is_some(), "{tile} text entry opens");
        ui.key(KeyCode::KeyA, Some(&"x".repeat(50)), false);
        assert_eq!(ui.entry.as_ref().unwrap().value.chars().count(), 38);
        ui.key(KeyCode::Enter, None, false);
        let text = if tile == 'I' {
            ui.state.level.sign_message(0)
        } else {
            ui.state.level.exit_target(0)
        };
        assert_eq!(text.chars().count(), 38);
    }
}
fn choose_palette(ui: &mut EditorUi, tile: char) {
    let index = ui.state.palette.iter().position(|&c| c == tile).unwrap();
    ui.pointer(
        248.0 + (index % 7) as f32 * 10.0,
        40.0 + (index / 7) as f32 * 10.0,
        true,
        false,
    );
    ui.pointer(0.0, 0.0, false, false);
}
fn paint_at(ui: &mut EditorUi, tile: char, x: f32, y: f32) {
    choose_palette(ui, tile);
    ui.pointer(x, y, true, false);
    ui.pointer(x, y, false, false);
}
fn map_has(quads: &[DrawQuad], uv: [f32; 4]) -> bool {
    quads
        .iter()
        .any(|q| q.uv == uv && q.rect[0] < 240.0 && q.rect[1] >= MAP_Y && q.rect[1] < 204.0)
}
#[test]
fn source_large_previews_and_cursor_keep_native_size_and_origin() {
    let atlas = Atlas::load().unwrap();
    for (tile, sprite, size) in [
        ('{', "sMegaMouthTile", [64.0, 32.0]),
        ('S', "sGiantSpiderHang", [32.0, 16.0]),
        ('Y', "sYetiKingLeft", [32.0, 32.0]),
        ('T', "sTombLordLeft", [32.0, 32.0]),
        ('E', "sAlienBossTile", [32.0, 32.0]),
    ] {
        let mut ui = EditorUi::new();
        paint_at(&mut ui, tile, 36.0, 48.0);
        ui.pointer(84.0, 48.0, false, false);
        let frame = atlas.sprite(sprite, 0.0).unwrap();
        assert_eq!(frame.size, size, "original native source dimensions");
        let mut quads = Vec::new();
        ui.draw(&atlas, &mut quads);
        assert!(
            quads.iter().any(|q| q.uv == frame.uv
                && q.rect
                    == [
                        32.0 - frame.origin[0] * 0.5,
                        44.0 - frame.origin[1] * 0.5,
                        size[0] * 0.5,
                        size[1] * 0.5
                    ]),
            "{tile} map artwork must retain its multi-cell footprint"
        );
        let cursor = atlas.sprite(editor_icon(tile).unwrap(), 0.0).unwrap();
        assert!(
            quads.iter().any(|q| q.uv == cursor.uv
                && q.rect
                    == [
                        80.0 - cursor.origin[0] * 0.5,
                        44.0 - cursor.origin[1] * 0.5,
                        cursor.size[0] * 0.5,
                        cursor.size[1] * 0.5
                    ]),
            "{tile} selected cursor must retain native origin/size"
        );
    }
}
#[test]
fn source_off_anchor_erase_removes_preview_without_erasing_saved_anchor() {
    let atlas = Atlas::load().unwrap();
    let mega = atlas.sprite("sMegaMouthTile", 0.0).unwrap();
    let mut ui = EditorUi::new();
    paint_at(&mut ui, '{', 20.0, 48.0);
    let mut quads = Vec::new();
    ui.draw(&atlas, &mut quads);
    ui.pointer(28.0, 48.0, false, true);
    ui.pointer(100.0, 0.0, false, false);
    choose_palette(&mut ui, '0');
    quads.clear();
    ui.draw(&atlas, &mut quads);
    assert_eq!(
        ui.state.level.get_tile(2, 1),
        Some('{'),
        "saved neighbor anchor survives"
    );
    assert_eq!(ui.state.level.get_tile(3, 1), Some('0'));
    assert!(
        !map_has(&quads, mega.uv),
        "right erase destroys the overlapping Mega Mouth preview"
    );
    ui.cancel_pointer();
    quads.clear();
    ui.draw(&atlas, &mut quads);
    assert!(
        !map_has(&quads, mega.uv),
        "focus/input reset must preserve the missing preview"
    );
    let EditorCommand::Play(test) = ui.key(KeyCode::F5, None, false) else {
        panic!("F5");
    };
    assert_eq!(test.level.get_tile(2, 1), Some('{'));
    assert_eq!(
        test.level
            .to_world()
            .entities
            .iter()
            .filter(|e| e.object == "oJaws")
            .count(),
        1,
        "gameplay still loads the saved anchor independently of missing preview"
    );
}
#[test]
fn source_first_rectangle_erase_can_leave_a_live_preview_over_an_empty_cell() {
    let atlas = Atlas::load().unwrap();
    let brick = atlas.sprite("sBrick", 0.0).unwrap();
    let mega = atlas.sprite("sMegaMouthTile", 0.0).unwrap();
    let mut ui = EditorUi::new();
    let mut quads = Vec::new();
    paint_at(&mut ui, '{', 20.0, 48.0);
    ui.draw(&atlas, &mut quads);
    paint_at(&mut ui, '1', 28.0, 48.0);
    quads.clear();
    ui.draw(&atlas, &mut quads);
    assert!(
        map_has(&quads, mega.uv),
        "paint protects off-anchor Mega Mouth"
    );
    ui.pointer(28.0, 48.0, false, true);
    ui.pointer(0.0, 0.0, false, false);
    choose_palette(&mut ui, '0');
    quads.clear();
    ui.draw(&atlas, &mut quads);
    assert_eq!(ui.state.level.get_tile(2, 1), Some('{'));
    assert_eq!(ui.state.level.get_tile(3, 1), Some('0'));
    assert!(!map_has(&quads, mega.uv));
    assert!(
        quads
            .iter()
            .any(|q| q.uv == brick.uv && q.rect == [24.0, 44.0, 8.0, 8.0]),
        "first rectangle hit destroys Mega Mouth, leaving the later brick preview"
    );
    ui.key(KeyCode::KeyZ, None, true);
    quads.clear();
    ui.draw(&atlas, &mut quads);
    assert!(
        map_has(&quads, mega.uv),
        "undo restores live preview room, not just tile grid"
    );
    ui.key(KeyCode::KeyY, None, true);
    quads.clear();
    ui.draw(&atlas, &mut quads);
    assert!(!map_has(&quads, mega.uv));
}
#[test]
fn source_record_selection_observes_family_rebuild_after_button_destruction() {
    let atlas = Atlas::load().unwrap();
    let mut ui = EditorUi::new();
    let mut quads = Vec::new();
    paint_at(&mut ui, '@', 20.0, 48.0);
    ui.draw(&atlas, &mut quads);
    paint_at(&mut ui, 'S', 12.0, 48.0);
    quads.clear();
    ui.draw(&atlas, &mut quads);
    ui.pointer(20.0, 48.0, false, false);
    ui.key(KeyCode::KeyL, None, false);
    assert!(
        ui.entry.is_some(),
        "new instances append: first precise point selects the earlier door"
    );
    ui.key(KeyCode::Enter, None, false);
    ui.pointer(20.0, 48.0, false, false);
    quads.clear();
    ui.draw(&atlas, &mut quads);
    ui.key(KeyCode::KeyL, None, false);
    assert!(
        ui.entry.is_none(),
        "modal button destruction rebuilds query order from depth-sorted room; Spider wins"
    );
}
#[test]
fn source_pointer_jump_does_not_paint_unvisited_cells() {
    let mut ui = editor_with_block_selected();
    ui.pointer(4.0, 48.0, true, false);
    ui.pointer(44.0, 48.0, true, false);
    ui.pointer(44.0, 48.0, false, false);
    assert_eq!(ui.state.level.get_tile(0, 12), Some('1'));
    assert_eq!(ui.state.level.get_tile(5, 12), Some('1'));
    for x in 1..5 {
        assert_eq!(
            ui.state.level.get_tile(x, 12),
            Some('0'),
            "source Step never visits this cell"
        );
    }
}
#[test]
fn source_fresh_editor_is_blank_and_new_discards_old_preview_objects() {
    let mut ui = EditorUi::new();
    assert_eq!(
        ui.state.level,
        Level::default(),
        "source Create fills all cells with zero"
    );
    paint_at(&mut ui, '{', 20.0, 48.0);
    ui.key(KeyCode::KeyN, None, true);
    ui.key(KeyCode::KeyN, None, false);
    ui.key(KeyCode::KeyA, Some("fresh"), false);
    ui.key(KeyCode::Enter, None, false);
    let atlas = Atlas::load().unwrap();
    let mut quads = Vec::new();
    ui.draw(&atlas, &mut quads);
    assert_eq!(ui.state.level, Level::default());
    assert!(!map_has(
        &quads,
        atlas.sprite("sMegaMouthTile", 0.0).unwrap().uv
    ));
}
#[test]
fn source_precise_paint_preserves_a_bow_that_bbox_erase_removes() {
    let atlas = Atlas::load().unwrap();
    let bow = atlas.sprite("sBowTile", 0.0).unwrap();
    let mut ui = EditorUi::new();
    let mut quads = Vec::new();
    paint_at(&mut ui, '}', 36.0, 48.0);
    ui.draw(&atlas, &mut quads);
    // The Bow mask misses both authored +8,+12 and +8,+4 sample points.
    // Selecting eraser and LEFT painting changes levelArray only.
    paint_at(&mut ui, '0', 36.0, 48.0);
    quads.clear();
    ui.draw(&atlas, &mut quads);
    assert_eq!(ui.state.level.get_tile(4, 1), Some('0'));
    assert!(
        map_has(&quads, bow.uv),
        "precise point misses preserve the Bow preview"
    );
    ui.pointer(36.0, 48.0, false, true);
    ui.pointer(0.0, 0.0, false, false);
    quads.clear();
    ui.draw(&atlas, &mut quads);
    assert!(
        !map_has(&quads, bow.uv),
        "right erase uses bbox and destroys the Bow"
    );
}
#[test]
fn source_staged_map_input_waits_for_fixed_ticks_and_stationary_holds_repeat() {
    let atlas = Atlas::load().unwrap();
    let mut ui = editor_with_block_selected();
    ui.stage_pointer(4.0, 48.0, true, false);
    assert_eq!(ui.state.level.get_tile(0, 12), Some('0'));
    let before = ui.state.previews.clone();
    let mut quads = Vec::new();
    for _ in 0..8 {
        ui.draw(&atlas, &mut quads);
    }
    assert_eq!(
        ui.state.previews, before,
        "high-refresh Draw never mutates source state"
    );
    ui.source_tick();
    assert_eq!(ui.state.level.get_tile(0, 12), Some('1'));
    let rng = ui.source_rng().state_bits();
    ui.source_tick();
    assert_ne!(
        ui.source_rng().state_bits(),
        rng,
        "held stationary terrain is freshly created each source Step"
    );
    ui.cancel_pointer();
    let stopped = ui.source_rng().state_bits();
    ui.source_tick();
    assert_eq!(
        ui.source_rng().state_bits(),
        stopped,
        "focus reset ends held paint"
    );
    ui.stage_pointer(12.0, 48.0, true, false);
    ui.stage_pointer(44.0, 48.0, true, false);
    ui.source_tick();
    for x in 1..5 {
        assert_eq!(ui.state.level.get_tile(x, 12), Some('0'));
    }
    assert_eq!(ui.state.level.get_tile(5, 12), Some('1'));
}
#[test]
fn source_editor_ticks_rng_and_live_debris_match_at_30_60_144_240_hz() {
    let mut expected = None;
    for hz in [30, 60, 144, 240] {
        let mut ui = EditorUi::with_source_rng(
            PreviewContext::default(),
            spelunky_core::Rng::new_canonical(239),
        );
        choose_palette(&mut ui, 'B');
        ui.stage_pointer(36.0, 48.0, true, false);
        let mut clock = crate::timing::FixedClock::new();
        let mut ticks = 0;
        for _ in 0..hz {
            for _ in 0..clock.advance(1.0 / hz as f64).ticks {
                ui.source_tick();
                ticks += 1;
            }
        }
        assert_eq!(ticks, 30);
        assert_ne!(
            ui.source_rng().state_bits(),
            239,
            "real block Destroy consumes source RNG"
        );
        if let Some(expected) = &expected {
            assert_eq!(&ui.state.previews, expected, "source state at{hz}Hz");
        } else {
            expected = Some(ui.state.previews.clone());
        }
    }
}
#[test]
fn source_inherited_support_destroy_removes_spike_preview_but_preserves_saved_spike() {
    let atlas = Atlas::load().unwrap();
    let spike = atlas.sprite("sSpikes", 0.0).unwrap();
    for (support, inherited) in [
        ('1', true),
        ('2', true),
        ('3', true),
        ('4', true),
        ('B', false),
    ] {
        let mut ui = EditorUi::new();
        paint_at(&mut ui, support, 36.0, 56.0);
        paint_at(&mut ui, '^', 36.0, 48.0);
        choose_palette(&mut ui, '0');
        ui.pointer(36.0, 56.0, false, true);
        ui.pointer(0.0, 0.0, false, false);
        let mut quads = Vec::new();
        ui.draw(&atlas, &mut quads);
        assert_eq!(ui.state.level.get_tile(4, 1), Some('^'));
        assert_eq!(ui.state.level.get_tile(4, 2), Some('0'));
        assert_eq!(
            map_has(&quads, spike.uv),
            !inherited,
            "resolved{support} Destroy inheritance"
        );
        assert_eq!(ui.source_check_water(), inherited);
        let EditorCommand::Play(test) = ui.key(KeyCode::F5, None, false) else {
            panic!("F5");
        };
        assert!(
            test.level
                .to_world()
                .entities
                .iter()
                .any(|e| e.object == "oSpikes")
                || test
                    .level
                    .to_world()
                    .tiles
                    .iter()
                    .any(|t| t.object == "oSpikes")
        );
    }
}
#[test]
fn source_actual_play_snapshot_return_rebuilds_previews_but_focus_does_not() {
    let atlas = Atlas::load().unwrap();
    let mega = atlas.sprite("sMegaMouthTile", 0.0).unwrap();
    let mut ui = EditorUi::new();
    paint_at(&mut ui, '{', 20.0, 48.0);
    choose_palette(&mut ui, '0');
    ui.pointer(28.0, 48.0, false, true);
    ui.pointer(0.0, 0.0, false, false);
    let mut quads = Vec::new();
    ui.draw(&atlas, &mut quads);
    assert!(!map_has(&quads, mega.uv));
    ui.cancel_pointer();
    ui.source_tick();
    quads.clear();
    ui.draw(&atlas, &mut quads);
    assert!(!map_has(&quads, mega.uv));
    let EditorCommand::Play(test) = ui.key(KeyCode::F5, None, false) else {
        panic!("F5");
    };
    assert_eq!(test.level.get_tile(2, 1), Some('{'));
    ui.return_from_playtest();
    quads.clear();
    ui.draw(&atlas, &mut quads);
    assert!(
        map_has(&quads, mega.uv),
        "source room recreation reloads test.tmp, unlike focus loss"
    );
    assert!(!ui.state.can_undo(), "recreated room has a fresh history");
}
#[test]
fn source_context_changes_preview_block_but_not_cursor_or_editor_tree_leaves() {
    let atlas = Atlas::load().unwrap();
    // An explicit inherited-global boundary; no natural true-city editor route is claimed.
    let mut ui = EditorUi::with_context(PreviewContext {
        city_of_gold: true,
        treasure_vision: false,
    });
    paint_at(&mut ui, 'B', 36.0, 48.0);
    ui.pointer(44.0, 48.0, false, false);
    let mut quads = Vec::new();
    ui.draw(&atlas, &mut quads);
    assert!(
        quads
            .iter()
            .any(|q| q.uv == atlas.sprite("sGoldBlock", 0.0).unwrap().uv
                && q.rect == [32.0, 44.0, 8.0, 8.0])
    );
    assert!(quads.iter().any(
        |q| q.uv == atlas.sprite("sBlock", 0.0).unwrap().uv && q.rect == [40.0, 44.0, 8.0, 8.0]
    ));
    paint_at(&mut ui, '|', 52.0, 48.0);
    paint_at(&mut ui, ')', 60.0, 48.0);
    choose_palette(&mut ui, '0');
    quads.clear();
    ui.draw(&atlas, &mut quads);
    assert!(
        quads
            .iter()
            .any(|q| q.uv == atlas.sprite("sLeaves", 0.0).unwrap().uv && q.rect[0] == 56.0)
    );
    assert!(
        !map_has(&quads, atlas.sprite("sLeavesRight", 0.0).unwrap().uv),
        "TreeTile is not real oTree"
    );
    ui.key(KeyCode::KeyN, None, true);
    ui.key(KeyCode::KeyN, None, false);
    assert!(
        ui.state.previews.context.city_of_gold,
        "NEW preserves globals"
    );
    ui.key(KeyCode::KeyA, Some("gold"), false);
    ui.key(KeyCode::Enter, None, false);
    ui.key(KeyCode::F5, None, false);
    ui.return_from_playtest();
    assert!(
        !ui.state.previews.context.city_of_gold,
        "actual test return clears globals"
    );
}
#[test]
fn source_live_door_text_is_drawn_at_object_origin_and_survives_grid_only_erase() {
    let atlas = Atlas::load().unwrap();
    let mut ui = EditorUi::new();
    paint_at(&mut ui, 'S', 12.0, 48.0);
    paint_at(&mut ui, '@', 20.0, 48.0);
    // S is first in the query array, so use the ordinary metadata adapter
    // before arranging the overlap in a loaded fixture.
    let mut authored = Level::default();
    authored.set_tile(2, 1, '@').unwrap();
    authored.exit_targets = vec!["NEXT".into()];
    ui.load("label.lvl", &authored.to_text()).unwrap();
    paint_at(&mut ui, 'S', 12.0, 48.0);
    ui.pointer(20.0, 48.0, false, false);
    ui.key(KeyCode::KeyL, None, false);
    ui.key(KeyCode::Enter, None, false);
    ui.pointer(20.0, 48.0, false, false);
    choose_palette(&mut ui, '0');
    ui.pointer(20.0, 48.0, false, true);
    ui.pointer(0.0, 0.0, false, false);
    assert_eq!(ui.state.level.get_tile(2, 1), Some('0'));
    let mut quads = Vec::new();
    ui.draw(&atlas, &mut quads);
    let glyph = atlas
        .sprite("sFontSmall", ('N' as u32 - 32) as f64)
        .unwrap();
    assert!(
        quads
            .iter()
            .any(|q| q.uv == glyph.uv && q.rect == [16.0, 44.0, 4.0, 4.0]),
        "live target Draw follows surviving preview"
    );
    ui.pan = [2.25, 1.25];
    quads.clear();
    ui.draw(&atlas, &mut quads);
    let [u, v, w, h] = glyph.uv;
    assert!(
        quads.iter().any(|q| q.rect == [0.0, MAP_Y, 2.0, 2.0]
            && q.uv == [u + w / 2.0, v + h / 2.0, w / 2.0, h / 2.0]),
        "only the lower right quarter of the first letter remains in view"
    );
    assert!(
        ui.state
            .previews
            .draw_instances()
            .any(|i| i.object == "oEntrance")
    );
    let EditorCommand::Export { text, .. } = ui.key(KeyCode::KeyE, None, true) else {
        panic!("export");
    };
    assert!(
        Level::parse(&text).unwrap().exit_targets.is_empty(),
        "saved grid0 omits surviving ghost text"
    );
}
#[test]
fn source_gold_clock_error_is_visible_after_natural_editor_destroy_and_steps() {
    let mut ui = EditorUi::with_source_rng(
        PreviewContext {
            city_of_gold: true,
            ..Default::default()
        },
        spelunky_core::Rng::new_canonical(927),
    );
    paint_at(&mut ui, 'B', 36.0, 48.0);
    choose_palette(&mut ui, '0');
    ui.stage_pointer(36.0, 48.0, false, true);
    ui.source_tick();
    ui.cancel_pointer();
    assert_eq!(ui.source_error(), None, "birth frame runs no gold Step");
    ui.source_tick();
    assert_eq!(ui.source_error(), None, "integer launch needs no clock");
    ui.source_tick();
    assert_eq!(
        ui.source_error(),
        Some(preview::PreviewSourceError::MissingGameClock)
    );
    assert_eq!(ui.status, "SOURCE ERROR: oGame.time IS UNAVAILABLE");
    assert_eq!(ui.state.level.get_tile(4, 1), Some('0'));
}
