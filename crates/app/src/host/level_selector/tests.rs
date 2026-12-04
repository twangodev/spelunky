use super::*;
use crate::{
    host::{custom_level_source, runtime_custom_level_name},
    storage::Store,
};
use spelunky_core::level::Level;

const LOAD_BUTTON: [f32; 2] = [270.0, 33.0];

fn row_position(slot: usize) -> [f32; 2] {
    [30.0, CUSTOM_ROW_TOP + slot as f32 * CUSTOM_ROW_STEP + 7.0]
}

#[test]
fn pointer_rows_match_the_visible_page() {
    let first = LevelPage::new(0, 18);
    for index in 0..10 {
        assert_eq!(
            first.pointer_action(row_position(index)),
            Some(SelectorPointerAction::Row(LevelRow::Level(index)))
        );
    }
    assert_eq!(first.pointer_action(row_position(10)), None);
    let final_page = LevelPage::new(1, 18);
    assert_eq!(
        final_page.pointer_action(row_position(0)),
        Some(SelectorPointerAction::Row(LevelRow::Level(10)))
    );
    assert_eq!(
        final_page.pointer_action(row_position(8)),
        Some(SelectorPointerAction::Row(LevelRow::Import))
    );
    assert_eq!(
        final_page.pointer_action(row_position(9)),
        Some(SelectorPointerAction::Row(LevelRow::Back))
    );
    for outside_row in [LOAD_BUTTON, [13.0, 47.0], [30.0, 54.0], [30., 223.]] {
        assert_eq!(first.pointer_action(outside_row), None);
    }
    assert_eq!(LevelPage::new(0, 0).pointer_action(row_position(2)), None);
}

#[test]
fn custom_load_button_requires_press_and_release_inside_without_leaving() {
    let mut selector = LevelSelector::default();

    selector.press_load(LOAD_BUTTON);
    assert!(selector.release_load(LOAD_BUTTON));
    assert!(
        !selector.release_load(LOAD_BUTTON),
        "release consumes the press"
    );

    selector.press_load(row_position(0));
    selector.move_pointer(true, LOAD_BUTTON);
    assert!(!selector.release_load(LOAD_BUTTON));

    selector.press_load(LOAD_BUTTON);
    selector.move_pointer(true, [310., 50.]);
    selector.move_pointer(true, LOAD_BUTTON);
    assert!(
        !selector.release_load(LOAD_BUTTON),
        "leaving LOAD disarms it until a new press"
    );

    selector.press_load(LOAD_BUTTON);
    selector.cancel_pointer();
    assert!(!selector.release_load(LOAD_BUTTON));
}

#[test]
fn custom_load_button_press_is_disarmed_when_leaving_and_reentering_selector() {
    let mut app = App::new_for_test(Store::fresh_for_test());
    app.screen(Screen::Custom);
    app.cursor = LOAD_BUTTON;
    app.pointer_press();
    assert!(app.level_selector.load_pressed);
    app.screen(Screen::Title);
    app.screen(Screen::Custom);
    assert!(!app.level_selector.release_load(LOAD_BUTTON));
}

#[test]
fn custom_selector_unmapped_key_clears_row_highlight_without_changing_text() {
    let mut app = App::new_for_test(Store::fresh_for_test());
    app.screen = Screen::Custom;
    app.level_selector.filename = "LEVEL".into();
    for (key, text) in [
        (KeyCode::Digit3, Some("#")),
        (KeyCode::PageUp, None),
        (KeyCode::PageDown, None),
    ] {
        app.level_selector.highlighted_row = Some(0);
        app.menu_key(key, text, false);
        assert_eq!(app.level_selector.highlighted_row, None);
        assert_eq!(app.level_selector.filename, "LEVEL");
    }
    app.level_selector.highlighted_row = Some(0);
    app.menu_key(KeyCode::NumpadEnter, None, false);
    assert_eq!(app.level_selector.highlighted_row, Some(0));
}

#[test]
fn custom_menu_pointer_page_controls_reach_later_levels_and_disable_at_edges() {
    let previous = [CUSTOM_PAGE_PREV_LEFT + 1.0, CUSTOM_PAGE_CONTROL_TOP + 1.0];
    let next = [CUSTOM_PAGE_NEXT_LEFT + 1.0, CUSTOM_PAGE_CONTROL_TOP + 1.0];

    assert_eq!(LevelPage::new(0, 23).pointer_action(previous), None);
    assert_eq!(
        LevelPage::new(0, 23).pointer_action(next),
        Some(SelectorPointerAction::Page(1))
    );
    assert_eq!(
        LevelPage::new(1, 23).pointer_action(previous),
        Some(SelectorPointerAction::Page(0))
    );
    assert_eq!(
        LevelPage::new(1, 23).pointer_action(next),
        Some(SelectorPointerAction::Page(2))
    );
    assert_eq!(
        LevelPage::new(2, 23).pointer_action(previous),
        Some(SelectorPointerAction::Page(1))
    );
    assert_eq!(LevelPage::new(2, 23).pointer_action(next), None);
    assert_eq!(LevelPage::new(0, 0).pointer_action(next), None);
}

#[test]
fn custom_selector_page_boundaries_match_ten_level_source_pages() {
    for (count, last) in [(0, 0), (1, 0), (10, 0), (11, 1), (20, 1), (21, 2)] {
        let first = LevelPage::new(0, count);
        let final_page = LevelPage::new(usize::MAX, count);
        assert_eq!(first.last, last, "catalog of {count}");
        assert_eq!(final_page.index, last);
        assert_eq!(final_page.levels, last * CUSTOM_LEVELS_PER_PAGE..count);
        assert_eq!(first.turn(PageDirection::Previous), None);
        assert_eq!(final_page.turn(PageDirection::Next), None);
        assert_eq!(first.turn(PageDirection::Next), (last > 0).then_some(1));
    }
}

#[test]
fn custom_selector_mouse_page_then_enter_loads_the_clicked_source_record() {
    let mut store = Store::fresh_for_test();
    store.data.custom_levels = (0..11)
        .map(|index| {
            let mut level = Level::default();
            if index == 10 {
                level.set_tile(3, 4, '8').unwrap();
            }
            (format!("level{index:02}.lvl"), level.to_text())
        })
        .collect();
    let mut app = App::new_for_test(store);
    app.screen = Screen::Custom;

    app.cursor = [CUSTOM_PAGE_NEXT_LEFT + 1.0, CUSTOM_PAGE_CONTROL_TOP + 1.0];
    app.pointer_release();
    assert_eq!(app.level_selector.page, 1);
    assert!(app.level_selector.highlighted_row.is_none());

    app.cursor = row_position(0);
    app.pointer_release();
    assert_eq!(app.level_selector.filename, "level10.lvl");
    assert_eq!(app.level_selector.highlighted_row, Some(10));

    app.menu_key(KeyCode::Enter, None, false);
    assert_eq!(app.screen, Screen::Playing);
    assert!(
        app.game
            .as_ref()
            .unwrap()
            .world
            .entities
            .iter()
            .any(|entity| entity.object == "oDiamond"),
        "confirm must load the page-two entry that was clicked"
    );
}

#[test]
fn custom_selector_uses_arrow_keys_for_pages_and_never_for_row_selection() {
    let contents = Level::default().to_text();
    let mut store = Store::fresh_for_test();
    store.data.custom_levels = (0..25)
        .map(|index| (format!("level{index:02}"), contents.clone()))
        .collect();
    let mut app = App::new_for_test(store);
    app.screen = Screen::Custom;

    for (page, key, next) in [
        (0, KeyCode::ArrowUp, 0),
        (0, KeyCode::ArrowDown, 1),
        (1, KeyCode::ArrowUp, 0),
        (1, KeyCode::ArrowDown, 2),
        (2, KeyCode::ArrowDown, 2),
        (1, KeyCode::PageDown, 1),
    ] {
        app.level_selector.page = page;
        app.level_selector.highlighted_row = Some(7);
        app.menu_key(key, None, false);
        assert_eq!(app.level_selector.page, next);
        assert!(app.level_selector.highlighted_row.is_none());
    }
}

#[test]
fn custom_selector_return_keeps_the_name_but_restarts_at_source_page_one() {
    let first = "retry-flow-regression-a";
    let second = "retry-flow-regression-b";
    let level = Level::default().to_text();
    let mut store = Store::fresh_for_test();
    store.data.custom_levels.insert(first.into(), level.clone());
    store.data.custom_levels.insert(second.into(), level);

    let mut app = App::new_for_test(store);
    app.level_selector.filename = first.into();
    app.level_selector.page = 1;
    app.level_selector.highlighted_row = Some(1);
    app.screen(Screen::Custom);
    let second_index = app
        .selectable_level_names()
        .iter()
        .position(|name| name == second)
        .unwrap();
    assert_eq!(app.level_selector.page, 0);
    assert_eq!(app.level_selector.highlighted_row, None);
    assert_eq!(app.level_selector.filename, first);

    app.menu_key(KeyCode::ArrowDown, None, false);
    assert_eq!(app.level_selector.page, 0);
    assert_eq!(app.level_selector.highlighted_row, None);
    assert_eq!(app.level_selector.filename, first);

    app.cursor = row_position(second_index);
    app.pointer_press();
    app.pointer_release();
    assert_eq!(app.level_selector.highlighted_row, Some(second_index));
    assert_eq!(app.level_selector.filename, second);

    app.menu_key(KeyCode::ArrowDown, None, false);
    assert_eq!(app.level_selector.highlighted_row, None);
    assert_eq!(app.level_selector.filename, second);
    app.menu_key(KeyCode::Enter, None, false);
    assert_eq!(app.screen, Screen::Playing);
    assert_eq!(
        app.game.as_ref().unwrap().world.name,
        runtime_custom_level_name(second)
    );
}

#[test]
fn custom_selector_load_button_uses_name_field_while_import_or_back_is_highlighted() {
    let name = "load-field-regression.lvl";
    let contents = Level::default().to_text();
    for selection in [1, 2] {
        let mut store = Store::fresh_for_test();
        store
            .data
            .custom_levels
            .insert(name.into(), contents.clone());
        let mut app = App::new_for_test(store);
        app.screen(Screen::Custom);
        app.level_selector.highlighted_row = Some(selection);
        app.cursor = LOAD_BUTTON;

        app.pointer_press();
        app.pointer_release();
        assert_eq!(app.screen, Screen::Custom);
        assert_eq!(app.message, "NO SUCH LEVEL EXISTS!");

        app.level_selector.filename = name.into();
        app.pointer_press();
        app.pointer_release();
        assert_eq!(app.screen, Screen::Playing);
        assert_eq!(
            app.game.as_ref().unwrap().world.name,
            runtime_custom_level_name(name)
        );
    }
}

#[test]
fn enter_after_selector_reset_uses_empty_filename_and_keeps_the_selector_open() {
    let mut app = App::new_for_test(Store::fresh_for_test());
    app.level_selector.page = 2;
    app.level_selector.highlighted_row = Some(17);
    app.screen(Screen::Custom);
    assert_eq!(app.level_selector.page, 0);
    assert_eq!(app.level_selector.highlighted_row, None);
    app.menu_key(KeyCode::Enter, None, false);
    assert_eq!(app.screen, Screen::Custom);
    assert_eq!(app.message, "NO SUCH LEVEL EXISTS!");
}
#[test]
fn custom_selector_hides_internal_files_but_lists_unreadable_entries() {
    let levels = std::collections::BTreeMap::from([
        ("!internal.lvl".into(), "hidden".into()),
        ("alpha.lvl".into(), "visible".into()),
        ("!backup.lvl".into(), "hidden".into()),
        ("beta.lvl".into(), "visible".into()),
        ("sub/room".into(), "linked only".into()),
    ]);
    let unreadable = std::collections::BTreeSet::from(["unreadable.lvl".into()]);
    assert_eq!(
        visible_custom_level_names(&levels, &unreadable),
        ["alpha.lvl", "beta.lvl", "sub/room", "unreadable.lvl"]
    );
    assert!(!levels.contains_key("unreadable.lvl"));
}

#[test]
fn custom_selector_types_source_level_names_and_resolves_case_insensitively() {
    let mut name = String::new();
    for (key, character) in [
        (KeyCode::KeyR, "r"),
        (KeyCode::KeyO, "o"),
        (KeyCode::KeyO, "o"),
        (KeyCode::KeyM, "m"),
    ] {
        assert!(source_custom_level_text(&mut name, key, Some(character)));
    }
    assert_eq!(name, "ROOM");
    assert!(source_custom_level_text(
        &mut name,
        KeyCode::Backspace,
        None
    ));
    assert_eq!(name, "ROO");
    assert_eq!(source_custom_level_path_key(&name).as_deref(), Some("roo"));

    let mut hidden_name = String::new();
    assert!(source_custom_level_text(
        &mut hidden_name,
        KeyCode::Digit1,
        Some("!")
    ));
    for (key, character) in [
        (KeyCode::KeyS, "s"),
        (KeyCode::KeyE, "e"),
        (KeyCode::KeyC, "c"),
        (KeyCode::KeyR, "r"),
        (KeyCode::KeyE, "e"),
        (KeyCode::KeyT, "t"),
    ] {
        assert!(source_custom_level_text(
            &mut hidden_name,
            key,
            Some(character)
        ));
    }
    assert_eq!(hidden_name, "!SECRET");
    let levels = std::collections::BTreeMap::from([
        ("!secret".into(), "hidden room".into()),
        ("room.lvl".into(), "double-extension room".into()),
    ]);
    assert_eq!(
        custom_level_source(
            &levels,
            &source_custom_level_path_key(&hidden_name).unwrap()
        ),
        Some("hidden room")
    );

    assert_eq!(
        source_custom_level_path_key("Room.LVL").as_deref(),
        Some("room.lvl")
    );
    assert_eq!(
        custom_level_source(&levels, &source_custom_level_path_key("Room.LVL").unwrap()),
        Some("double-extension room")
    );
    let before = hidden_name.clone();
    assert!(!source_custom_level_text(
        &mut hidden_name,
        KeyCode::Digit3,
        Some("#")
    ));
    assert_eq!(hidden_name, before);
}

#[test]
fn source_title_f3_opens_custom_levels_and_clears_stale_custom_context() {
    let mut app = App::new_for_test(Store::fresh_for_test());
    let mut title = spelunky_core::Game::shell(7, spelunky_core::RulesPreset::Classic);
    title.load_hub(spelunky_core::hub::HubKind::Title);
    title.flags.insert("custom".into());
    title.flags.insert("custom_level".into());
    title.flags.insert("custom_level:prior.lvl".into());
    title.flags.insert("editor_test".into());
    title.flags.insert("source_load_level_menu".into());
    app.game = Some(title);
    app.screen = Screen::Playing;
    app.level_selector.filename = "prior.lvl".into();

    app.key(KeyCode::F3, None, None);

    assert_eq!(app.screen, Screen::Custom);
    assert!(app.level_selector.filename.is_empty());
    let game = app.game.as_ref().unwrap();
    assert_eq!(game.world.name, "rTitle");
    assert_eq!(game.world.level, 0);
    assert!(!game.flags.contains("custom"));
    assert!(!game.flags.contains("custom_level"));
    assert!(
        !game
            .flags
            .iter()
            .any(|flag| flag.starts_with("custom_level:"))
    );
    assert!(!game.flags.contains("editor_test"));
    assert!(game.flags.contains("source_load_level_menu"));
    assert!(game.flags.contains("source_music_stopped"));
    assert_eq!(game.data.get("currLevel"), Some(&1.0));
}
