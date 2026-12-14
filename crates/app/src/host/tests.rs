use super::{diagnostics::frame_snapshot, level_selector::visible_custom_level_names};
use crate::atlas::quad_matches_sprite_frame;

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn normal_host_transition_loads_level_two_after_natural_seed_zero_exit() {
    use super::{App, Screen};
    use crate::storage::Store;
    use spelunky_core::{
        Area, Game, GenerationRevision, InputFrame, PlayerState, RulesPreset, RunState, Vec2,
        ending::EndingStage,
    };
    use std::time::{Duration, Instant};

    let mut game = Game::new(0, RulesPreset::Classic);
    assert_eq!(
        game.generation_revision,
        GenerationRevision::SourceClassicV2
    );
    assert_eq!(game.world.area, Area::Mines);
    assert_eq!(game.world.entrance, Vec2::new(424.0, 40.0));
    assert_eq!(game.world.exit, Vec2::new(584.0, 504.0));
    assert_eq!(game.player.pos, game.world.entrance);
    assert_eq!(game.player.health, 4.0);
    assert!(game.world.entities.iter().any(|entity| {
        entity.alive && matches!(entity.object.as_str(), "oCaveman" | "oArrowTrapLeft")
    }));

    // Follow the generated open corridor with only source-tick controls.
    // The game, its player, and every generated entity stay naturally set
    // up from Game::new while the controller consumes actual positions.
    let mut waypoint = 0;
    let mut previous_x = game.player.pos.x;
    let mut stuck_ticks = 0_u8;
    let mut jump_ticks = 0_u8;
    for _ in 0..320 {
        if waypoint == 0 && game.player.pos.y >= 150.0 {
            waypoint = 1;
        }
        if waypoint == 1 && game.player.pos.y >= 180.0 {
            waypoint = 2;
        }
        if waypoint == 2 && game.player.pos.y >= 220.0 {
            waypoint = 3;
        }
        if waypoint == 3 && game.player.pos.y >= 280.0 {
            waypoint = 4;
        }
        let target_x = match waypoint {
            0 => 264.0,
            1 => 248.0,
            2 => 168.0,
            3 => 120.0,
            _ => game.world.exit.x,
        };
        let dx = target_x - game.player.pos.x;
        let direction = if dx.abs() < 2.0 {
            0
        } else if dx > 0.0 {
            1
        } else {
            -1
        };
        let made_no_progress = direction != 0 && (game.player.pos.x - previous_x).abs() < 0.5;
        if made_no_progress && (game.player.grounded || game.player.state == PlayerState::Hanging) {
            stuck_ticks = stuck_ticks.saturating_add(1);
        } else {
            stuck_ticks = 0;
        }
        if stuck_ticks >= 3 && jump_ticks == 0 {
            jump_ticks = 8;
            stuck_ticks = 0;
        }
        let jump = jump_ticks > 0;
        let jump_pressed = jump_ticks == 8;
        jump_ticks = jump_ticks.saturating_sub(1);
        let near_exit = (game.player.pos.x - game.world.exit.x).abs() < 34.0
            && (game.player.pos.y - game.world.exit.y).abs() < 44.0;
        game.step(&InputFrame {
            left: direction < 0,
            right: direction > 0,
            run: true,
            jump,
            jump_pressed,
            up: near_exit,
            ..InputFrame::default()
        });
        previous_x = game.player.pos.x;
        if game.state != RunState::Playing {
            break;
        }
    }
    assert_eq!(game.state, RunState::Ending);
    assert!(game.player.pos.distance(game.world.exit) < 1.0);
    assert_eq!(game.player.health, 3.0);
    assert_eq!((game.player.bombs, game.player.ropes), (4.0, 4.0));

    for _ in 0..100 {
        if game
            .ending
            .as_ref()
            .is_none_or(|ending| ending.stage != EndingStage::Exit)
        {
            break;
        }
        game.step(&InputFrame::default());
    }
    assert_eq!(game.ending.as_ref().unwrap().stage, EndingStage::Transition);
    game.step(&InputFrame {
        start_pressed: true,
        ..InputFrame::default()
    });
    for tick in 0..600 {
        if game.state == RunState::Transition {
            break;
        }
        game.step(&InputFrame {
            attack_pressed: tick % 2 == 0,
            ..InputFrame::default()
        });
    }
    assert_eq!(game.state, RunState::Transition);
    assert_eq!(game.world.name, "rTransition1");
    assert_eq!(game.ending.as_ref().unwrap().stage, EndingStage::Complete);

    // The production host notices the naturally reached transition state
    // on its next fixed update and runs App::transition itself. No test
    // call bypasses the host callback to generate the next level.
    let mut app = App::new_for_test(Store::fresh_for_test());
    app.game = game;
    app.screen = Screen::Playing;
    app.epoch = Instant::now() - Duration::from_millis(40);
    app.timing.reset(0.0);
    app.update();

    let game = &app.game;
    assert_eq!(game.state, RunState::Playing);
    assert_eq!(game.world.level, 2);
    assert_eq!(game.world.area, Area::Mines);
    assert_eq!(game.world.entrance, Vec2::new(376.0, 72.0));
    assert_eq!(game.world.exit, Vec2::new(280.0, 504.0));
    assert_eq!(game.player.pos, game.world.entrance);
    assert_eq!(game.player.health, 3.0);
    assert_eq!((game.player.bombs, game.player.ropes), (4.0, 4.0));
}

fn set_name_through_editor_button(editor: &mut super::EditorUi, name: &str) {
    use winit::keyboard::KeyCode;

    editor.pointer(20.0, 212.0, true, false);
    editor.pointer(20.0, 212.0, false, false);
    for _ in 0..editor.level_name().chars().count() {
        editor.key(KeyCode::Backspace, None, false);
    }
    editor.key(KeyCode::KeyA, Some(name), false);
    editor.key(KeyCode::Enter, None, false);
    for _ in 0..6 {
        editor.key(KeyCode::Enter, None, false);
    }
}

#[test]
fn system_cursor_visibility_matches_classic_selector_and_editor_modes() {
    use super::{Screen, source_cursor_visible};
    use crate::editor_ui::EditorUi;
    use winit::keyboard::KeyCode;

    let mut editor = EditorUi::new();
    assert!(source_cursor_visible(Screen::Editor, &editor));
    assert!(source_cursor_visible(Screen::Custom, &editor));
    assert!(!source_cursor_visible(Screen::Title, &editor));
    assert!(!source_cursor_visible(
        Screen::Settings(SettingsOrigin::Title),
        &editor
    ));

    editor.begin_open_level_name(String::new());
    assert!(!source_cursor_visible(Screen::Editor, &editor));
    let _ = editor.key(KeyCode::Escape, None, false);
    assert!(source_cursor_visible(Screen::Editor, &editor));

    let _ = editor.key(KeyCode::Escape, None, false);
    assert!(!source_cursor_visible(Screen::Editor, &editor));
}

#[test]
fn successful_level_import_restores_cursor_after_replacing_editor_modal() {
    let mut app = App::new_for_test(Store::fresh_for_test());
    app.screen = Screen::Editor;
    app.editor.begin_open_level_name(String::new());
    app.apply_source_cursor_visibility();
    assert!(!app.system_cursor_visible);

    let mut level = spelunky_core::level::Level::default();
    level.set_tile(0, 0, '1').unwrap();
    let source = level.to_text();
    let mut expected_rng = app.game.rng.clone();
    let _ = expected_rng.range(10);
    let _ = expected_rng.range(100);
    app.import_level(r"C:\levels\Dropped.LvL.lvl".into(), source.clone());

    assert_eq!(app.store.data.custom_levels["dropped.lvl"], source);
    assert_eq!(app.editor.level_name(), "dropped.lvl.lvl");
    assert_eq!(app.game.rng.state_bits(), expected_rng.state_bits());
    assert_eq!(
        app.editor.source_rng().state_bits(),
        expected_rng.state_bits()
    );
    assert!(app.editor.is_source_edit_mode());
    assert!(app.system_cursor_visible);
    assert!(source_cursor_visible(app.screen, &app.editor));
}

#[test]
fn browser_resume_requires_the_document_and_canvas_to_be_focused() {
    use super::browser_resume_focus;

    assert!(browser_resume_focus(true, true));
    assert!(
        !browser_resume_focus(false, true),
        "a focused canvas in a document without window focus is not active"
    );
    assert!(
        !browser_resume_focus(true, false),
        "a focused document with another active element must not resume canvas input"
    );
}

#[test]
fn browser_terminal_notice_parks_future_frames() {
    use super::browser_frame_is_needed;

    assert!(browser_frame_is_needed(false, true, false));
    assert!(
        !browser_frame_is_needed(true, true, false),
        "the final end-card frame is rendered before the next scheduling decision"
    );
    assert!(
        !browser_frame_is_needed(false, false, false),
        "browser rendering stops when the canvas loses focus"
    );
    assert!(
        !browser_frame_is_needed(false, true, true),
        "browser rendering stops while the page is hidden"
    );
}

#[test]
fn title_credits_completion_ends_the_session_and_keeps_final_stats() {
    use spelunky_core::{
        RulesPreset,
        ending::{EndingKind, EndingStage, EndingState},
        statistics::LifetimeCounter,
    };

    let mut app = App::new_for_test(Store::fresh_for_test());
    app.game = Game::shell(19, RulesPreset::Classic);
    app.game.state = RunState::Ending;
    app.game.ending = Some(EndingState::new(
        &app.game,
        EndingKind::TitleCredits,
        EndingStage::Complete,
    ));
    app.game.flags.insert("app_exit_requested".into());
    app.game
        .lifetime_stats
        .increment(LifetimeCounter::TotalChests);

    assert!(app.handle_room_exit());

    assert_eq!(app.exit_requested, cfg!(not(target_arch = "wasm32")));
    assert_eq!(app.browser_ended, cfg!(target_arch = "wasm32"));
    #[cfg(not(target_arch = "wasm32"))]
    assert_eq!(app.screen, Screen::Playing);
    #[cfg(target_arch = "wasm32")]
    assert_eq!(app.screen, Screen::Title);
    assert_eq!(app.game.state, RunState::Ending);
    assert!(!app.game.flags.contains("app_exit_requested"));
    assert_eq!(app.store.data.lifetime_stats.total_chests, 1);
}

#[test]
fn screen_transitions_keep_gameplay_levels_when_source_keeps_them() {
    use super::{Screen, screen_transition_preserves_gameplay_levels};

    assert!(screen_transition_preserves_gameplay_levels(
        Screen::Playing,
        Screen::Pause
    ));
    assert!(screen_transition_preserves_gameplay_levels(
        Screen::Pause,
        Screen::Playing
    ));
    assert!(screen_transition_preserves_gameplay_levels(
        Screen::Playing,
        Screen::Donation
    ));
    assert!(!screen_transition_preserves_gameplay_levels(
        Screen::Title,
        Screen::Playing
    ));
    assert!(!screen_transition_preserves_gameplay_levels(
        Screen::Pause,
        Screen::Settings(SettingsOrigin::Pause)
    ));
}

#[test]
fn only_pause_resume_reactivates_source_instances() {
    use super::{Screen, reactivate_instances_after_pause};
    use spelunky_core::{Game, RulesPreset, Vec2};

    let mut game = Game::shell(42, RulesPreset::Classic);
    let spider = game.spawn("oSpider", Vec2::new(600.0, 120.0));
    game.world.entity_mut(spider).unwrap().engine_active = false;

    reactivate_instances_after_pause(Screen::Pause, Screen::Playing, &mut game);

    assert!(game.world.entity(spider).unwrap().engine_active);
    game.world.entity_mut(spider).unwrap().engine_active = false;

    reactivate_instances_after_pause(Screen::Title, Screen::Playing, &mut game);

    assert!(!game.world.entity(spider).unwrap().engine_active);
}

#[test]
fn cheat_menu_returns_to_the_screen_that_opened_it() {
    for (origin, expected) in [
        (Screen::Playing, Screen::Playing),
        (Screen::Pause, Screen::Pause),
        (Screen::Title, Screen::Pause),
    ] {
        let mut app = App::new_for_test(Store::fresh_for_test());
        app.screen = origin;
        app.open_cheats();
        app.key(KeyCode::Escape, None, None);
        assert_eq!(app.screen, expected);
    }
}

#[test]
fn returning_from_pause_to_title_clears_campaign_gear_before_challenge_routes() {
    use spelunky_core::{Game, RulesPreset, hub::HubKind};

    let mut game = Game::new(42, RulesPreset::Classic);
    game.player.health = 2.0;
    game.player.bombs = 19.0;
    game.player.ropes = 23.0;
    game.player.money = 9876;
    game.player.equipment.insert("Jetpack".into());
    game.flags.insert("cityOfGold".into());
    game.data.insert("time".into(), 12_345.0);

    let mut app = App::new_for_test(Store::fresh_for_test());
    app.game = game;
    app.screen = Screen::Pause;
    app.selection = 2;
    app.menu_key(KeyCode::Enter);
    assert_eq!(app.screen, Screen::Title);
    let game = &mut app.game;
    game.load_hub(HubKind::Title);
    assert!(!game.player.has("Jetpack"));
    assert_eq!(game.player.health, 4.0);
    assert_eq!(game.player.bombs, 4.0);
    assert_eq!(game.player.ropes, 4.0);
    assert_eq!(game.player.money, 0);
    assert!(!game.flags.contains("cityOfGold"));

    // The authored title Scores portal is the route to challenge rooms.
    game.load_hub(HubKind::Scores);
    game.load_hub(HubKind::Sun);
    assert_eq!(game.player.health, 8.0);
    assert_eq!(game.player.bombs, 4.0);
    assert_eq!(game.player.ropes, 4.0);
    assert_eq!(game.player.money, 0);
    assert!(!game.player.has("Jetpack"));

    app.game = Game::new(43, RulesPreset::Classic);
    app.editor_play = true;
    for (selection, expected) in [(2, Screen::Editor), (3, Screen::Title)] {
        app.screen = Screen::Pause;
        app.selection = selection;
        app.menu_key(KeyCode::Enter);
        assert_eq!(app.screen, expected);
        assert!(!app.game.flags.contains("reset_run_on_hub"));
    }
}

#[test]
fn settings_opened_from_pause_preserves_room_music_and_suppresses_slider_actions() {
    for action in [
        SettingsAudioAction::PreviewCave,
        SettingsAudioAction::StopAllMusic,
    ] {
        assert_eq!(
            settings_audio_action_for_screen(Some(SettingsOrigin::Pause), Some(action)),
            None
        );
        assert_eq!(
            settings_audio_action_for_screen(Some(SettingsOrigin::Title), Some(action)),
            Some(action)
        );
    }
}

#[test]
fn record_rows_use_whole_seconds_and_reserve_the_win_column() {
    use spelunky_core::RulesPreset;
    let mut game = Game::shell(7, RulesPreset::Classic);
    game.state = RunState::Dead;
    let mut run = campaign_record(&game).unwrap();
    run.score = 500;
    run.level = 8;
    run.elapsed_ms = Some(12_999);
    run.kills = 1;
    run.rescues = 2;
    assert_eq!(record_line(&run), "$500     L08  12.0S K001 R02 CLASSIC ");
    run.rules = RulesPreset::Assisted;
    run.won = true;
    assert_eq!(record_line(&run), "$500     L08  12.0S K001 R02 ASSIST WIN");
}

#[test]
fn lifetime_stats_panel_shows_every_source_scalar_in_order_and_table_totals() {
    let stats = spelunky_core::statistics::LifetimeStats {
        enemy_kills: [4; 22],
        enemy_deaths: [2; 24],
        level_deaths: [1; 16],
        misc_deaths: [3; 12],
        total_crates: 1,
        total_chests: 2,
        idols_grabbed: 3,
        idols_converted: 4,
        damsels_grabbed: 5,
        kisses_bought: 6,
        damsels_bought: 7,
        damsels_saved_total: 8,
        damsels_killed_total: 9,
        items_bought: 10,
        items_stolen: 11,
        dice_games_played: 12,
        dice_games_won: 13,
        dice_games_lost: 14,
        total_monkey_kills: 15,
    };

    assert_eq!(
        lifetime_stats_summary_lines(&stats),
        [
            "CRATES OPENED: 1   CHESTS OPENED: 2",
            "IDOLS GRABBED: 3   IDOLS CONVERTED: 4",
            "DAMSELS GRABBED: 5",
            "KISSES BOUGHT: 6",
            "DAMSELS BOUGHT: 7",
            "DAMSELS SAVED: 8",
            "DAMSELS KILLED: 9",
            "ITEMS BOUGHT: 10   ITEMS STOLEN: 11",
            "DICE GAMES PLAYED: 12",
            "DICE GAMES WON: 13   DICE GAMES LOST: 14",
            "LEVEL DEATHS: 16   ENEMY DEATHS: 48",
            "MISC DEATHS: 36   ENEMY KILLS: 103",
        ]
        .map(str::to_owned)
    );
}

#[test]
fn startup_fullscreen_matches_classic_native_default_and_browser_gesture_rules() {
    assert_eq!(
        startup_fullscreen_attribute(false, true),
        Some(winit::window::Fullscreen::Borderless(None))
    );
    assert_eq!(startup_fullscreen_attribute(false, false), None);
    assert_eq!(startup_fullscreen_attribute(true, true), None);
    assert_eq!(startup_fullscreen_attribute(true, false), None);
}

#[test]
fn fullscreen_preference_tracks_actual_browser_state_only_when_it_changes() {
    let mut saved = true;
    assert!(reconcile_fullscreen_preference(&mut saved, false));
    assert!(!saved);
    assert!(!reconcile_fullscreen_preference(&mut saved, false));
    assert!(reconcile_fullscreen_preference(&mut saved, true));
    assert!(saved);
}

#[test]
fn menu_music_mute_and_focus_audio_pause_are_independent_policies() {
    assert_eq!(
        audio_policy(Screen::Playing, true, false),
        AudioPolicy {
            pause_all: false,
            mute_music: false,
        }
    );
    assert_eq!(
        audio_policy(Screen::Pause, true, false),
        AudioPolicy {
            pause_all: false,
            mute_music: true,
        }
    );
    assert_eq!(
        audio_policy(Screen::Cheats(CheatsOrigin::Pause), true, false),
        AudioPolicy {
            pause_all: false,
            mute_music: true,
        }
    );
    assert_eq!(
        audio_policy(Screen::Playing, false, false),
        AudioPolicy {
            pause_all: true,
            mute_music: false,
        }
    );
    assert_eq!(
        audio_policy(Screen::Pause, false, false),
        AudioPolicy {
            pause_all: true,
            mute_music: true,
        }
    );
    assert_eq!(
        audio_policy(Screen::Playing, true, true),
        AudioPolicy {
            pause_all: true,
            mute_music: false,
        }
    );
    assert_eq!(
        audio_policy(Screen::Settings(SettingsOrigin::Pause), true, false),
        AudioPolicy {
            pause_all: false,
            mute_music: true,
        }
    );
    assert_eq!(
        audio_policy(Screen::Settings(SettingsOrigin::Title), true, false),
        AudioPolicy {
            pause_all: false,
            mute_music: false,
        }
    );
}

#[test]
fn editor_import_keeps_fresh_control_when_focus_returns() {
    let mut editor = EditorUi::new();
    let mut control = true;
    // Exercise a focus loss/reset followed by a fresh modifier update
    // before focus gain. Use the actual editor shortcut route; this
    // component ordering does not prove a particular browser trace.
    clear_control_on_focus_loss(&mut control, false);
    assert!(!control);
    assert!(matches!(
        editor.key(KeyCode::KeyI, None, control),
        EditorCommand::None
    ));
    control = true; // ModifiersChanged(Control)
    clear_control_on_focus_loss(&mut control, true);
    assert!(matches!(
        editor.key(KeyCode::KeyI, None, control),
        EditorCommand::Import
    ));
    assert!(matches!(
        editor.key(KeyCode::KeyO, None, control),
        EditorCommand::Import
    ));
    // The next release is authoritative, and a plain I must not import.
    control = false; // ModifiersChanged(empty)
    clear_control_on_focus_loss(&mut control, true);
    assert!(matches!(
        editor.key(KeyCode::KeyI, None, control),
        EditorCommand::None
    ));
}

#[test]
fn editor_focus_loss_still_clears_stale_control_without_modifier_event() {
    let mut editor = EditorUi::new();
    let mut control = true;
    clear_control_on_focus_loss(&mut control, false);
    clear_control_on_focus_loss(&mut control, true);
    assert!(!control);
    assert!(matches!(
        editor.key(KeyCode::KeyI, None, control),
        EditorCommand::None
    ));
    // A newly pressed Control permits a new import after returning.
    control = true;
    assert!(matches!(
        editor.key(KeyCode::KeyI, None, control),
        EditorCommand::Import
    ));
}

#[test]
fn browser_lifecycle_suspension_clears_control_without_blur_or_modifier_release() {
    let mut editor = EditorUi::new();
    let mut control = true; // Control was held when the page was suspended.

    // `suspended()` clears this before lifecycle resume. No Focused(false)
    // or ModifiersChanged(empty) event is required to reach the safe state.
    clear_control_for_browser_lifecycle_suspension(&mut control);
    assert!(!control);
    assert!(browser_resume_focus(true, true));
    assert!(matches!(
        editor.key(KeyCode::KeyI, None, control),
        EditorCommand::None
    ));

    // A real Control press after resume still enables editor shortcuts.
    control = true; // ModifiersChanged(Control)
    assert!(matches!(
        editor.key(KeyCode::KeyI, None, control),
        EditorCommand::Import
    ));
}

#[test]
fn host_input_audit_attack_binding_reaches_title_confirm() {
    for (binding, key, label) in [
        ("unsupported", KeyCode::KeyX, "X"),
        ("unsupported, KeyJ", KeyCode::KeyJ, "J"),
        ("", KeyCode::KeyX, "UNBOUND"),
    ] {
        let mut saved = crate::storage::SaveData::default();
        saved
            .settings
            .bindings
            .insert("attack".into(), binding.into());
        let loaded = crate::storage::SaveData::from_json(&saved.to_json().unwrap()).unwrap();
        let mut input = InputState::default();
        input.set_bindings(&loaded.settings.bindings);
        assert_eq!(input.action_label("attack"), label);
        input.key(key, true, false);
        let active = binding != "";
        assert_eq!(input.take_tick().attack_pressed, active);
        let expected = if active { KeyCode::Enter } else { key };
        assert_eq!(menu_navigation_key(Screen::Title, &input, key), expected);
        assert_eq!(menu_navigation_key(Screen::Pause, &input, key), key);
    }
}

#[test]
fn title_attack_bindings_precede_f4_and_f7_host_shortcuts() {
    let mut app = App::new_for_test(Store::fresh_for_test());
    app.input
        .set_bindings(&BTreeMap::from([("attack".into(), "F4,F7".into())]));
    for key in [KeyCode::F4, KeyCode::F7] {
        app.screen = Screen::Title;
        app.selection = 8;
        app.key(key, None, None);
        assert_eq!(app.screen, Screen::Stats);
    }
    assert!(!source_menu_attack_binding(
        Screen::Settings(SettingsOrigin::Title),
        &app.input,
        KeyCode::F4
    ));
}

#[test]
fn title_menu_confirmation_matches_classic_enter_attack_and_start_routes() {
    // Classic oTitle accepts Enter, Escape, checkAttackPressed(), and
    // checkStartPressed(); Escape opens the authored title hub, while
    // Attack and controller Start confirm the selected app-menu row.
    let mut input = InputState::default();
    input.set_bindings(&crate::storage::Settings::default().bindings);

    for jump_key in [KeyCode::KeyZ] {
        input.key(jump_key, true, false);
        assert!(input.take_tick().jump_pressed, "{jump_key:?} is a jump key");
        let mapped = menu_navigation_key(Screen::Title, &input, jump_key);
        assert_eq!(mapped, jump_key);
        input.key(jump_key, false, false);
        input.take_tick();
    }
    input.key(KeyCode::Space, true, false);
    let space_tick = input.take_tick();
    assert!(
        !space_tick.jump_pressed,
        "Space is not a Classic jump default"
    );
    assert_eq!(
        menu_navigation_key(Screen::Title, &input, KeyCode::Space),
        KeyCode::Space,
    );
    input.key(KeyCode::Space, false, false);
    input.take_tick();

    for key in [KeyCode::Enter, KeyCode::Escape] {
        assert_eq!(menu_navigation_key(Screen::Title, &input, key), key);
    }
    let mut app = App::new_for_test(Store::fresh_for_test());
    app.screen = Screen::Title;
    app.input
        .set_bindings(&BTreeMap::from([("attack".into(), "Escape,KeyX".into())]));
    assert!(app.input.action_key("attack", KeyCode::Escape));
    for selection in 0..TITLE_MENU.len() {
        app.selection = selection;
        assert_eq!(
            app.menu_action(KeyCode::Escape),
            Some(MenuAction::OpenHub(HubKind::Title)),
            "physical Escape must open the Classic title hub regardless of row {selection} or Attack binding"
        );
    }
    app.selection = 6;
    for key in [KeyCode::Enter, KeyCode::KeyX] {
        assert_eq!(
            app.menu_action(key),
            Some(MenuAction::Open(Screen::Settings(SettingsOrigin::Title)))
        );
    }
    app.screen = Screen::Pause;
    assert_eq!(
        app.menu_action(KeyCode::Escape),
        Some(MenuAction::Open(Screen::Playing))
    );
    input.key(KeyCode::KeyX, true, false);
    let mapped_attack = menu_navigation_key(Screen::Title, &input, KeyCode::KeyX);
    assert_eq!(mapped_attack, KeyCode::Enter);
    app.screen = Screen::Title;
    app.selection = 8;
    assert_eq!(
        app.menu_action(mapped_attack),
        Some(MenuAction::Open(Screen::Stats))
    );
    for button in [UiButton::Confirm, UiButton::Pause] {
        let mapped = controller_menu_key(Screen::Title, button, false).unwrap();
        assert_eq!(mapped, KeyCode::Enter);
        assert_eq!(
            app.menu_action(mapped),
            Some(MenuAction::Open(Screen::Stats))
        );
    }
    assert_eq!(
        controller_menu_key(Screen::Title, UiButton::Cancel, false),
        None,
        "Classic has no controller Cancel/East title activation"
    );
}

#[test]
fn title_attack_precedes_arrows_and_only_auxiliary_menus_accept_space_or_z() {
    let mut app = App::new_for_test(Store::fresh_for_test());
    app.input.set_bindings(&BTreeMap::from([(
        "attack".into(),
        "ArrowDown,ArrowUp".into(),
    )]));
    app.screen = Screen::Title;
    app.selection = 8;
    for key in [KeyCode::ArrowUp, KeyCode::ArrowDown] {
        assert_eq!(app.menu_action(key), Some(MenuAction::Open(Screen::Stats)));
    }
    for key in [KeyCode::Space, KeyCode::KeyZ] {
        for screen in [Screen::Title, Screen::Pause] {
            app.screen = screen;
            app.selection = 0;
            assert_eq!(app.menu_action(key), None);
        }
        app.screen = Screen::Stats;
        app.selection = 2;
        assert_eq!(
            app.menu_action(key),
            Some(MenuAction::Open(Screen::Records))
        );
    }
}

#[test]
fn settings_back_returns_to_the_opening_screen() {
    let mut app = App::new_for_test(Store::fresh_for_test());
    for (origin, parent) in [
        (SettingsOrigin::Title, Screen::Title),
        (SettingsOrigin::Pause, Screen::Pause),
    ] {
        app.screen(Screen::Settings(origin));
        app.key(KeyCode::Escape, None, None);
        assert_eq!(app.screen, parent);
    }
}

#[test]
fn title_high_scores_and_run_history_keep_their_distinct_destinations() {
    let mut app = App::new_for_test(Store::fresh_for_test());
    app.screen = Screen::Title;
    app.selection = 7;
    assert_eq!(TITLE_MENU[7].0, "HIGH SCORES");
    assert_eq!(
        app.menu_action(KeyCode::Enter),
        Some(MenuAction::OpenHub(HubKind::Scores))
    );
    app.selection = 11;
    assert_eq!(app.menu_action(KeyCode::Enter), None);
    app.selection = 8;
    app.menu_key(KeyCode::Enter);
    assert_eq!(app.screen, Screen::Stats);
    assert_eq!(STATS_MENU[2].0, "RUN HISTORY");
    app.selection = 2;
    app.menu_key(KeyCode::Enter);
    assert_eq!(app.screen, Screen::Records);
    app.menu_key(KeyCode::Escape);
    assert_eq!(app.screen, Screen::Stats);
    app.selection = 3;
    app.menu_key(KeyCode::Enter);
    assert_eq!(app.screen, Screen::Title);
}

#[test]
fn game_over_hints_use_classic_numbered_controller_buttons() {
    use super::{InputState, source_game_over_hint_for_input};
    use spelunky_core::{Game, RulesPreset};
    use std::collections::BTreeMap;

    let game = Game::shell(1, RulesPreset::Classic);
    let mut input = InputState::default();
    input.set_controller_enabled(true);
    input.set_controller_bindings(&BTreeMap::from([("attack".into(), "South".into())]));
    assert_eq!(
        source_game_over_hint_for_input(&game, false, &input),
        "PRESS B1 FOR HIGH SCORES."
    );

    input.set_controller_bindings(&BTreeMap::from([("attack".into(), "Extra3".into())]));
    assert_eq!(
        source_game_over_hint_for_input(&game, false, &input),
        "PRESS B20 FOR HIGH SCORES."
    );

    input.set_controller_enabled(false);
    input.set_bindings(&BTreeMap::from([("attack".into(), "KeyJ".into())]));
    assert_eq!(
        source_game_over_hint_for_input(&game, false, &input),
        "PRESS J FOR HIGH SCORES."
    );
}

#[test]
fn title_menu_dispatches_tutorial_adventure_and_shortcut_with_distinct_start_rules() {
    let mut app = App::new_for_test(Store::fresh_for_test());
    for (selection, level, first_time) in [(1, 0, true), (0, 0, false), (0, 1, false)] {
        app.screen(Screen::Title);
        app.selection = selection;
        app.key(KeyCode::Enter, None, None);
        assert_eq!(app.screen, Screen::Playing);
        assert_eq!(app.game.world.level, level);
        assert_eq!(app.game.flags.contains("tutorial"), level == 0);
        assert_eq!(app.game.flags.contains("first_time"), first_time);
        assert_eq!(app.store.data.first_time, first_time);
    }
    app.screen(Screen::Shortcuts);
    let before = app.timing.generation_for_test();
    app.key(KeyCode::Enter, None, None);
    assert_eq!(app.game.world.level, 5);
    assert_eq!(app.timing.generation_for_test(), before + 2);
}

#[test]
fn title_start_consumes_onboarding_but_explicit_tutorial_preserves_it() {
    let mut fresh = crate::storage::SaveData::default();
    let mut first_run = if CampaignEntry::Adventure.for_profile(&fresh) == CampaignEntry::Tutorial {
        Game::tutorial(42, fresh.settings.rules)
    } else {
        Game::new(42, fresh.settings.rules)
    };
    hydrate_run(&mut first_run, &fresh);
    assert!(first_run.flags.contains("tutorial"));
    assert!(first_run.flags.contains("first_time"));
    assert_eq!(first_run.world.level, 0);
    consume_title_start_onboarding(&mut first_run, &mut fresh);
    assert!(!first_run.flags.contains("first_time"));
    assert!(!fresh.first_time);

    // Leave the tutorial through its authored title door, then start a
    // second adventure as the same profile would from the title menu.
    for _ in 0..5 {
        first_run.step(&spelunky_core::InputFrame::default());
    }
    first_run.step(&spelunky_core::InputFrame {
        up: true,
        ..Default::default()
    });
    for _ in 0..100 {
        first_run.step(&spelunky_core::InputFrame::default());
        if first_run.state == RunState::Transition {
            break;
        }
    }
    assert!(first_run.flags.contains("hub_destination:title"));
    first_run.load_hub(spelunky_core::hub::HubKind::Title);
    assert_eq!(
        CampaignEntry::Adventure.for_profile(&fresh),
        CampaignEntry::Adventure
    );
    let mut next_adventure = Game::new(43, fresh.settings.rules);
    hydrate_run(&mut next_adventure, &fresh);
    assert!(!next_adventure.flags.contains("tutorial"));
    assert!(!next_adventure.flags.contains("first_time"));
    assert_eq!(next_adventure.world.level, 1);

    // The distinct Tutorial menu action maps to Classic's xTUTORIAL door,
    // which does not consume the first-use start-door sentinel.
    let explicit_tutorial_save = crate::storage::SaveData::default();
    let mut explicit_tutorial = Game::tutorial(44, explicit_tutorial_save.settings.rules);
    hydrate_run(&mut explicit_tutorial, &explicit_tutorial_save);
    assert!(explicit_tutorial.flags.contains("tutorial"));
    assert!(explicit_tutorial.flags.contains("first_time"));
    assert!(explicit_tutorial_save.first_time);

    let mut established = crate::storage::SaveData::default();
    established.first_time = false;
    let mut campaign =
        if CampaignEntry::Adventure.for_profile(&established) == CampaignEntry::Tutorial {
            Game::tutorial(43, established.settings.rules)
        } else {
            Game::new(43, established.settings.rules)
        };
    hydrate_run(&mut campaign, &established);
    assert!(!campaign.flags.contains("tutorial"));
    assert!(!campaign.flags.contains("first_time"));
    assert_eq!(campaign.world.level, 1);
}

#[test]
fn host_input_audit_saved_pause_binding_resumes_and_preserves_source_priority() {
    let mut saved = crate::storage::SaveData::default();
    let mut ui = SettingsUi::new();
    for _ in 0..CONFIGURE_CONTROLLER - 1 {
        assert_eq!(
            ui.key(KeyCode::ArrowDown, &mut saved.settings),
            SettingsCommand::None
        );
    }
    assert_eq!(
        ui.key(KeyCode::Enter, &mut saved.settings),
        SettingsCommand::None
    );
    assert_eq!(
        ui.key(KeyCode::KeyQ, &mut saved.settings),
        SettingsCommand::Changed
    );
    let loaded = crate::storage::SaveData::from_json(&saved.to_json().unwrap()).unwrap();
    assert_eq!(loaded.settings.bindings["pause"], "KeyQ");
    let game = Game::legacy_shell(7, spelunky_core::RulesPreset::Classic);
    for key in [KeyCode::KeyQ, KeyCode::Escape] {
        let start = configured_pause_key(&loaded.settings.bindings, key);
        assert!(start, "the key that pauses must remain a resume key");
        assert_eq!(
            source_paused_control(
                &game,
                SourceScreenActionEdges {
                    start_pressed: start,
                    ..Default::default()
                }
            ),
            Some(SourcePausedControl::Resume)
        );
    }
    assert!(!configured_pause_key(
        &loaded.settings.bindings,
        KeyCode::KeyW
    ));
    for (action, expected) in [
        ("bomb", SourcePausedControl::Suicide),
        ("rope", SourcePausedControl::Quit),
    ] {
        let mut bindings = loaded.settings.bindings.clone();
        bindings.insert(action.into(), "KeyQ".into());
        let mut input = InputState::default();
        input.set_bindings(&bindings);
        input.key(KeyCode::KeyQ, true, false);
        assert_eq!(
            source_paused_control(
                &game,
                screen_controls(
                    input.take_tick().into(),
                    Default::default(),
                    configured_pause_key(&bindings, KeyCode::KeyQ),
                )
            ),
            Some(expected)
        );
    }
    let mut unbound = loaded.settings.bindings.clone();
    unbound.insert("pause".into(), String::new());
    assert!(configured_pause_key(&unbound, KeyCode::Escape));
    assert!(!configured_pause_key(&unbound, KeyCode::KeyQ));
}

#[test]
fn paused_host_shortcuts_wait_for_source_control_and_keep_keydown_order() {
    let mut pause = PauseInput::default();
    assert!(!pause.queue_host_key(Screen::Playing, KeyCode::F10));
    assert!(pause.queue_host_key(Screen::Pause, KeyCode::F10));
    assert!(pause.queue_host_key(Screen::Pause, KeyCode::F1));
    let ready = pause.take_ready_host_keys(&InputState::default());
    assert_eq!(ready, [KeyCode::F10, KeyCode::F1]);
    for key in ready {
        assert!(pause.queue_host_key(Screen::Pause, key));
    }

    let mut bindings = crate::storage::Settings::default().bindings;
    bindings.insert("bomb".into(), "KeyB".into());
    let mut input = InputState::default();
    input.set_bindings(&bindings);
    input.key(KeyCode::KeyB, true, false);
    let (_, keyboard, controller_edges) = input.take_source_tick_phased();

    let source_input = screen_controls(keyboard, pause.controller.advance(controller_edges), false);

    // Classic handles Bomb in Begin Step before its queued F10 key event.
    let game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    assert_eq!(
        source_paused_control(&game, source_input),
        Some(SourcePausedControl::Suicide)
    );
    pause.screen_changing(Screen::Pause, Screen::Playing);
    assert!(
        pause.take_ready_host_keys(&input).is_empty(),
        "leaving Pause drops later host shortcuts"
    );
}

#[test]
fn paused_host_shortcut_runs_after_a_blocked_source_action() {
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    game.player.health = 0.0;
    let mut pause = PauseInput::default();
    assert!(pause.queue_host_key(Screen::Pause, KeyCode::F10));

    let mut bindings = crate::storage::Settings::default().bindings;
    bindings.insert("bomb".into(), "KeyB".into());
    let mut input = InputState::default();
    input.set_bindings(&bindings);
    input.key(KeyCode::KeyB, true, false);
    let (_, keyboard, controller_edges) = input.take_source_tick_phased();

    let source_input = screen_controls(keyboard, pause.controller.advance(controller_edges), false);
    assert_eq!(
        source_paused_control(&game, source_input),
        Some(SourcePausedControl::Blocked)
    );

    let ready = pause.take_ready_host_keys(&input);
    assert_eq!(ready, [KeyCode::F10]);
    assert_eq!(
        source_host_control(Screen::Pause, &game, ready[0]),
        Some(SourceHostControl::Quit)
    );
}

#[test]
fn paused_host_shortcut_waits_for_latched_controller_start() {
    let game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    let mut pause = PauseInput::default();
    pause.queue_host_key(Screen::Pause, KeyCode::F10);
    let mut input = InputState::default();
    input.sample_controller_buttons_for_test(0);
    input.take_source_tick_phased();

    input.sample_controller_buttons_for_test(crate::controller::Button::Start.mask());

    assert!(pause.take_ready_host_keys(&input).is_empty());

    let (_, _, sampled) = input.take_source_tick_phased();
    let first = pause.controller.advance(sampled);
    assert!(!first.start_pressed);
    assert!(pause.take_ready_host_keys(&input).is_empty());

    let (_, _, sampled) = input.take_source_tick_phased();
    let visible = pause.controller.advance(sampled);
    assert_eq!(
        source_paused_control(&game, visible),
        Some(SourcePausedControl::Resume)
    );
    pause.screen_changing(Screen::Pause, Screen::Playing);
    assert!(pause.take_ready_host_keys(&input).is_empty());
}

#[test]
fn paused_f1_f10_precede_deferred_port_transitions_in_either_key_order() {
    let game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    for order in [
        [KeyCode::F10, KeyCode::Enter],
        [KeyCode::Enter, KeyCode::F10],
    ] {
        let mut pause = PauseInput::default();
        for key in order {
            if !pause.queue_host_key(Screen::Pause, key) {
                pause.queue_menu_key(Screen::Pause, key);
            }
        }

        let input = InputState::default();

        let ready_host = pause.take_ready_host_keys(&input);
        assert_eq!(ready_host, [KeyCode::F10]);
        assert_eq!(
            source_host_control(Screen::Pause, &game, ready_host[0]),
            Some(SourceHostControl::Quit)
        );
        // Quit terminates the pause update before its host-only Resume
        // key is applied, independent of Winit keydown order.
        assert_eq!(
            pause.take_ready_port_actions(&input),
            [PausePortAction::MenuKey(KeyCode::Enter)]
        );
    }

    for order in [[KeyCode::F1, KeyCode::Space], [KeyCode::Space, KeyCode::F1]] {
        let mut pause = PauseInput::default();
        for key in order {
            if !pause.queue_host_key(Screen::Pause, key) {
                pause.queue_menu_key(Screen::Pause, key);
            }
        }

        let input = InputState::default();

        let game = Game::shell(7, spelunky_core::RulesPreset::Classic);
        let ready_host = pause.take_ready_host_keys(&input);
        assert_eq!(ready_host, [KeyCode::F1]);
        assert_eq!(
            source_host_control(Screen::Pause, &game, ready_host[0]),
            Some(SourceHostControl::Suicide)
        );
        pause.screen_changing(Screen::Pause, Screen::Playing);
        assert!(pause.take_ready_port_actions(&input).is_empty());
    }

    // F6 opens the host cheat panel, but Classic's F1/F10 key events run
    // after oScreen Begin Step. Preserve that order regardless of Winit's
    // keydown order, so F6 cannot consume a queued suicide or quit.
    for (shortcut, expected) in [
        (KeyCode::F1, SourceHostControl::Suicide),
        (KeyCode::F10, SourceHostControl::Quit),
    ] {
        for order in [[shortcut, KeyCode::F6], [KeyCode::F6, shortcut]] {
            let mut pause = PauseInput::default();
            for key in order {
                if !pause.queue_host_key(Screen::Pause, key)
                    && !(key == KeyCode::F6 && pause.queue_cheats(Screen::Pause))
                {
                    pause.queue_menu_key(Screen::Pause, key);
                }
            }

            let input = InputState::default();

            let game = Game::shell(7, spelunky_core::RulesPreset::Classic);
            let ready_host = pause.take_ready_host_keys(&input);
            assert_eq!(
                source_host_control(Screen::Pause, &game, ready_host[0]),
                Some(expected)
            );
            assert_eq!(
                pause.take_ready_port_actions(&input),
                [PausePortAction::Cheats]
            );
            assert!(pause.queue_cheats(Screen::Pause));
            pause.screen_changing(Screen::Pause, Screen::Playing);
            assert!(pause.take_ready_port_actions(&input).is_empty());
        }
    }

    for order in [[KeyCode::F6, KeyCode::Enter], [KeyCode::Enter, KeyCode::F6]] {
        let mut pause = PauseInput::default();
        for key in order {
            if key == KeyCode::F6 {
                assert!(pause.queue_cheats(Screen::Pause));
            } else {
                assert!(pause.queue_menu_key(Screen::Pause, key));
            }
        }
        assert_eq!(
            pause.take_ready_port_actions(&InputState::default()),
            order.map(|key| {
                if key == KeyCode::F6 {
                    PausePortAction::Cheats
                } else {
                    PausePortAction::MenuKey(key)
                }
            })
        );
    }

    let mut pause = PauseInput::default();
    let confirm = controller_menu_key(Screen::Pause, UiButton::Confirm, false).unwrap();
    assert_eq!(confirm, KeyCode::Enter);
    assert!(pause.queue_menu_key(Screen::Pause, confirm));
    assert_eq!(
        controller_menu_key(Screen::Pause, UiButton::Cancel, false),
        None,
        "gamepad East/Cancel must not resume the Classic pause screen"
    );
    assert_eq!(
        pause.take_ready_port_actions(&InputState::default()),
        vec![PausePortAction::MenuKey(KeyCode::Enter)]
    );
}

#[test]
fn pause_menu_transition_keys_wait_for_source_controls() {
    let mut pause = PauseInput::default();
    let input = InputState::default();
    for key in [KeyCode::Enter, KeyCode::Escape] {
        assert!(pause.queue_menu_key(Screen::Pause, key));
    }
    for key in [KeyCode::Space, KeyCode::KeyZ] {
        assert!(!pause.queue_menu_key(Screen::Pause, key));
        assert_eq!(
            menu_navigation_key(Screen::Pause, &input, key),
            key,
            "{key:?} is gameplay Jump and must not confirm the pause menu"
        );
    }
    assert_eq!(
        menu_navigation_key(Screen::Pause, &input, KeyCode::Enter),
        KeyCode::Enter
    );
    assert!(!pause.queue_menu_key(Screen::Pause, KeyCode::ArrowDown));

    pause.request_start(true);
    assert!(pause.take_ready_port_actions(&input).is_empty());
    pause.clear_start();
    assert_eq!(
        pause.take_ready_port_actions(&input),
        vec![
            PausePortAction::MenuKey(KeyCode::Enter),
            PausePortAction::MenuKey(KeyCode::Escape),
        ]
    );
}

#[test]
fn gameplay_bindings_block_host_shortcuts_only_on_play_and_pause() {
    let mut app = App::new_for_test(Store::fresh_for_test());
    app.game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    for action in crate::input::CLASSIC_KEY_ORDER {
        app.input
            .set_bindings(&BTreeMap::from([(action.into(), "F4,F6,F7".into())]));
        for screen in [Screen::Playing, Screen::Pause] {
            app.screen = screen;
            for key in [KeyCode::F4, KeyCode::F6, KeyCode::F7] {
                assert!(
                    !app.port_shortcut_available(key),
                    "{screen:?} {action} {key:?}"
                );
            }
        }
    }
    app.screen = Screen::Playing;
    app.key(KeyCode::F6, None, None);
    assert_eq!(app.screen, Screen::Playing);
    app.key(KeyCode::F7, None, None);
    assert!(!app.profiler.enabled);
    app.screen = Screen::Stats;
    app.key(KeyCode::F7, None, None);
    assert!(app.profiler.enabled);
}

#[test]
fn configured_gameplay_keys_take_priority_over_host_function_keys() {
    let mut bindings = crate::storage::Settings::default().bindings;
    bindings.insert("jump".into(), "F4".into());
    bindings.insert("attack".into(), "F6".into());
    bindings.insert("rope".into(), "F7".into());
    let mut input = InputState::default();
    input.set_bindings(&bindings);

    for key in [KeyCode::F4, KeyCode::F6, KeyCode::F7] {
        assert!(configured_gameplay_binding(&input, &bindings, key));
    }
    assert!(!configured_gameplay_binding(
        &input,
        &bindings,
        KeyCode::KeyQ
    ));

    bindings.insert("pause".into(), "F4".into());
    assert!(configured_gameplay_binding(&input, &bindings, KeyCode::F4));
}

#[test]
fn paused_source_actions_precede_hardcoded_f1_and_f10_routes() {
    let game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    for key in [KeyCode::F1, KeyCode::F10] {
        for (action, expected) in [
            ("bomb", SourcePausedControl::Suicide),
            ("rope", SourcePausedControl::Quit),
            ("pause", SourcePausedControl::Resume),
        ] {
            let mut bindings = crate::storage::Settings::default().bindings;
            bindings.insert(action.into(), format!("{key:?}"));
            let mut input = InputState::default();
            input.set_bindings(&bindings);

            assert!(source_pause_control_precedes_hardcoded_key(
                Screen::Pause,
                &input,
                &bindings,
                &SourceControllerStep::default(),
                false,
                key,
            ));
            assert!(!source_pause_control_precedes_hardcoded_key(
                Screen::Playing,
                &input,
                &bindings,
                &SourceControllerStep::default(),
                false,
                key,
            ));

            if action != "pause" {
                input.key(key, true, false);
            }
            let start = action == "pause";
            assert_eq!(
                source_paused_control(
                    &game,
                    screen_controls(input.take_tick().into(), Default::default(), start)
                ),
                Some(expected),
                "{action} mapped to {key:?}"
            );
        }
    }

    let mut bindings = crate::storage::Settings::default().bindings;
    bindings.insert("left".into(), "F1".into());
    let mut input = InputState::default();
    input.set_bindings(&bindings);
    assert!(!source_pause_control_precedes_hardcoded_key(
        Screen::Pause,
        &input,
        &bindings,
        &SourceControllerStep::default(),
        false,
        KeyCode::F1,
    ));
}

#[test]
fn pending_controller_pause_actions_precede_hardcoded_f1_and_f10_routes() {
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    game.player.health = 0.0;
    let bindings = crate::storage::Settings::default().bindings;
    let input = InputState::default();
    for key in [KeyCode::F1, KeyCode::F10] {
        for (edge, expected) in [
            (
                SourceScreenActionEdges {
                    bomb_pressed: true,
                    ..Default::default()
                },
                SourcePausedControl::Blocked,
            ),
            (
                SourceScreenActionEdges {
                    rope_pressed: true,
                    ..Default::default()
                },
                SourcePausedControl::Quit,
            ),
            (
                SourceScreenActionEdges {
                    start_pressed: true,
                    ..Default::default()
                },
                SourcePausedControl::Resume,
            ),
        ] {
            let mut controller_step = SourceControllerStep { previous: edge };
            assert!(source_pause_control_precedes_hardcoded_key(
                Screen::Pause,
                &input,
                &bindings,
                &controller_step,
                false,
                key,
            ));

            let visible = controller_step.advance(SourceScreenActionEdges::default());
            assert_eq!(
                source_paused_control(&game, visible),
                Some(expected),
                "pending controller edge {edge:?} must win over {key:?}"
            );
        }

        // A newly sampled Start edge waits through one fixed source tick,
        // then resolves before the host's function-key route.
        let mut start_input = InputState::default();
        start_input.sample_controller_buttons_for_test(0);
        start_input.take_source_tick_phased();
        start_input.sample_controller_buttons_for_test(crate::controller::Button::Start.mask());
        let mut controller_step = SourceControllerStep::default();
        let (_, _, sampled) = start_input.take_source_tick_phased();
        assert!(sampled.start_pressed);
        let first = controller_step.advance(sampled);
        assert_eq!(
            source_paused_control(&game, first),
            None,
            "Start remains queued until its source Begin Step"
        );
        assert!(source_pause_control_precedes_hardcoded_key(
            Screen::Pause,
            &start_input,
            &bindings,
            &controller_step,
            false,
            key,
        ));
        let (_, _, sampled) = start_input.take_source_tick_phased();
        let visible = controller_step.advance(sampled);
        assert_eq!(
            source_paused_control(&game, visible),
            Some(SourcePausedControl::Resume),
            "queued Start must resolve before {key:?}"
        );
    }
}

#[test]
fn polled_controller_pause_edges_precede_f1_and_f10_until_the_source_tick() {
    let bindings = crate::storage::Settings::default().bindings;
    let game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    for (button, expected) in [
        (
            crate::controller::Button::LeftTrigger,
            SourcePausedControl::Suicide,
        ),
        (
            crate::controller::Button::RightTrigger,
            SourcePausedControl::Quit,
        ),
    ] {
        let mut input = InputState::default();
        input.sample_controller_buttons_for_test(0);
        input.take_source_tick_phased();
        input.sample_controller_buttons_for_test(button.mask());

        let pending = input.pending_source_tick_controller_edges();
        assert_eq!(
            pending.bomb_pressed,
            button == crate::controller::Button::LeftTrigger
        );
        assert_eq!(
            pending.rope_pressed,
            button == crate::controller::Button::RightTrigger
        );

        let mut controller_step = SourceControllerStep::default();
        for key in [KeyCode::F1, KeyCode::F10] {
            assert!(source_pause_control_precedes_hardcoded_key(
                Screen::Pause,
                &input,
                &bindings,
                &controller_step,
                false,
                key,
            ));
        }

        let (_, _, sampled) = input.take_source_tick_phased();
        assert_eq!(sampled, pending);
        assert_eq!(
            input.pending_source_tick_controller_edges(),
            SourceScreenActionEdges::default()
        );

        // The current fixed tick sample is latched for the following
        // source Begin Step; the hardcoded route stays deferred.
        assert_eq!(
            controller_step.advance(sampled),
            SourceScreenActionEdges::default()
        );
        assert!(source_pause_control_precedes_hardcoded_key(
            Screen::Pause,
            &input,
            &bindings,
            &controller_step,
            false,
            KeyCode::F1,
        ));

        let (_, _, sampled) = input.take_source_tick_phased();
        let visible = controller_step.advance(sampled);
        assert_eq!(
            source_paused_control(&game, visible),
            Some(expected),
            "controller {:?} must resolve before F1/F10",
            button
        );
        assert!(!source_pause_control_precedes_hardcoded_key(
            Screen::Pause,
            &input,
            &bindings,
            &controller_step,
            false,
            KeyCode::F1,
        ));
    }
}

#[test]
fn pause_controller_bomb_or_rope_action_suppresses_its_cancel_menu_edge() {
    for action in ["bomb", "rope"] {
        let mut bindings = crate::storage::Settings::default().controller_bindings;
        bindings.insert(action.into(), "East".into());
        let mut input = InputState::default();
        input.set_controller_bindings(&bindings);
        input.sample_controller_buttons_for_test(0);
        input.take_source_tick_phased();
        input.sample_controller_buttons_for_test(crate::controller::Button::East.mask());

        let pending = input.pending_source_tick_controller_edges();
        assert_eq!(pending.bomb_pressed, action == "bomb");
        assert_eq!(pending.rope_pressed, action == "rope");
        let mut buttons = input.ui_pressed();
        assert_eq!(buttons, [UiButton::Cancel], "East must produce Cancel");

        PauseInput::default().suppress_menu_edges(&input, &mut buttons);
        assert!(buttons.is_empty(), "{action} must win over Cancel");

        let (_, _, sampled) = input.take_source_tick_phased();
        assert_eq!(sampled, pending);
    }
}

#[test]
fn pause_resume_reuses_the_exact_source_tick_input_snapshot() {
    let game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    let bindings = crate::storage::Settings::default().bindings;
    let mut input = InputState::default();
    input.set_bindings(&bindings);
    input.sample_controller_buttons_for_test(0);
    let mut pause = PauseInput::default();
    let (_, _, initial_edges) = input.take_source_tick_phased();
    assert_eq!(
        pause.controller.advance(initial_edges),
        SourceScreenActionEdges::default()
    );

    input.sample_controller_buttons_for_test(crate::controller::Button::East.mask());
    let before_publish = input.take_source_tick_phased().0;
    assert!(!before_publish.jump && !before_publish.jump_pressed);

    // While Pause remains active, this next source tick sees the Jump
    // edge published after the preceding Player Step. Escape resolves in
    // Begin Step, and Player receives this exact input snapshot on resume.
    input.key(KeyCode::Escape, true, false);
    input.sample_controller_buttons_for_test(
        crate::controller::Button::East.mask() | crate::controller::Button::Start.mask(),
    );
    let (paused_frame, keyboard_edges, controller_edges) = input.take_source_tick_phased();
    assert!(paused_frame.jump && paused_frame.jump_pressed);
    let visible_controller = pause.controller.advance(controller_edges);
    assert_eq!(visible_controller, SourceScreenActionEdges::default());
    let start = source_keyboard_pause_requested(&game, KeyCode::Escape, &bindings);
    assert_eq!(
        source_paused_control(
            &game,
            screen_controls(keyboard_edges, visible_controller, start)
        ),
        Some(SourcePausedControl::Resume)
    );

    pause.resume_with(paused_frame);
    input.clear_gameplay_preserving_levels();
    let (resumed_frame, pause_requested) = pause.playing_tick(&mut input);
    assert!(!pause_requested);
    assert_eq!(resumed_frame, paused_frame);
    assert_eq!(
        input.pending_keyboard_source_edges(),
        SourceScreenActionEdges::default()
    );
    assert!(pause.controller.previous.start_pressed);
    assert!(resumed_frame.jump && resumed_frame.jump_pressed);

    let (following_frame, pause_requested) = pause.playing_tick(&mut input);
    assert!(
        pause_requested,
        "a fresh Start edge waits until the next source tick"
    );
    assert!(following_frame.jump && !following_frame.jump_pressed);
}

#[test]
fn custom_constructor_starts_from_shell_and_loads_only_selected_lush() {
    let rules = spelunky_core::RulesPreset::Classic;
    let mut session = SourceMusicState::default();
    session.frequencies.insert("musCave".into(), 34_100);
    let mut level = spelunky_core::level::Level::default();
    level.music = "LUSH".into();
    level.set_tile(1, 1, '@').unwrap();
    let previous = Game::shell_with_music(41, rules, session.session_state());
    let mut custom = direct_level_shell(42, &SaveData::default(), &previous);
    let shell = Game::shell_with_music(42, rules, session.session_state());
    assert!(custom.source_music.pending.is_empty());
    assert_eq!(custom.source_music.frequency("musCave"), 34_100);
    assert_eq!(custom.rng.algorithm(), shell.rng.algorithm());
    assert_eq!(custom.rng.state_bits(), shell.rng.state_bits());
    assert!(custom.world.tiles.iter().all(|tile| tile.object.is_empty()));
    assert!(custom.world.entities.is_empty());

    load_custom(&mut custom, &level, "lush-fixture", "");
    assert!(custom.world.source_room_path.is_some());
    assert_eq!(
        custom
            .world
            .entities
            .iter()
            .filter(|entity| {
                entity.alive
                    && entity.object == "oGenerationDecoration"
                    && entity.value("depth") == 10002.0
            })
            .count(),
        20,
        "custom scrInitLevel emits its high-graphics background details"
    );
    assert_eq!(custom.source_music.frequency("musCave"), 34_100);
    assert_eq!(custom.source_music.frequency("musLush"), 44_100);
    let commands = custom.source_music.take_commands();
    assert_eq!(commands.len(), 2);
    assert!(
        matches!(&commands[0], SourceMusicCommand::Play { name, looping: true, if_idle: true } if name == "musLush")
    );
    assert!(
        matches!(&commands[1], SourceMusicCommand::Frequency { name, hz: 44_100 } if name == "musLush")
    );
    assert!(custom.source_music.enabled);
}

#[test]
fn source_music_session_drains_before_replacement_without_replaying_commands() {
    let mut game = Game::legacy(42, spelunky_core::RulesPreset::Classic);
    game.source_music.take_commands();
    game.source_music.enabled = false;
    game.source_music
        .frequencies
        .insert("musTitle".into(), 34_100);
    game.source_music.pending.push(SourceMusicCommand::StopAll);
    game.source_music
        .pending
        .push(SourceMusicCommand::Frequency {
            name: "musTitle".into(),
            hz: 34_100,
        });
    let commands = game.source_music.take_commands();
    assert!(matches!(
        &commands[..],
        [
            SourceMusicCommand::StopAll,
            SourceMusicCommand::Frequency { hz: 34_100, .. }
        ]
    ));
    assert!(game.source_music.pending.is_empty());
    let session = game.source_music.session_state();
    assert!(!session.enabled && session.pending.is_empty());
    assert_eq!(session.frequencies["musTitle"], 34_100);
    for tutorial in [false, true] {
        let mut replacement = if tutorial {
            Game::tutorial_with_music(
                42,
                spelunky_core::RulesPreset::Classic,
                session.session_state(),
            )
        } else {
            Game::new_with_music(
                42,
                spelunky_core::RulesPreset::Classic,
                session.session_state(),
            )
        };
        assert!(!replacement.source_music.enabled);
        assert_eq!(replacement.source_music.frequencies["musTitle"], 34_100);
        assert!(
            replacement.source_music.take_commands().is_empty(),
            "disabled room Create must not start/reset music"
        );
    }
    assert!(SourceMusicState::default().enabled);
}
#[test]
fn music_input_activation_and_f1_stop_reason_are_independent() {
    let mut game = Game::legacy(42, spelunky_core::RulesPreset::Classic);
    assert!(source_music_input_active(Screen::Playing, &game));
    assert!(!source_music_input_active(Screen::Pause, &game));
    assert!(!source_music_input_active(Screen::Editor, &game));
    game.flags.insert("source_game_inactive".into());
    assert!(!source_music_input_active(Screen::Playing, &game));
    game.flags.remove("source_game_inactive");
    game.source_music.enabled = false;
    apply_source_suicide(&mut game);
    assert!(!game.source_music.enabled);
    spelunky_core::music::key_pressed(&mut game);
    assert!(game.source_music.enabled);
    assert!(game.flags.contains("source_music_stopped"));
    resume_room_music(&mut game);
    assert!(game.source_music.enabled);
    game.source_music.enabled = false;
    resume_room_music(&mut game);
    assert!(!game.source_music.enabled);
}
#[test]
fn signed_source_frequency_adapter_retains_unsupported_raw_requests() {
    for hz in [0, -100, i64::from(u32::MAX) + 1, i64::MIN] {
        assert_eq!(spelunky_core::music::supported_frequency(hz), None);
    }
    assert_eq!(
        spelunky_core::music::supported_frequency(34_100),
        Some(34_100)
    );
    assert_eq!(
        spelunky_core::music::supported_frequency(44_100),
        Some(44_100)
    );
    let mut game = Game::legacy_shell(42, spelunky_core::RulesPreset::Classic);
    game.set_source_music_frequency("musCave", -100);
    let commands = game.source_music.take_commands();
    assert!(matches!(
        commands.last(),
        Some(SourceMusicCommand::Frequency { hz: -100, .. })
    ));
    assert_eq!(game.source_music.frequency("musCave"), -100);
}
use crate::settings_ui::test_rows::{CONFIGURE_CONTROLLER, FIRST_BINDING};

fn controller_remap_enter_wizard(ui: &mut SettingsUi, settings: &mut crate::storage::Settings) {
    for _ in 0..CONFIGURE_CONTROLLER {
        ui.key(KeyCode::ArrowDown, settings);
    }
    ui.key(KeyCode::Enter, settings);
    assert!(ui.awaiting_controller_binding());
}

#[test]
fn controller_remap_host_suppresses_later_menu_edges_in_the_capture_entry_frame() {
    for row in [FIRST_BINDING, CONFIGURE_CONTROLLER] {
        let mut ui = SettingsUi::new();
        let mut settings = crate::storage::Settings::default();
        for _ in 0..row {
            ui.key(KeyCode::ArrowDown, &mut settings);
        }
        let keyboard = settings.bindings.clone();
        let controller = settings.controller_bindings.clone();
        for button in [
            UiButton::Confirm,
            UiButton::Cancel,
            UiButton::Up,
            UiButton::Confirm,
        ] {
            if let Some(key) = controller_menu_key(
                Screen::Settings(SettingsOrigin::Title),
                button,
                ui.awaiting_binding(),
            ) {
                ui.key(key, &mut settings);
            }
        }
        assert!(ui.awaiting_binding());
        assert_eq!(settings.bindings, keyboard);
        assert_eq!(settings.controller_bindings, controller);
        if row == CONFIGURE_CONTROLLER {
            ui.controller(crate::controller::Button::East, &mut settings);
            assert_eq!(
                settings.controller_bindings["jump"], "East",
                "Cancel skipped Jump"
            );
        } else {
            ui.key(KeyCode::KeyJ, &mut settings);
            assert_eq!(settings.bindings["left"], "KeyJ");
        }
    }
}

#[test]
fn controller_remap_host_keeps_ordinary_menu_navigation_unchanged() {
    let mut ui = SettingsUi::new();
    let mut settings = crate::storage::Settings::default();
    let before = serde_json::to_value(&settings).unwrap();
    let original = vec![
        UiButton::Up,
        UiButton::Down,
        UiButton::Left,
        UiButton::Right,
        UiButton::Confirm,
        UiButton::Cancel,
        UiButton::Pause,
    ];
    let mut menu = original.clone();
    assert!(!settings_controller_menu_frame(
        &mut ui,
        &mut settings,
        None,
        &mut menu
    ));
    assert_eq!(menu, original);
    assert_eq!(serde_json::to_value(&settings).unwrap(), before);
}

#[test]
fn controller_remap_uses_source_step_held_samples() {
    let mut ui = SettingsUi::new();
    let mut settings = crate::storage::Settings::default();
    controller_remap_enter_wizard(&mut ui, &mut settings);

    let mut input = crate::input::InputState::default();
    input.sample_controller_buttons_for_test(0);
    assert_eq!(
        capture_settings_controller(&mut input, &mut ui, &mut settings),
        SettingsCommand::None
    );

    // A full event-sampled stroke between source Steps leaves the current
    // controller neutral, so Classic's JoyConfig does not bind it.
    input.sample_controller_buttons_for_test(crate::controller::Button::South.mask());
    input.sample_controller_buttons_for_test(0);
    assert_eq!(
        capture_settings_controller(&mut input, &mut ui, &mut settings),
        SettingsCommand::None
    );
    assert_eq!(settings.controller_bindings["jump"], "East");

    input.sample_controller_buttons_for_test(crate::controller::Button::North.mask());
    assert_eq!(
        capture_settings_controller(&mut input, &mut ui, &mut settings),
        SettingsCommand::Changed
    );
    assert_eq!(settings.controller_bindings["jump"], "North");
    assert_eq!(
        capture_settings_controller(&mut input, &mut ui, &mut settings),
        SettingsCommand::None
    );
}

#[test]
fn donation_cancel_tap_between_source_steps_is_ignored_but_held_east_is_sampled() {
    let mut input = crate::input::InputState::default();
    let east = crate::controller::Button::East.mask();

    input.sample_controller_buttons_for_test(east);
    assert_eq!(input.ui_pressed(), [UiButton::Cancel]);
    input.sample_controller_buttons_for_test(0);
    assert!(!donation_controller_cancel_requested(true, &input));

    input.sample_controller_buttons_for_test(east);
    assert_eq!(input.ui_pressed(), [UiButton::Cancel]);
    assert!(donation_controller_cancel_requested(true, &input));
}

#[test]
fn controller_setup_and_browser_calibration_accept_one_control_per_sample() {
    let mut ui = SettingsUi::new();
    let mut settings = crate::storage::Settings::default();
    controller_remap_enter_wizard(&mut ui, &mut settings);
    let mut menu = vec![UiButton::Confirm, UiButton::Cancel];

    assert!(!settings_controller_menu_frame(
        &mut ui,
        &mut settings,
        None,
        &mut menu
    ));
    assert!(menu.is_empty());
    let mut input = InputState::default();
    input.sample_controller_buttons_for_test(
        crate::controller::Button::East.mask() | crate::controller::Button::North.mask(),
    );
    assert_eq!(
        capture_settings_controller(&mut input, &mut ui, &mut settings),
        SettingsCommand::Changed
    );
    assert!(ui.awaiting_controller_binding());
    assert_eq!(settings.controller_bindings["jump"], "East");
    assert_eq!(settings.controller_bindings["attack"], "South");

    let mut settings = crate::storage::Settings::default();
    let mut ui = SettingsUi::new();
    ui.begin_browser_direction_calibration();
    let mut menu = vec![UiButton::Confirm];
    let control = crate::controller::BrowserGamepadControl::Axis {
        index: 0,
        positive: true,
    };
    assert!(settings_controller_menu_frame(
        &mut ui,
        &mut settings,
        Some(control),
        &mut menu
    ));
    assert!(menu.is_empty());
    assert!(ui.awaiting_direction_binding());
    assert_eq!(settings.browser_direction_bindings.left, Some(control));
    assert_eq!(settings.browser_direction_bindings.right, None);
}

#[test]
fn controller_remap_host_does_not_convert_controller_menu_edges_to_keyboard_bindings() {
    let mut ui = SettingsUi::new();
    let mut settings = crate::storage::Settings::default();
    for _ in 0..FIRST_BINDING {
        ui.key(KeyCode::ArrowDown, &mut settings);
    }
    ui.key(KeyCode::Enter, &mut settings);
    assert!(ui.awaiting_binding() && !ui.awaiting_controller_binding());
    let before = settings.bindings.clone();
    let mut menu = vec![UiButton::Confirm, UiButton::Up, UiButton::Cancel];
    assert!(!settings_controller_menu_frame(
        &mut ui,
        &mut settings,
        None,
        &mut menu
    ));
    let mut input = InputState::default();
    input.sample_controller_buttons_for_test(crate::controller::Button::West.mask());
    assert_eq!(
        capture_settings_controller(&mut input, &mut ui, &mut settings),
        SettingsCommand::None
    );
    assert!(menu.is_empty());
    assert_eq!(settings.bindings, before);
    assert!(ui.awaiting_binding());
    assert_eq!(
        ui.key(KeyCode::KeyJ, &mut settings),
        SettingsCommand::Changed
    );
    assert_eq!(settings.bindings["left"], "KeyJ");
}

#[test]
fn controller_remap_host_consumes_capturing_and_completing_menu_edges_and_persists() {
    let mut ui = SettingsUi::new();
    let mut settings = crate::storage::Settings::default();
    let keyboard = settings.bindings.clone();
    controller_remap_enter_wizard(&mut ui, &mut settings);
    let mut menu = vec![UiButton::Cancel];
    let mut input = InputState::default();
    input.sample_controller_buttons_for_test(crate::controller::Button::East.mask());
    assert!(!settings_controller_menu_frame(
        &mut ui,
        &mut settings,
        None,
        &mut menu
    ));
    assert_eq!(
        capture_settings_controller(&mut input, &mut ui, &mut settings),
        SettingsCommand::Changed
    );
    assert!(menu.is_empty());
    assert_eq!(settings.controller_bindings["jump"], "East");
    for _ in 1..8 {
        ui.key(KeyCode::Escape, &mut settings);
    }
    let mut menu = vec![UiButton::Pause, UiButton::Confirm];
    input.sample_controller_buttons_for_test(0);
    capture_settings_controller(&mut input, &mut ui, &mut settings);
    input.sample_controller_buttons_for_test(crate::controller::Button::Mode.mask());
    assert!(!settings_controller_menu_frame(
        &mut ui,
        &mut settings,
        None,
        &mut menu
    ));
    assert_eq!(
        capture_settings_controller(&mut input, &mut ui, &mut settings),
        SettingsCommand::Changed
    );
    assert!(!ui.awaiting_binding());
    assert!(menu.is_empty(), "completion leaked a menu activation");
    assert_eq!(settings.controller_bindings["start"], "Mode");
    assert_eq!(settings.bindings, keyboard);
    let mut data = crate::storage::SaveData::default();
    data.settings = settings;
    let decoded = crate::storage::SaveData::from_json(&data.to_json().unwrap()).unwrap();
    assert_eq!(decoded.settings.controller_bindings["jump"], "East");
    assert_eq!(decoded.settings.controller_bindings["start"], "Mode");
    assert_eq!(decoded.settings.bindings, keyboard);

    let mut ui = SettingsUi::new();
    let mut settings = crate::storage::Settings::default();
    controller_remap_enter_wizard(&mut ui, &mut settings);
    for _ in 0..crate::controller::ACTIONS.len() {
        assert_eq!(
            ui.key(KeyCode::Escape, &mut settings),
            SettingsCommand::None
        );
    }
    let mappings = settings.controller_bindings.clone();
    let mut pending_menu = vec![UiButton::Pause, UiButton::Confirm];
    assert!(!settings_controller_menu_frame(
        &mut ui,
        &mut settings,
        None,
        &mut pending_menu
    ));
    assert!(pending_menu.is_empty(), "final Escape skip leaked Start");
    pending_menu.push(UiButton::Confirm);
    assert!(!settings_controller_menu_frame(
        &mut ui,
        &mut settings,
        None,
        &mut pending_menu
    ));
    assert_eq!(pending_menu, [UiButton::Confirm]);
    assert_eq!(settings.controller_bindings, mappings);
}

#[test]
fn controller_remap_host_does_not_capture_the_button_that_opened_the_wizard() {
    let mut ui = SettingsUi::new();
    let mut settings = crate::storage::Settings::default();
    for _ in 0..CONFIGURE_CONTROLLER {
        ui.key(KeyCode::ArrowDown, &mut settings);
    }
    let before = settings.controller_bindings.clone();
    let mut menu = vec![UiButton::Confirm];
    assert!(!settings_controller_menu_frame(
        &mut ui,
        &mut settings,
        None,
        &mut menu
    ));
    assert_eq!(menu, vec![UiButton::Confirm]);
    // This is the same ordinary Confirm-to-Enter path used by the host.
    ui.key(KeyCode::Enter, &mut settings);
    assert!(ui.awaiting_controller_binding());
    let mut input = InputState::default();
    input.sample_controller_buttons_for_test(crate::controller::Button::South.mask());
    input.arm_source_controller_capture();
    assert_eq!(
        capture_settings_controller(&mut input, &mut ui, &mut settings),
        SettingsCommand::None
    );
    assert_eq!(settings.controller_bindings, before);
    assert!(ui.awaiting_controller_binding());
}

#[test]
fn browser_direction_capture_flows_through_settings_host_and_round_trips() {
    let mut ui = SettingsUi::new();
    let mut settings = crate::storage::Settings::default();
    ui.begin_browser_direction_calibration();
    let controls = [
        crate::controller::BrowserGamepadControl::Axis {
            index: 3,
            positive: false,
        },
        crate::controller::BrowserGamepadControl::Axis {
            index: 3,
            positive: true,
        },
        crate::controller::BrowserGamepadControl::Button { index: 16 },
        crate::controller::BrowserGamepadControl::Button { index: 17 },
    ];
    for (index, control) in controls.into_iter().enumerate() {
        let mut menu = vec![UiButton::Up, UiButton::Confirm];
        // Keyboard navigation must not move the settings cursor while
        // the direction wizard is waiting for a raw gamepad control.
        assert!(!settings_controller_menu_frame(
            &mut ui,
            &mut settings,
            None,
            &mut menu
        ));
        assert!(menu.is_empty(), "calibration leaked menu navigation");

        let mut menu = vec![UiButton::Up, UiButton::Confirm];
        assert!(settings_controller_menu_frame(
            &mut ui,
            &mut settings,
            Some(control),
            &mut menu
        ));
        assert!(menu.is_empty(), "direction capture leaked menu input");
        assert_eq!(
            settings.browser_direction_bindings.get(index),
            Some(control)
        );
        assert_eq!(ui.awaiting_direction_binding(), index + 1 < controls.len());
    }
    let save = crate::storage::SaveData {
        settings,
        ..Default::default()
    };
    let reopened = crate::storage::SaveData::from_json(&save.to_json().unwrap()).unwrap();
    assert_eq!(
        reopened.settings.browser_direction_bindings.get(0),
        Some(controls[0])
    );
    assert_eq!(
        reopened.settings.browser_direction_bindings.get(1),
        Some(controls[1])
    );
    assert_eq!(
        reopened.settings.browser_direction_bindings.get(2),
        Some(controls[2])
    );
    assert_eq!(
        reopened.settings.browser_direction_bindings.get(3),
        Some(controls[3])
    );
}

fn source_play(name: &str, looping: bool, if_idle: bool) -> SourceMusicCommand {
    SourceMusicCommand::Play {
        name: name.into(),
        looping,
        if_idle,
    }
}

fn source_music_start_and_rate(name: &str) -> [SourceMusicCommand; 2] {
    [
        source_play(name, true, true),
        SourceMusicCommand::Frequency {
            name: name.into(),
            hz: 44_100,
        },
    ]
}

#[test]
fn ordinary_fatal_collision_stops_music_at_player_death_step_but_ankh_keeps_it_playing() {
    for has_ankh in [false, true] {
        let mut game = Game::shell(123, spelunky_core::RulesPreset::Classic);
        game.world = spelunky_core::World::new(40, 30, Area::Mines, 1);
        game.world.set_tile_row(0..40, 10, "oBlock");
        game.world.entrance = spelunky_core::Vec2::new(40., 152.);
        game.player.place_at(spelunky_core::Vec2::new(88., 152.));
        game.player.grounded = true;
        game.player.state = spelunky_core::PlayerState::Standing;
        if has_ankh {
            game.player.equipment.insert("Ankh".into());
        }
        game.world
            .spawn("oBullet", spelunky_core::Vec2::new(88., 149.));
        game.step(&spelunky_core::InputFrame::default());
        assert_eq!(game.player.health, 0.0);
        assert_eq!(game.state, RunState::Playing);
        assert_eq!(
            game.source_music.take_commands(),
            source_music_start_and_rate("musCave"),
            "The collision occurs after Player Step, so Room Create music still plays"
        );
        game.step(&spelunky_core::InputFrame::default());
        if has_ankh {
            assert_eq!(game.state, RunState::Playing);
            assert_eq!(game.player.health, 4.0);
            assert!(!game.player.has("Ankh"));
            assert!(game.source_music.take_commands().is_empty());
            assert!(
                !game
                    .events
                    .iter()
                    .any(|event| matches!(event, GameEvent::Died))
            );
        } else {
            assert_eq!(game.state, RunState::Dead);
            assert_eq!(
                game.source_music.take_commands(),
                [SourceMusicCommand::StopAll]
            );
            assert!(
                game.events
                    .iter()
                    .any(|event| matches!(event, GameEvent::Died))
            );
        }
    }
}
#[test]
fn pause_summary_shows_source_level_depth_counters_clocks_and_control_hints() {
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    game.world.name = "rLevel".into();
    game.world.level = 4;
    game.player.pos.y = 100.0;
    game.player.money = 4321;
    game.data.insert("kills".into(), 7.0);
    game.data.insert("xtime".into(), 3_900_000.0);
    game.data.insert("time".into(), 125_900.0);
    game.data.insert("damsels".into(), 2.0);

    let keyboard = source_pause_summary(&game, false, &BTreeMap::new());
    assert_eq!(
        keyboard,
        [
            "LEVEL 4",
            "DEPTH: 561.12 FEET",
            "MONEY: 4321",
            "KILLS: 7",
            "TIME:  65:00 / 2:05",
            "SAVES: 2",
            "ESC-RETURN  F1-DIE  F10-QUIT",
        ]
    );

    let controller = source_pause_summary(&game, true, &BTreeMap::new());
    assert_eq!(
        controller.last().unwrap(),
        "START-RETURN  BOMB-DIE  ROPE-QUIT"
    );

    game.world.name = "rTitle".into();
    game.flags.extend(["hub".into(), "hub_title".into()]);
    assert_eq!(
        source_pause_summary(&game, false, &BTreeMap::new()),
        ["ESC-RETURN  F10-QUIT"]
    );
}

#[test]
fn custom_pause_summary_includes_the_authored_level_author() {
    let mut level = spelunky_core::level::Level::default();
    level.author = "CAVE MAKER".into();
    let source = level.to_text();
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    game.load_custom(&level, "custom-cave", "");
    let levels = std::collections::BTreeMap::from([("custom-cave".into(), source)]);

    assert_eq!(
        source_pause_summary(&game, false, &levels)[..2],
        ["LEVEL: custom-cave", "BY CAVE MAKER"]
    );
}

#[test]
fn editor_playtest_pause_summary_uses_unsaved_author_metadata() {
    let mut saved_level = spelunky_core::level::Level::default();
    saved_level.author = "SAVED AUTHOR".into();
    let mut editor = EditorUi::new();
    editor
        .load("custom-cave.lvl", &saved_level.to_text())
        .unwrap();
    editor.key(KeyCode::KeyM, None, false);
    editor.key(KeyCode::KeyA, None, true);
    editor.key(KeyCode::KeyB, Some("UNSAVED AUTHOR"), false);
    editor.key(KeyCode::Enter, None, false);
    let EditorCommand::Play(test) = editor.key(KeyCode::F5, None, false) else {
        panic!("F5 must playtest the edited level");
    };

    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    game.load_custom_editor_test(&test.level, "custom-cave", "", test.starting_inventory);
    let catalog = std::collections::BTreeMap::from([("custom-cave".into(), saved_level.to_text())]);

    assert_eq!(
        source_pause_summary(&game, false, &catalog)[..2],
        ["LEVEL: custom-cave", "BY UNSAVED AUTHOR"]
    );
}

#[test]
fn source_custom_selector_return_clears_session_markers_and_loads_title_start_two() {
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    assert!(!prepare_source_selector_return(&mut game));
    game.flags.extend(
        [
            "source_load_level_menu",
            "source_music_stopped",
            "title_start:0",
        ]
        .map(str::to_owned),
    );
    assert!(prepare_source_selector_return(&mut game));
    assert!(!game.flags.contains("source_load_level_menu"));
    assert!(!game.flags.contains("source_music_stopped"));
    assert!(!game.flags.contains("title_start:0"));
    assert!(game.flags.contains("title_start:2"));
    game.load_hub(spelunky_core::hub::HubKind::Title);
    assert_eq!(game.world.name, "rTitle");
    assert!(game.opening.is_none());
    assert_eq!(
        game.source_music.take_commands(),
        [source_play("musTitle", true, true)]
    );
}
#[test]
fn source_paused_bomb_consumes_rope_and_start_even_when_life_or_room_blocks_suicide() {
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    let all = SourceScreenActionEdges {
        bomb_pressed: true,
        rope_pressed: true,
        start_pressed: true,
    };
    assert_eq!(
        source_paused_control(&game, all),
        Some(SourcePausedControl::Suicide)
    );
    game.player.health = 0.0;
    assert_eq!(
        source_paused_control(&game, all),
        Some(SourcePausedControl::Blocked)
    );
    game.player.health = 4.0;
    for room in [
        "rTitle",
        "rHighscores",
        "rSunRoom",
        "rMoonRoom",
        "rStarsRoom",
        "rIntro",
        "rTransition1",
        "rEnd",
    ] {
        game.world.name = room.into();
        assert_eq!(
            source_paused_control(&game, all),
            Some(SourcePausedControl::Blocked),
            "{room}"
        );
    }
    for room in [
        "rTutorial",
        "rLoadLevel",
        "rLevel",
        "rLevel2",
        "rLevel3",
        "rOlmec",
    ] {
        game.world.name = room.into();
        assert_eq!(
            source_paused_control(&game, all),
            Some(SourcePausedControl::Suicide),
            "{room}"
        );
    }
    let rope = SourceScreenActionEdges {
        bomb_pressed: false,
        ..all
    };
    assert_eq!(
        source_paused_control(&game, rope),
        Some(SourcePausedControl::Quit)
    );
    assert_eq!(
        source_paused_control(
            &game,
            SourceScreenActionEdges {
                start_pressed: true,
                ..Default::default()
            }
        ),
        Some(SourcePausedControl::Resume)
    );
    assert_eq!(source_paused_control(&game, Default::default()), None);
}
fn mines_with_room_music_started() -> Game {
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    game.step(&Default::default());
    assert_eq!(
        game.source_music.take_commands(),
        source_music_start_and_rate("musCave")
    );
    game.events.clear();
    game
}

#[test]
fn source_paused_bomb_ankh_revival_keeps_music_but_preserves_an_existing_stop() {
    for already_stopped in [false, true] {
        let mut game = mines_with_room_music_started();
        game.player.equipment.insert("Ankh".into());
        game.player.invincible = 77;
        if already_stopped {
            game.flags.insert("source_music_stopped".into());
        }
        assert!(!apply_source_pause_suicide(&mut game));
        assert_eq!(game.player.health, -99.0);
        assert_eq!(game.player.invincible, 77);
        assert!(game.player.has("Ankh"));
        assert!(game.events.is_empty());
        let bombs = game.player.bombs;
        game.step(&spelunky_core::InputFrame {
            bomb_pressed: true,
            ..Default::default()
        });
        assert_eq!(
            game.player.bombs, bombs,
            "nonpositive life blocks the player Bomb action before Ankh revival"
        );
        assert_eq!(game.state, RunState::Playing);
        assert_eq!(game.player.health, 4.0);
        assert!(!game.player.has("Ankh"));
        assert!(game.source_music.take_commands().is_empty());
        assert_eq!(game.flags.contains("source_music_stopped"), already_stopped);
        assert!(
            !game
                .events
                .iter()
                .any(|event| matches!(event, GameEvent::Damage { .. } | GameEvent::Died))
        );
    }
    let mut game = mines_with_room_music_started();
    assert!(apply_source_pause_suicide(&mut game));
    assert!(game.flags.contains("source_music_stopped"));
    game.step(&Default::default());
    assert_eq!(game.state, RunState::Dead);
    assert_eq!(
        game.source_music.take_commands(),
        [SourceMusicCommand::StopAll]
    );
    assert_eq!(game.lifetime_stats.level_deaths, [0; 16]);
}
#[test]
fn source_paused_bound_actions_keep_validated_aliases_and_require_a_fresh_edge() {
    let mut input = InputState::default();
    let mut bindings = std::collections::BTreeMap::new();
    bindings.insert("bomb".into(), "Enter,KeyQ".into());
    bindings.insert("rope".into(), "Enter".into());
    input.set_bindings(&bindings);
    assert!(input.action_key("bomb", KeyCode::Enter));
    input.key(KeyCode::Enter, true, false);
    let game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    assert_eq!(
        source_paused_control(
            &game,
            screen_controls(input.take_tick().into(), Default::default(), true)
        ),
        Some(SourcePausedControl::Suicide)
    );
    assert_eq!(source_paused_control(&game, input.take_tick().into()), None);
    input.key(KeyCode::Enter, true, true);
    assert_eq!(source_paused_control(&game, input.take_tick().into()), None);
    input.key(KeyCode::Enter, false, false);
    input.take_tick();
    input.key(KeyCode::Enter, true, false);
    assert_eq!(
        source_paused_control(&game, input.take_tick().into()),
        Some(SourcePausedControl::Suicide)
    );
    bindings.insert("bomb".into(), "invalid".into());
    bindings.insert("rope".into(), "".into());
    input.set_bindings(&bindings);
    assert!(input.action_key("bomb", KeyCode::KeyA));
    assert!(!input.action_key("bomb", KeyCode::Enter));
    assert!(!input.action_key("rope", KeyCode::KeyR));
}
#[test]
fn source_f1_requires_pause_life_and_an_active_level_while_f10_only_requires_pause() {
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    assert_eq!(
        source_host_control(Screen::Playing, &game, KeyCode::F1),
        None
    );
    assert_eq!(
        source_host_control(Screen::Pause, &game, KeyCode::F1),
        Some(SourceHostControl::Suicide)
    );
    game.player.health = 0.0;
    assert_eq!(source_host_control(Screen::Pause, &game, KeyCode::F1), None);
    assert_eq!(
        source_host_control(Screen::Pause, &game, KeyCode::F10),
        Some(SourceHostControl::Quit)
    );
    assert_eq!(
        source_host_control(Screen::Playing, &game, KeyCode::F10),
        None
    );
    game.load_hub(spelunky_core::hub::HubKind::Title);
    assert_eq!(source_host_control(Screen::Pause, &game, KeyCode::F1), None);
    assert_eq!(
        source_host_control(Screen::Pause, &game, KeyCode::F10),
        Some(SourceHostControl::Quit)
    );
}
#[test]
fn source_title_function_keys_exist_during_title_opening_but_not_intro_or_pause() {
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    assert_eq!(
        source_host_control(Screen::Title, &game, KeyCode::F2),
        Some(SourceHostControl::Editor)
    );
    assert!(SourceHostControl::Editor.stops_all_music());
    assert_eq!(
        source_host_control(Screen::Title, &game, KeyCode::F3),
        Some(SourceHostControl::CustomLevels)
    );
    assert!(SourceHostControl::CustomLevels.stops_all_music());
    assert!(!SourceHostControl::Suicide.stops_all_music());
    for (selection, key) in [(3, KeyCode::F3), (4, KeyCode::F2)] {
        let control = source_host_control(Screen::Title, &game, key).unwrap();
        assert_eq!(TITLE_MENU[selection].1, MenuAction::SourceControl(control));
        assert!(control.stops_all_music());
    }
    assert!(!matches!(TITLE_MENU[2].1, MenuAction::SourceControl(_)));
    for key in [KeyCode::F2, KeyCode::F3] {
        assert_eq!(
            source_host_control(Screen::Settings(SettingsOrigin::Title), &game, key),
            None
        );
        assert_eq!(source_host_control(Screen::Custom, &game, key), None);
    }
    spelunky_core::opening::begin_intro(&mut game);
    for key in [KeyCode::F2, KeyCode::F3] {
        assert_eq!(source_host_control(Screen::Playing, &game, key), None);
    }
    game.flags.insert("title_start:0".into());
    game.load_hub(spelunky_core::hub::HubKind::Title);
    assert!(game.opening.is_some());
    assert_eq!(
        source_host_control(Screen::Playing, &game, KeyCode::F2),
        Some(SourceHostControl::Editor)
    );
    assert_eq!(
        source_host_control(Screen::Playing, &game, KeyCode::F3),
        Some(SourceHostControl::CustomLevels)
    );
    for key in [KeyCode::F2, KeyCode::F3] {
        assert_eq!(source_host_control(Screen::Pause, &game, key), None);
    }
}

#[test]
fn shortcut_menu_includes_the_always_open_source_level_five_portal() {
    let mut app = App::new_for_test(Store::fresh_for_test());
    app.screen = Screen::Shortcuts;
    let choices = |app: &App| {
        app.menu_rows()
            .map(|(_, action)| action)
            .collect::<Vec<_>>()
    };
    let back = MenuAction::Open(Screen::Title);
    assert_eq!(
        choices(&app),
        [MenuAction::Start(CampaignEntry::Shortcut(5)), back]
    );
    app.menu_key(KeyCode::ArrowUp);
    assert_eq!(app.menu_action(KeyCode::Enter), Some(back));
    app.menu_key(KeyCode::ArrowDown);
    assert_eq!(app.selection, 0);

    app.store
        .data
        .unlocks
        .extend(["shortcut_9".into(), "shortcut_13".into()]);
    assert_eq!(
        choices(&app),
        [
            MenuAction::Start(CampaignEntry::Shortcut(5)),
            MenuAction::Start(CampaignEntry::Shortcut(9)),
            MenuAction::Start(CampaignEntry::Shortcut(13)),
            back
        ]
    );
    app.menu_key(KeyCode::ArrowUp);
    assert_eq!(app.selection, 3);
    app.menu_key(KeyCode::Enter);
    assert_eq!(app.screen, Screen::Title);
}

#[test]
fn custom_level_entry_marks_music_stopped_and_preserves_selector_return_flag() {
    let mut game = Game::shell(17, spelunky_core::RulesPreset::Classic);
    game.flags.insert("editor_test".into());
    game.data.insert("currLevel".into(), 13.0);

    mark_source_custom_level_entry(&mut game);

    assert!(!game.flags.contains("editor_test"));
    assert_eq!(game.data["currLevel"], 1.0);
    assert!(game.flags.contains("source_music_stopped"));
    assert!(game.flags.contains("source_load_level_menu"));
}
#[test]
fn fresh_title_editor_entry_discards_the_old_draft_and_preserves_game_rng() {
    let mut game = Game::shell(17, spelunky_core::RulesPreset::Classic);
    game.rng.next_u64();
    let expected_rng = game.rng.clone();

    let mut previous = EditorUi::new();
    let mut authored = spelunky_core::level::Level::default();
    authored.set_tile(0, 0, '1').unwrap();
    previous.load("previous.lvl", &authored.to_text()).unwrap();
    assert_eq!(previous.level_name(), "previous.lvl");

    let mut fresh = fresh_editor_for_game(&game);
    assert_eq!(fresh.level_name(), "custom.lvl");
    assert_eq!(fresh.source_rng().algorithm(), expected_rng.algorithm());
    assert_eq!(fresh.source_rng().state_bits(), expected_rng.state_bits());
    let EditorCommand::Save { text, .. } = fresh.key(winit::keyboard::KeyCode::KeyS, None, true)
    else {
        panic!("Ctrl+S should serialize the fresh editor document");
    };
    assert_eq!(text, spelunky_core::level::Level::default().to_text());
    assert_ne!(text, authored.to_text());
}

fn open_saved_editor_level(editor: &mut EditorUi, saved: &BTreeMap<String, String>, name: &str) {
    open_editor_level_name(
        editor,
        name,
        saved,
        #[cfg(not(target_arch = "wasm32"))]
        &mut BTreeMap::new(),
    )
    .unwrap();
}

#[test]
fn f2_filename_prompt_loads_existing_catalog_entries_or_starts_a_named_blank() {
    let mut known = spelunky_core::level::Level::default();
    known.set_tile(3, 4, '1').unwrap();
    let mut double_extension = spelunky_core::level::Level::default();
    double_extension.set_tile(5, 6, 'X').unwrap();
    let catalog = std::collections::BTreeMap::from([
        ("known".into(), known.to_text()),
        ("room.lvl".into(), double_extension.to_text()),
    ]);

    let mut existing = EditorUi::new();
    existing.begin_open_level_name(String::new());
    existing.key(KeyCode::KeyK, Some("KNOWN"), false);
    let EditorCommand::OpenLevel { name } = existing.key(KeyCode::Enter, None, false) else {
        panic!("Enter on a filename should ask the host to open it");
    };
    open_saved_editor_level(&mut existing, &catalog, &name);
    assert_eq!(existing.level_name(), "known.lvl");
    let EditorCommand::Play(playtest) = existing.key(KeyCode::F5, None, false) else {
        panic!("loaded editor document should remain playable");
    };
    assert_eq!(playtest.level.get_tile(3, 4), Some('1'));

    let mut suffixed = EditorUi::new();
    open_saved_editor_level(&mut suffixed, &catalog, "ROOM.LVL");
    assert_eq!(suffixed.level_name(), "room.lvl.lvl");
    let EditorCommand::Play(playtest) = suffixed.key(KeyCode::F5, None, false) else {
        panic!("double-extension catalog entry should load into the editor");
    };
    assert_eq!(playtest.level.get_tile(5, 6), Some('X'));

    let mut missing = EditorUi::new();
    open_saved_editor_level(&mut missing, &catalog, "Fresh");
    assert_eq!(missing.level_name(), "fresh.lvl");
    let EditorCommand::Play(playtest) = missing.key(KeyCode::F5, None, false) else {
        panic!("missing filename should create a blank editable document");
    };
    assert_eq!(playtest.level, spelunky_core::level::Level::default());

    let mut restarted = EditorUi::new();
    restarted
        .load(
            "previous.lvl",
            &spelunky_core::level::Level::default().to_text(),
        )
        .unwrap();
    restarted.key(KeyCode::KeyN, None, true);
    assert!(matches!(
        restarted.key(KeyCode::KeyN, None, false),
        EditorCommand::None
    ));
    restarted.key(KeyCode::KeyK, Some("KNOWN"), false);
    let EditorCommand::OpenLevel { name } = restarted.key(KeyCode::Enter, None, false) else {
        panic!("Classic New restart must use the open-or-create filename prompt");
    };
    open_saved_editor_level(&mut restarted, &catalog, &name);
    assert_eq!(restarted.level_name(), "known.lvl");
    let EditorCommand::Play(playtest) = restarted.key(KeyCode::F5, None, false) else {
        panic!("New restart should load the existing level, not retain a blank draft");
    };
    assert_eq!(playtest.level.get_tile(3, 4), Some('1'));
}

#[test]
fn source_f1_sets_raw_health_and_knockback_before_ordinary_ankh_processing() {
    for facing in [-1, 1] {
        let mut game = mines_with_room_music_started();
        game.player.facing = facing;
        game.player.invincible = 77;
        game.player.equipment.insert("Ankh".into());
        apply_source_suicide(&mut game);
        assert_eq!(game.player.health, -99.0);
        assert_eq!(
            game.player.vel,
            spelunky_core::Vec2::new(f64::from(facing) * 3., -6.)
        );
        assert_eq!(game.player.invincible, 77);
        assert!(game.player.has("Ankh"));
        assert_eq!(game.state, RunState::Playing);
        assert!(game.events.is_empty());
        assert!(game.flags.contains("source_music_stopped"));
        game.step(&spelunky_core::InputFrame::default());
        assert_eq!(game.player.health, 4.0);
        assert!(!game.player.has("Ankh"));
        assert_eq!(game.state, RunState::Playing);
        assert!(
            game.events
                .iter()
                .any(|event| matches!(event, GameEvent::Sound {name,..} if name == "sndTeleport"))
        );
        assert!(
            !game
                .events
                .iter()
                .any(|event| matches!(event, GameEvent::Damage { .. } | GameEvent::Died))
        );
        assert!(
            game.source_music.take_commands().is_empty(),
            "Ankh revival does not restart F1-stopped music"
        );
        assert!(game.flags.contains("source_music_stopped"));
        assert_eq!(game.lifetime_stats.level_deaths, [0; 16]);
    }
}
#[test]
fn source_f1_ordinary_death_keeps_level_death_for_later_acknowledgment() {
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    apply_source_suicide(&mut game);
    game.step(&spelunky_core::InputFrame::default());
    assert_eq!(game.state, RunState::Dead);
    assert_eq!(game.player.health, 0.0);
    assert!(
        game.events
            .iter()
            .any(|event| matches!(event, GameEvent::Died))
    );
    assert!(
        !game
            .events
            .iter()
            .any(|event| matches!(event, GameEvent::Damage { .. }))
    );
    assert_eq!(game.lifetime_stats.level_deaths, [0; 16]);
}
#[test]
fn source_f1_stopped_music_resumes_only_after_a_later_room_entry() {
    let mut game = mines_with_room_music_started();
    game.player.equipment.insert("Ankh".into());
    apply_source_suicide(&mut game);
    game.step(&spelunky_core::InputFrame::default());
    assert!(game.source_music.take_commands().is_empty());
    assert!(game.flags.contains("source_music_stopped"));
    game.next_level();
    assert_eq!(game.level_tick, 0);
    assert_eq!(
        game.source_music.take_commands(),
        source_music_start_and_rate("musCave")
    );
    resume_room_music(&mut game);
    assert!(!game.flags.contains("source_music_stopped"));
}
#[test]
fn browser_presentation_caps_preserve_actual_core_tick_and_rng_traces() {
    let fixture = camera_follow_fixture();
    let mut expected = fixture.clone();
    let trace = |game: &Game| {
        let mut rng = game.rng.clone();
        (
            game.state_hash(),
            game.presentation().state_hash(),
            [rng.next_u64(), rng.next_u64(), rng.next_u64()],
            game.events.clone(),
        )
    };
    let input_at = |tick| spelunky_core::InputFrame {
        right: tick < 30,
        left: tick >= 30,
        jump: (5..10).contains(&tick),
        jump_pressed: tick == 5,
        jump_released: tick == 10,
        ..Default::default()
    };
    let mut expected_traces = Vec::new();
    for tick in 0..60 {
        expected.step(&input_at(tick));
        expected_traces.push(trace(&expected));
    }
    for refresh in [30, 60, 120, 144, 240] {
        for cap in [None, Some(30), Some(60), Some(120), Some(144), Some(240)] {
            let mut cadence = crate::timing::PresentationCadence::default();
            let mut timing = HostTiming::default();
            timing.reset(0.);
            let mut game = fixture.clone();
            let mut tick = 0;
            for callback in 0..=refresh * 2 {
                let now = f64::from(callback) / f64::from(refresh);
                if !cadence.ready(now, cap) {
                    continue;
                }
                let frame = timing.begin_frame(now);
                for _ in 0..timing.advance(frame).ticks {
                    game.step(&input_at(tick));
                    assert_eq!(
                        trace(&game),
                        expected_traces[tick],
                        "{refresh}Hz RAF, cap {cap:?}, tick {tick}"
                    );
                    tick += 1;
                }
            }
            assert_eq!(tick, 60, "{refresh}Hz RAF, cap {cap:?}");
            assert_eq!(game.state_hash(), expected.state_hash());
            assert_eq!(game.rng.clone().next_u64(), expected.rng.clone().next_u64());
            assert_eq!(
                game.presentation().state_hash(),
                expected.presentation().state_hash()
            );
        }
    }
}

#[test]
fn presentation_rates_draw_fractional_motion_with_authoritative_sprite_phase() {
    use spelunky_core::{InputFrame, PlayerState, Vec2};

    let atlas = Atlas::load().unwrap();
    let mut fixture = camera_follow_fixture();
    // A normal walking interval below the horizontal camera-follow border.
    // Initial setup only: all later endpoints come from actual Game::step.
    fixture.player.place_at(Vec2::new(88., 472.));
    fixture.player.vel = Vec2::default();
    fixture.player.state = PlayerState::Standing;
    fixture.player.grounded = true;
    fixture.player.sprite = "sStandLeft".into();
    fixture.camera = Vec2::new(0., 328.);
    fixture.previous_camera = fixture.camera;
    let input = InputFrame {
        right: true,
        ..Default::default()
    };
    // Classic waits for more than two held-direction ticks to accelerate.
    // Reach ordinary walking through input, without forcing its counters.
    for _ in 0..2 {
        fixture.step(&input);
    }
    let trace = |game: &Game| {
        let mut rng = game.rng.clone();
        (
            game.state_hash(),
            game.presentation().state_hash(),
            [rng.next_u64(), rng.next_u64(), rng.next_u64()],
            game.events.clone(),
        )
    };
    let mut reference = fixture.clone();
    let expected: Vec<_> = (0..4)
        .map(|_| {
            reference.step(&input);
            trace(&reference)
        })
        .collect();

    for rate in [30, 60, 120, 144, 240] {
        let minimum_slots = rate / spelunky_core::TICK_RATE;
        let maximum_slots = (rate + spelunky_core::TICK_RATE - 1) / spelunky_core::TICK_RATE;
        let mut timing = HostTiming::default();
        timing.reset(0.);
        let mut game = fixture.clone();
        let mut tick = 0;
        let mut motion = vec![Vec::new(); 4];
        let mut distances = [0.; 4];
        let mut poses = vec![None; 4];
        // Include the startup interval and four complete interpolation
        // intervals. Timestamp phases also cover 144 Hz, whose source
        // intervals alternate between four and five display callbacks.
        for callback in 0..(5 * rate + spelunky_core::TICK_RATE - 1) / spelunky_core::TICK_RATE {
            let now = f64::from(callback) / f64::from(rate);
            let frame = timing.begin_frame(now);
            for _ in 0..timing.advance(frame).ticks {
                game.step(&input);
                assert_eq!(trace(&game), expected[tick], "{rate}Hz tick {tick}");
                tick += 1;
                timing.mark_history_ready();
            }
            assert_eq!(
                tick,
                (callback * spelunky_core::TICK_RATE / rate) as usize,
                "{rate}Hz callback"
            );
            if tick == 0 {
                assert_eq!(timing.alpha(), 1., "startup has no old room history");
                continue;
            }
            let alpha = timing.render_alpha(now, true);
            let phase = f64::from(callback) * f64::from(spelunky_core::TICK_RATE) / f64::from(rate)
                - tick as f64;
            assert!((alpha - phase).abs() < 1e-8, "{rate}Hz phase {phase}");
            let before_draw = trace(&game);
            let drawn = game.presentation();
            assert_eq!(drawn.previous_camera.x, 0.);
            assert_eq!(drawn.camera.x, 0.);
            let distance = drawn.player.pos.x - drawn.player.previous_pos.x;
            assert!(distance > 0., "ordinary walking must move at {rate}Hz");
            let anchor = drawn_player_anchor(&game, alpha, &atlas);
            let expected_x = drawn.player.previous_pos.x + distance * phase;
            assert!((anchor[0] - expected_x).abs() < 1e-4, "{rate}Hz {phase}");
            let pose = (drawn.player.sprite.clone(), drawn.player.animation);
            let slot = tick - 1;
            if let Some(first) = &poses[slot] {
                assert_eq!(&pose, first, "rendering must retain authored sprite phase");
            } else {
                poses[slot] = Some(pose);
            }
            motion[slot].push(anchor[0]);
            distances[slot] = distance;
            assert_eq!(trace(&game), before_draw, "actual scene is read-only");
        }
        assert_eq!(tick, 4);
        for (positions, distance) in motion.iter().zip(distances) {
            assert!(
                (minimum_slots as usize..=maximum_slots as usize).contains(&positions.len()),
                "{rate}Hz sample count {}",
                positions.len()
            );
            for pair in positions.windows(2) {
                assert!(
                    pair[1] > pair[0],
                    "{rate}Hz must draw distinct motion samples"
                );
                assert!(
                    (pair[1]
                        - pair[0]
                        - distance * f64::from(spelunky_core::TICK_RATE) / f64::from(rate))
                    .abs()
                        < 1e-4,
                    "{rate}Hz motion must use evenly spaced interpolation"
                );
            }
        }
        assert_eq!(trace(&game), expected[3]);
    }
}

#[test]
fn skipped_browser_raf_keeps_keyboard_tap_edges_until_the_next_tick() {
    let mut cadence = crate::timing::PresentationCadence::default();
    let mut timing = HostTiming::default();
    timing.reset(0.);
    let mut input = InputState::default();
    assert!(cadence.ready(0., Some(30)));
    let frame = timing.begin_frame(0.);
    assert_eq!(timing.advance(frame).ticks, 0);
    input.key(KeyCode::KeyZ, true, false);
    input.key(KeyCode::KeyZ, false, false);
    input.key(KeyCode::KeyA, true, false);
    input.key(KeyCode::KeyA, false, false);
    for callback in 1..8 {
        assert!(!cadence.ready(f64::from(callback) / 240., Some(30)));
    }
    assert!(cadence.ready(1. / 30., Some(30)));
    let frame = timing.begin_frame(1. / 30.);
    assert_eq!(timing.advance(frame).ticks, 1);
    let tick = input.take_tick();
    assert!(tick.jump_pressed && tick.jump_released && !tick.jump);
    assert!(tick.bomb_pressed);
    let next = input.take_tick();
    assert!(!next.jump_pressed && !next.jump_released && !next.bomb_pressed);
}

#[test]
fn automatic_seed_entropy_folds_all_words_without_float_saturation() {
    assert_eq!(fold_seed_entropy(0), 0);
    assert_eq!(fold_seed_entropy(u128::from(u32::MAX)), u32::MAX);
    for word in 0..4 {
        assert_eq!(
            fold_seed_entropy(0x1234_5678_u128 << (word * 32)),
            0x1234_5678
        );
    }
    assert_eq!(fold_seed_entropy(u128::MAX), 0);
    let early = fold_seed_entropy(u128::from(1.0_f64.to_bits()));
    let later = fold_seed_entropy(u128::from(2.0_f64.to_bits()));
    assert_ne!(early, later);
    let seed = u32::MAX ^ later;
    let game = Game::shell(seed, spelunky_core::RulesPreset::Classic);
    assert_eq!(game.seed, u64::from(seed));
    assert_eq!(
        game.rng.algorithm(),
        spelunky_core::RngAlgorithm::Gm8Lcg32V1
    );
}

#[test]
fn new_record_captures_actual_rng_identity_and_simulation_version() {
    use spelunky_core::{RngAlgorithm, RulesPreset};
    let mut canonical = Game::shell(u32::MAX, RulesPreset::Classic);
    canonical.state = RunState::Dead;
    canonical.player.money = 12345;
    canonical.data.insert("time".into(), 27000.);
    let record = campaign_record(&canonical).unwrap();
    assert_eq!(record.seed, u64::from(u32::MAX));
    assert_eq!(record.rng_algorithm, RngAlgorithm::Gm8Lcg32V1);
    assert_eq!(record.simulation_version, spelunky_core::SIMULATION_VERSION);
    assert_eq!(record.score, 12345);
    assert_eq!(record.elapsed_ms(), 27000);
    assert!(record.fastest_eligible);

    let mut legacy = Game::legacy(u64::MAX, RulesPreset::Classic);
    legacy.state = RunState::Dead;
    let record = campaign_record(&legacy).unwrap();
    assert_eq!(record.seed, u64::MAX);
    assert_eq!(record.rng_algorithm, RngAlgorithm::LegacySplitMix64V1);
    assert_eq!(
        record.simulation_version,
        spelunky_core::HISTORICAL_SIMULATION_VERSION
    );
    assert!(record.fastest_eligible);
}

#[test]
fn render_alpha_eight_ms_work_is_read_only_for_actual_core_traces() {
    for rate in [60, 120, 144, 240] {
        let mut immediate = HostTiming::default();
        let mut busy = HostTiming::default();
        immediate.reset(10.);
        busy.reset(10.);
        let mut first = camera_follow_fixture();
        let mut second = first.clone();
        let mut count = 0;
        for frame in 1..=rate {
            let now = 10. + f64::from(frame) / f64::from(rate);
            let first_frame = immediate.begin_frame(now);
            let second_frame = busy.begin_frame(now);
            let ticks = immediate.advance(first_frame).ticks;
            assert_eq!(busy.advance(second_frame).ticks, ticks);
            for _ in 0..ticks {
                let input = spelunky_core::InputFrame {
                    right: count < 15,
                    left: count >= 15,
                    jump: (5..10).contains(&count),
                    jump_pressed: count == 5,
                    jump_released: count == 10,
                    ..Default::default()
                };
                first.step(&input);
                second.step(&input);
                immediate.mark_history_ready();
                busy.mark_history_ready();
                count += 1;
                assert_eq!(first.state_hash(), second.state_hash());
                assert_eq!(first.rng.clone().next_u64(), second.rng.clone().next_u64());
                assert_eq!(
                    serde_json::to_value(&first.events).unwrap(),
                    serde_json::to_value(&second.events).unwrap()
                );
                assert_eq!(
                    first.presentation().state_hash(),
                    second.presentation().state_hash()
                );
            }
            let before = second.state_hash();
            let base = immediate.render_alpha(now, true);
            let corrected = busy.render_alpha(now + if ticks > 0 { 0.008 } else { 0. }, true);
            assert!(corrected >= base);
            assert!(corrected <= 1.);
            assert_eq!(second.state_hash(), before, "render sampling changed core");
            // Sampling twice must not consume time or create another core tick.
            assert_eq!(
                busy.render_alpha(now + if ticks > 0 { 0.008 } else { 0. }, true),
                corrected
            );
        }
        assert_eq!(count, 30, "rate {rate}");
    }
}

#[test]
fn render_alpha_work_and_next_frame_share_one_phase_without_double_counting() {
    let atlas = Atlas::load().unwrap();
    let mut game = camera_follow_fixture();
    let mut timing = HostTiming::default();
    timing.reset(10.);
    let boundary = 10. + 1. / 30.;
    let frame = timing.begin_frame(boundary);
    assert_eq!(timing.advance(frame).ticks, 1);
    game.step(&spelunky_core::InputFrame {
        right: true,
        ..Default::default()
    });
    timing.mark_history_ready();
    let alpha = timing.render_alpha(boundary + 0.008, true);
    assert!((alpha - 0.24).abs() < 1e-10);
    assert!(
        timing.alpha() < 1e-10,
        "read-only sample advanced accumulator"
    );
    let hash = game.state_hash();
    let snapshot = test_snapshot(Screen::Playing, &game, alpha, false);
    let drawn = game.presentation();
    let expected_x =
        scene::interpolated_move_to(drawn.player.previous_pos, drawn.player.pos, 0.24).x;
    assert!((snapshot["rendered"]["x"].as_f64().unwrap() - expected_x).abs() < 1e-9);
    let anchor = drawn_player_anchor(&game, alpha, &atlas);
    assert!((snapshot["rendered"]["screenX"].as_f64().unwrap() - anchor[0]).abs() < 1e-4);
    assert_eq!(game.state_hash(), hash);

    // First subsequent 240Hz opportunity after an 8ms blocking update.
    let next = boundary + 3. / 240.;
    let frame = timing.begin_frame(next);
    assert_eq!(timing.advance(frame).ticks, 0);
    assert!((timing.render_alpha(next, true) - 0.375).abs() < 1e-10);
    assert!((timing.render_alpha(next + 0.001, true) - 0.405).abs() < 1e-10);
    let end = timing.render_alpha(boundary + 1. / 30., true);
    assert!((end - 1.).abs() < 1e-10);
    let frame = timing.begin_frame(boundary + 1. / 30.);
    assert_eq!(timing.advance(frame).ticks, 1);
    assert!(timing.render_alpha(boundary + 1. / 30., true) < 1e-10);
    let previous_end = test_snapshot(Screen::Playing, &game, 1., false);
    game.step(&spelunky_core::InputFrame {
        right: true,
        ..Default::default()
    });
    let next_start = test_snapshot(
        Screen::Playing,
        &game,
        timing.render_alpha(boundary + 1. / 30., true),
        false,
    );
    assert!(
        (previous_end["rendered"]["x"].as_f64().unwrap()
            - next_start["rendered"]["x"].as_f64().unwrap())
        .abs()
            < 1e-9
    );
    assert!(
        (previous_end["camera"]["renderedX"].as_f64().unwrap()
            - next_start["camera"]["renderedX"].as_f64().unwrap())
        .abs()
            < 1e-9
    );
    // New endpoints meet the previous endpoint; no extrapolation when late.
    assert_eq!(timing.render_alpha(boundary + 1., true), 1.);
}

#[test]
fn render_alpha_preserves_reset_history_and_rejects_invalid_sample_times() {
    let mut timing = HostTiming::default();
    timing.reset(10.);
    let frame = timing.begin_frame(10. + 1. / 30.);
    assert_eq!(timing.advance(frame).ticks, 1);
    assert_eq!(timing.render_alpha(20., true), 1., "no room history yet");
    timing.mark_history_ready();
    let base = timing.alpha();
    for now in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 10.] {
        assert_eq!(timing.render_alpha(now, true), base);
    }
    assert_eq!(timing.render_alpha(20., false), base);
    let old_frame = timing.begin_frame(20.);
    timing.reset(20.);
    assert_eq!(timing.advance(old_frame).ticks, 0);
    assert_eq!(timing.render_alpha(20.008, true), 1.);
    assert!(
        timing.alpha_sample_for_test().is_none(),
        "old generation was retained"
    );
    // Even a later history mark cannot resurrect an earlier room's sample.
    timing.mark_history_ready();
    assert_eq!(timing.render_alpha(20.008, true), timing.alpha());
    timing.reset(20.);
    for frame in 1..8 {
        let now = 20. + f64::from(frame) / 240.;
        let sample = timing.begin_frame(now);
        assert_eq!(timing.advance(sample).ticks, 0);
        assert_eq!(timing.render_alpha(now + 0.008, true), 1.);
    }
    let now = 20. + 1. / 30.;
    let sample = timing.begin_frame(now);
    assert_eq!(timing.advance(sample).ticks, 1);
    timing.mark_history_ready();
    assert!((timing.render_alpha(now + 0.008, true) - 0.24).abs() < 1e-10);
    let invalid = timing.begin_frame(f64::NAN);
    timing.advance(invalid);
    assert!(timing.alpha_sample_for_test().is_none());
    assert_eq!(timing.render_alpha(100., true), timing.alpha());
}

#[test]
fn render_alpha_runs_only_during_visible_play() {
    let mut game = camera_follow_fixture();
    let mut timing = HostTiming::default();
    timing.reset(10.);
    let now = 10. + 1. / 30.;
    let frame = timing.begin_frame(now);
    timing.advance(frame);
    timing.mark_history_ready();
    for screen in [
        Screen::Title,
        Screen::Pause,
        Screen::Settings(SettingsOrigin::Title),
        Screen::Cheats(CheatsOrigin::Pause),
        Screen::Editor,
        Screen::Custom,
        Screen::Shortcuts,
        Screen::Records,
        Screen::Stats,
        Screen::About,
        Screen::Donation,
    ] {
        let running = render_clock_running(screen, true, false);
        assert!(!running, "{screen:?}");
        assert_eq!(timing.render_alpha(now + 0.008, running), timing.alpha());
    }
    assert!(render_clock_running(Screen::Playing, true, false));
    assert!(!render_clock_running(Screen::Playing, false, false));
    assert!(!render_clock_running(Screen::Playing, true, true));
    // A source teleport/discontinuity retains the existing scene snap.
    game.state = RunState::Dead;
    game.flags.insert("render_discontinuity".into());
    game.player.previous_pos.x = game.player.pos.x - 4.;
    let atlas = Atlas::load().unwrap();
    let alpha = timing.render_alpha(now + 0.008, true);
    let snapshot = test_snapshot(Screen::Playing, &game, alpha, false);
    assert_eq!(snapshot["alpha"], 1.);
    let actual: Vec<_> = scene::game_scene(&game, alpha, false, &atlas)
        .iter()
        .map(|quad| quad.rect)
        .collect();
    let snapped: Vec<_> = scene::game_scene(&game, 1., false, &atlas)
        .iter()
        .map(|quad| quad.rect)
        .collect();
    assert_eq!(actual, snapped);
}
use super::*;

#[test]
fn sfx_warmup_freezes_the_initial_intro_without_replaying_time_or_input() {
    let mut timing = HostTiming::default();
    timing.reset(1.0);
    let mut preload_was_ready = false;
    let stale_frame = timing.begin_frame(8.0);
    let mut input = InputState::default();
    input.key(KeyCode::KeyZ, true, false);
    let mut source_controller_step = SourceControllerStep {
        previous: SourceScreenActionEdges {
            start_pressed: true,
            ..Default::default()
        },
    };

    apply_sfx_startup_gate(
        Screen::Playing,
        false,
        &mut preload_was_ready,
        8.0,
        &mut timing,
        &mut input,
        &mut source_controller_step,
    );
    assert_eq!(
        source_controller_step.advance(SourceScreenActionEdges::default()),
        SourceScreenActionEdges::default(),
        "SFX warmup must discard queued controller screen edges"
    );
    assert!(!simulation_clock_running(
        Screen::Playing,
        true,
        false,
        false
    ));
    assert_eq!(input.take_tick(), spelunky_core::InputFrame::default());
    assert_eq!(
        timing.advance(stale_frame).ticks,
        0,
        "pre-warmup elapsed time belongs to the old clock generation"
    );

    let ready_after_a_full_tick =
        timing.begin_frame(8.0 + 1.0 / 240.0 + 1.0 / f64::from(spelunky_core::TICK_RATE));
    apply_sfx_startup_gate(
        Screen::Playing,
        true,
        &mut preload_was_ready,
        ready_after_a_full_tick.sampled_at,
        &mut timing,
        &mut input,
        &mut source_controller_step,
    );
    assert_eq!(
        timing.advance(ready_after_a_full_tick).ticks,
        0,
        "the ready-edge frame must not count the interval spent waiting for decode"
    );
    assert!(preload_was_ready);
    assert!(simulation_clock_running(Screen::Playing, true, false, true));
    let one_tick_after_ready = timing.begin_frame(
        ready_after_a_full_tick.sampled_at + 1.0 / f64::from(spelunky_core::TICK_RATE) + 0.001,
    );
    assert_eq!(timing.advance(one_tick_after_ready).ticks, 1);
}

#[test]
fn sfx_warmup_does_not_stop_settings_editor_or_donation_ticks() {
    for screen in [
        Screen::Settings(SettingsOrigin::Title),
        Screen::Editor,
        Screen::Donation,
    ] {
        assert!(ui_tick_clock_running(screen, true, false), "{screen:?}");
    }
    assert!(ui_tick_clock_running(Screen::Pause, true, false));
    assert!(!ui_tick_clock_running(
        Screen::Settings(SettingsOrigin::Title),
        false,
        false
    ));
    assert!(!ui_tick_clock_running(Screen::Editor, true, true));

    let mut timing = HostTiming::default();
    timing.reset(2.0);
    let generation = timing.generation_for_test();
    let mut preload_was_ready = false;
    let mut input = InputState::default();
    input.key(KeyCode::KeyZ, true, false);
    apply_sfx_startup_gate(
        Screen::Editor,
        false,
        &mut preload_was_ready,
        3.0,
        &mut timing,
        &mut input,
        &mut SourceControllerStep::default(),
    );
    assert_eq!(timing.generation_for_test(), generation);
    assert_ne!(input.take_tick(), spelunky_core::InputFrame::default());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn native_level_arguments_match_classic_case_insensitive_level_names() {
    for path in [
        "custom.lvl",
        "Custom.LVL",
        "levels/Custom.LvL",
        r"C:\levels\Custom.LVL",
    ] {
        assert!(is_level_argument(path), "{path}");
    }
    for path in ["stats.txt", "custom.lvl/notes.txt", ".lvl"] {
        assert!(!is_level_argument(path), "{path}");
    }
}

#[test]
fn custom_selector_controller_start_confirms_the_selected_level() {
    assert_eq!(
        controller_menu_key(Screen::Custom, UiButton::Pause, false),
        Some(KeyCode::Enter)
    );
    assert_eq!(
        controller_menu_key(Screen::Custom, UiButton::Confirm, false),
        Some(KeyCode::Enter)
    );
    assert_eq!(
        controller_menu_key(Screen::Custom, UiButton::Cancel, false),
        Some(KeyCode::Escape)
    );
    assert_eq!(
        controller_menu_key(Screen::Editor, UiButton::Confirm, false),
        Some(KeyCode::F5)
    );
    assert!(source_editor_controller_edge_allowed(
        UiButton::Confirm,
        [160.0, 120.0]
    ));
    assert!(!source_editor_controller_edge_allowed(
        UiButton::Confirm,
        [0.0, 120.0]
    ));
    assert!(source_editor_controller_edge_allowed(
        UiButton::Left,
        [0.0, 120.0]
    ));
    assert_eq!(
        controller_menu_key(Screen::Title, UiButton::Pause, false),
        Some(KeyCode::Enter)
    );
}

#[test]
fn configured_attack_runs_after_the_physical_editor_key_event() {
    let input = InputState::default();
    let key = EditorKey::new(&input, KeyCode::KeyX, [160.0, 120.0]);
    for control in [false, true] {
        let mut editor = EditorUi::new();
        assert!(matches!(
            key.dispatch(&mut editor, None, control),
            EditorCommand::None
        ));
        assert!(
            key.requests_playtest(&editor),
            "a modifier must not suppress Classic's configured Attack action"
        );
        assert!(matches!(
            editor.key(KeyCode::F5, None, false),
            EditorCommand::Play(_)
        ));
    }
}

#[test]
fn configured_attack_wins_over_a_conflicting_control_shortcut_after_source_key_event() {
    let mut input = InputState::default();
    input.set_bindings(&std::collections::BTreeMap::from([(
        "attack".into(),
        "KeyS".into(),
    )]));
    let mut editor = EditorUi::new();
    let cursor = [160.0, 120.0];

    let key = EditorKey::new(&input, KeyCode::KeyS, cursor);
    assert!(key.requests_playtest(&editor));
    assert!(matches!(
        key.dispatch(&mut editor, None, true),
        EditorCommand::None
    ));
    assert!(key.requests_playtest(&editor));
    assert!(matches!(
        editor.key(KeyCode::F5, None, false),
        EditorCommand::Play(_)
    ));
}

#[test]
fn configured_attack_still_applies_classic_e_before_a_control_shortcut() {
    let mut input = InputState::default();
    input.set_bindings(&std::collections::BTreeMap::from([(
        "attack".into(),
        "KeyE".into(),
    )]));
    let mut level = spelunky_core::level::Level::default();
    level.set_tile(0, 0, 'X').unwrap();
    level.exit_targets.push("NEXT".into());
    let mut editor = EditorUi::new();
    editor.load("door.lvl", &level.to_text()).unwrap();
    let cursor = [4.0, 40.0];
    editor.pointer(cursor[0], cursor[1], false, false);

    let key = EditorKey::new(&input, KeyCode::KeyE, cursor);
    assert!(key.requests_playtest(&editor));
    assert!(matches!(
        key.dispatch(&mut editor, None, true),
        EditorCommand::None
    ));
    assert!(
        !editor.can_playtest_action(),
        "Classic E enters the door editor before its Step checks Attack"
    );
    assert!(
        !key.requests_playtest(&editor),
        "text entry suppresses the later test action"
    );
}

#[test]
fn configured_attack_preempts_port_only_editor_shortcuts() {
    for (key, binding) in [
        (KeyCode::KeyN, "KeyN"),
        (KeyCode::KeyM, "KeyM"),
        (KeyCode::KeyL, "KeyL"),
    ] {
        let mut input = InputState::default();
        input.set_bindings(&std::collections::BTreeMap::from([(
            "attack".into(),
            binding.into(),
        )]));
        let mut editor = EditorUi::new();

        let event = EditorKey::new(&input, key, [160.0, 120.0]);
        assert!(event.requests_playtest(&editor), "{binding}");
        assert!(matches!(
            event.dispatch(&mut editor, None, false),
            EditorCommand::Play(_)
        ));
        assert!(
            editor.can_playtest_action(),
            "{binding} must not open a port shortcut"
        );
    }
}

#[test]
fn configured_editor_attack_uses_strict_centered_logical_view_bounds() {
    for cursor in [
        [0.0, 120.0],
        [320.0, 120.0],
        [160.0, 0.0],
        [160.0, 240.0],
        [-0.01, 120.0],
        [320.01, 120.0],
    ] {
        assert!(
            !source_editor_pointer_in_view(cursor),
            "logical edge/outside pointer {cursor:?} must be excluded"
        );
    }
    assert!(source_editor_pointer_in_view([0.01, 0.01]));
    assert!(source_editor_pointer_in_view([319.99, 239.99]));

    // A 16:9 surface expands the logical viewport horizontally. Its
    // centered editor still occupies the authored 320x240 region.
    let left_edge = logical_pointer(240.0, 540.0, 1920, 1080);
    let center = logical_pointer(960.0, 540.0, 1920, 1080);
    let right_edge = logical_pointer(1680.0, 540.0, 1920, 1080);
    let expanded_margin = logical_pointer(0.0, 540.0, 1920, 1080);
    assert!(left_edge[0].abs() < f32::EPSILON * 320.0);
    assert_eq!(left_edge[1], 120.0);
    assert_eq!(center, [160.0, 120.0]);
    assert!((320.0 - right_edge[0]).abs() < f32::EPSILON * 320.0);
    assert_eq!(right_edge[1], 120.0);
    assert!(!source_editor_pointer_in_view(left_edge));
    assert!(source_editor_pointer_in_view(center));
    assert!(!source_editor_pointer_in_view(right_edge));
    assert!(!source_editor_pointer_in_view(expanded_margin));

    let mut input = InputState::default();
    input.set_bindings(&std::collections::BTreeMap::from([(
        "attack".into(),
        "KeyX".into(),
    )]));
    let editor = EditorUi::new();
    assert!(!EditorKey::new(&input, KeyCode::KeyX, left_edge).requests_playtest(&editor));
    assert!(EditorKey::new(&input, KeyCode::KeyX, center).requests_playtest(&editor));
    assert!(!EditorKey::new(&input, KeyCode::KeyX, right_edge).requests_playtest(&editor));
}

#[test]
fn editor_attack_is_not_routed_from_the_stale_cursor_after_window_leave() {
    let mut app = App::new_for_test(Store::fresh_for_test());
    app.screen = Screen::Editor;
    app.cursor = [160.0, 120.0];
    app.cursor_physical = Some([960.0, 540.0]);
    app.input.set_bindings(&std::collections::BTreeMap::from([(
        "attack".into(),
        "KeyX".into(),
    )]));

    assert!(
        EditorKey::new(&app.input, KeyCode::KeyX, app.cursor).requests_playtest(&app.editor),
        "Attack tests a level while the pointer is inside the authored view"
    );

    // This is the same handler called by WindowEvent::CursorLeft.
    app.window_cursor_left();

    assert_eq!(app.cursor, [-1.0, -1.0]);
    assert_eq!(app.cursor_physical, None);
    assert!(
        !EditorKey::new(&app.input, KeyCode::KeyX, app.cursor).requests_playtest(&app.editor),
        "Classic's Step does not test when mouse_x/y are outside the view"
    );
}

#[test]
fn attack_rebound_to_escape_opens_exit_confirmation_before_editor_step() {
    let mut input = InputState::default();
    input.set_bindings(&std::collections::BTreeMap::from([(
        "attack".into(),
        "Escape".into(),
    )]));
    let mut editor = EditorUi::new();

    assert!(matches!(
        editor.key(KeyCode::Escape, None, false),
        EditorCommand::None
    ));
    assert!(
        !editor.can_playtest_action(),
        "Escape opens the save/exit confirmation"
    );
    assert!(
        !EditorKey::new(&input, KeyCode::Escape, [160.0, 120.0]).requests_playtest(&editor),
        "the source Step no longer sees an editable room"
    );
}

#[test]
fn attack_rebound_to_e_enters_sign_or_door_editing_before_editor_step() {
    let mut input = InputState::default();
    input.set_bindings(&std::collections::BTreeMap::from([(
        "attack".into(),
        "KeyE".into(),
    )]));
    for (tile, label) in [('I', "sign"), ('X', "door")] {
        let mut level = spelunky_core::level::Level::default();
        level.set_tile(0, 0, tile).unwrap();
        if tile == 'I' {
            // A zero-exit Classic level concatenates the sign count onto
            // the exit count, so include an exit to keep this fixture
            // focused on opening the sign editor.
            level.exit_targets.push("destination".into());
            level.signs.push("hello".into());
        } else {
            level.exit_targets.push("next".into());
        }
        let mut editor = EditorUi::new();
        editor
            .load(&format!("{label}.lvl"), &level.to_text())
            .unwrap();
        editor.pointer(4.0, 40.0, false, false);

        assert!(matches!(
            editor.key(KeyCode::KeyE, None, false),
            EditorCommand::None
        ));
        assert!(
            !editor.can_playtest_action(),
            "E opens {label} text editing"
        );
        assert!(
            !EditorKey::new(&input, KeyCode::KeyE, [160.0, 120.0]).requests_playtest(&editor),
            "after E opens {label} editing, the source Step no longer sees an editable room"
        );
    }
}

#[test]
fn shortcut_menu_start_matches_direct_destination_room_create() {
    use spelunky_core::{Game, SourceMusicCommand, SourceMusicState};

    let seed = 0x0bad_cafe;
    let rules = spelunky_core::RulesPreset::Classic;
    let music = SourceMusicState::default();
    let mut save = crate::storage::SaveData::default();
    save.first_time = false;
    save.unlocks.extend(
        ["shortcut_5", "character_tunnelman"]
            .into_iter()
            .map(str::to_owned),
    );

    // Classic's xSHORTCUT5 portal sets currLevel=5 and enters rLevel
    // directly (oPlayer1 Animation end.xml:152-158); its exit stops all
    // music before room Create (oPlayer1 Step.xml:793).
    save.settings.graphics_high = false;
    let previous = Game::shell_with_music(41, rules, music.session_state());
    let shortcut = CampaignEntry::Shortcut(5).start(seed, &save, &previous);
    let mut direct = Game::shell_with_music(seed, rules, music.session_state());
    direct.set_graphics_high(false);
    hydrate_run(&mut direct, &save);
    direct.start_from_hub(false, 5);

    assert_eq!(
        serde_json::to_value(&shortcut.world).unwrap(),
        serde_json::to_value(&direct.world).unwrap()
    );
    assert_eq!(shortcut.rng.state_bits(), direct.rng.state_bits());
    assert!(shortcut.flags.contains("used_shortcut"));
    assert_eq!(
        &shortcut.source_music.pending[..3],
        [
            SourceMusicCommand::StopAll,
            SourceMusicCommand::Play {
                name: "musLush".into(),
                looping: true,
                if_idle: true,
            },
            SourceMusicCommand::Frequency {
                name: "musLush".into(),
                hz: 44_100,
            },
        ],
        "title music must stop before the destination room starts its track"
    );
    assert_eq!(
        shortcut
            .source_music
            .pending
            .iter()
            .filter_map(|command| match command {
                SourceMusicCommand::Play { name, .. } => Some(name.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>(),
        ["musLush"],
        "a direct shortcut room queues only its own room music"
    );

    let mut old_menu_route =
        Game::new_with_music_and_graphics(seed, rules, music.session_state(), false);
    hydrate_run(&mut old_menu_route, &save);
    old_menu_route.flags.insert("used_shortcut".into());
    old_menu_route.data.insert("next_level".into(), 5.0);
    old_menu_route.next_level();
    assert_ne!(
        shortcut.rng.state_bits(),
        old_menu_route.rng.state_bits(),
        "the old level-1-then-level-5 route consumed extra source RNG"
    );
    assert_eq!(
        old_menu_route
            .source_music
            .pending
            .iter()
            .filter_map(|command| match command {
                SourceMusicCommand::Play { name, .. } => Some(name.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>(),
        ["musCave", "musLush"]
    );
}

#[test]
fn editor_palette_progress_comes_from_persisted_shortcut_unlocks() {
    let game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    let cases: &[(&[&str], (bool, bool, bool))] = &[
        (&[], (false, false, false)),
        (&["shortcut_5"][..], (true, false, false)),
        (&["shortcut_5", "shortcut_9"][..], (true, true, false)),
        (&["shortcut_9"][..], (true, true, false)),
        (
            &["shortcut_5", "shortcut_9", "shortcut_13"][..],
            (true, true, true),
        ),
        // A later stored unlock implies the earlier source tunnel stages.
        (&["shortcut_13"][..], (true, true, true)),
    ];
    for &(flags, expected) in cases {
        let unlocks = flags.iter().map(|flag| (*flag).to_owned()).collect();
        let progress = editor_palette_progress_for_game(&unlocks, &game);
        assert_eq!(
            (
                progress.shortcut_5,
                progress.shortcut_9,
                progress.shortcut_13
            ),
            expected
        );
    }
}

#[test]
fn live_shortcuts_are_available_to_the_editor_before_the_score_save_boundary() {
    let unlocks = std::collections::BTreeSet::new();
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    game.flags.insert("shortcut_9".into());

    let progress = editor_palette_progress_for_game(&unlocks, &game);

    assert!(progress.shortcut_5);
    assert!(progress.shortcut_9);
    assert!(!progress.shortcut_13);
    assert!(shortcut_unlocked(&unlocks, &game, "shortcut_9"));
}

#[test]
fn live_shortcut_unlocks_wait_for_source_highscore_update_to_persist() {
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    game.flags
        .extend(["shortcut_5", "unlock_sun", "trophy_money_3"].map(str::to_owned));
    game.data.insert("tunnel1_remaining".into(), 0.);
    let mut save = crate::storage::SaveData::default();

    assert!(capture_live_persistent_unlocks(&game, &mut save));
    assert!(!save.unlocks.contains("shortcut_5"));
    assert!(save.unlocks.contains("unlock_sun"));
    assert!(save.unlocks.contains("trophy_money_3"));

    game.flags.insert("source_highscore_update_pending".into());
    assert!(commit_source_highscore_update(&mut game, &mut save));
    assert!(save.unlocks.contains("shortcut_5"));
    assert_eq!(save.tunnel_remaining["tunnel1_remaining"], 0);
}

#[test]
fn live_hub_unlocks_only_report_durable_character_changes() {
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    game.flags
        .extend(["hub", "character_tunnelman"].map(str::to_owned));
    let mut save = crate::storage::SaveData::default();
    save.unlocks.insert("character_damsel".into());

    assert!(capture_live_persistent_unlocks(&game, &mut save));
    assert_eq!(save.unlocks.len(), 1);
    assert!(save.unlocks.contains("character_tunnelman"));
    assert!(!capture_live_persistent_unlocks(&game, &mut save));

    game.flags.insert("cheats_used".into());
    assert!(capture_live_persistent_unlocks(&game, &mut save));
    assert!(save.unlocks.is_empty());
}

#[test]
fn tunnel_session_state_survives_saved_profile_hydration_on_game_replacement() {
    let mut previous = Game::shell(7, spelunky_core::RulesPreset::Classic);
    previous.data.insert("tunnel1_remaining".into(), 0.);
    previous.data.insert("tunnel2_remaining".into(), 137_000.);
    previous.data.insert("tunnel3_remaining".into(), 284_000.);
    previous.flags.insert("shortcut_5".into());

    let mut save = crate::storage::SaveData::default();
    save.tunnel_remaining = std::collections::BTreeMap::from([
        ("tunnel1_remaining".into(), 100_000),
        ("tunnel2_remaining".into(), 200_000),
        ("tunnel3_remaining".into(), 300_000),
    ]);
    let mut next = Game::shell(8, save.settings.rules);
    hydrate_run_with_session(&mut next, &save, &previous);

    assert_eq!(next.data["tunnel1_remaining"], 0.);
    assert_eq!(next.data["tunnel2_remaining"], 137_000.);
    assert_eq!(next.data["tunnel3_remaining"], 284_000.);
    assert!(next.flags.contains("shortcut_5"));
}

#[test]
fn completed_tunnel_donation_persists_and_opens_the_level_nine_hub_portal() {
    use super::{commit_source_highscore_update, hydrate_run};
    use crate::donation_ui::TransitionDonation;
    use spelunky_core::{Area, Game, InputFrame, PlayerState, RulesPreset, RunState, Vec2};

    let mut game = Game::shell(0x51_09, RulesPreset::Classic);
    game.world.level = 8;
    game.state = RunState::Transition;
    game.player.money = 200_000;
    game.flags.insert("shortcut_5".into());
    game.data.insert("tunnel1_remaining".into(), 0.);
    game.data.insert("tunnel2_remaining".into(), 200_000.);

    let mut donation = TransitionDonation::begin(&game).expect("level eight offer");
    assert_eq!((donation.stage, donation.destination), (2, 9));
    for tick in 0..400 {
        donation.tick(
            &mut game,
            &InputFrame {
                up: true,
                up_pressed: tick == 0,
                ..InputFrame::default()
            },
        );
        if donation.amount == 200_000 {
            break;
        }
    }
    assert_eq!(donation.amount, 200_000);
    assert_eq!(
        donation.tick(
            &mut game,
            &InputFrame {
                attack_pressed: true,
                ..InputFrame::default()
            }
        ),
        200_000
    );
    assert_eq!(game.player.money, 0);
    assert!(game.flags.contains("shortcut_9"));
    assert_eq!(game.data["tunnel2_remaining"], 0.);

    let mut save = crate::storage::SaveData::default();
    game.flags.insert("source_highscore_update_pending".into());
    assert!(commit_source_highscore_update(&mut game, &mut save));
    assert!(save.unlocks.contains("shortcut_9"));
    assert!(save.unlocks.contains("shortcut_5"));
    assert_eq!(save.tunnel_remaining["tunnel2_remaining"], 0);

    let mut title = Game::shell(0x51_09, RulesPreset::Classic);
    hydrate_run(&mut title, &save);
    title.load_hub(spelunky_core::hub::HubKind::Title);
    let portal = title
        .world
        .entities
        .iter()
        .find(|entity| entity.alive && entity.object == "oXShortcut9")
        .expect("saved donation creates the level-nine portal")
        .bounds();
    title.player.place_at(Vec2::new(
        portal.x + portal.w / 2.0,
        portal.y + portal.h / 2.0,
    ));
    title.player.grounded = true;
    title.player.state = PlayerState::Standing;
    title.step(&InputFrame {
        up: true,
        ..InputFrame::default()
    });
    for _ in 0..100 {
        if title.flags.contains("hub_destination:shortcut9") {
            break;
        }
        title.step(&InputFrame::default());
    }
    assert!(title.flags.contains("hub_destination:shortcut9"));

    title.start_from_title_shortcut(9);
    assert_eq!(title.world.level, 9);
    assert_eq!(title.world.area, Area::Ice);
    assert!(title.flags.contains("used_shortcut"));
}

#[test]
fn fresh_store_hydration_skips_the_first_tunnel_man_offer() {
    let store = crate::storage::Store::fresh_for_test();
    let mut game = Game::shell(7, store.data.settings.rules);
    hydrate_run(&mut game, &store.data);

    game.world.level = 4;
    game.state = RunState::Transition;
    assert_eq!(game.data["tunnel1_remaining"], 100_001.);
    assert_eq!(spelunky_core::progression::tunnel_offer(&game), None);
}

#[test]
fn scores_reset_persists_source_sentinels_and_preserves_the_selected_character_and_lifetime_stats()
{
    let mut save = crate::storage::SaveData::default();
    save.first_time = false;
    save.lifetime_stats.total_crates = 17;
    save.unlocks.extend(
        [
            "character_tunnelman",
            "unlock_tunnel_man",
            "unlock_sun",
            "trophy_money_3",
            "shortcut_5",
        ]
        .map(str::to_owned),
    );
    save.challenge_records.insert("mini1".into(), 42);
    let mut game = Game::shell(7, save.settings.rules);
    hydrate_run(&mut game, &save);
    game.state = RunState::Dead;
    save.records.push(campaign_record(&game).unwrap());
    game.data.insert("tunnel1_remaining".into(), 84_000.);
    game.data.insert("tunnel2_remaining".into(), 173_000.);
    game.data.insert("tunnel3_remaining".into(), 271_000.);
    save.tunnel_remaining = std::collections::BTreeMap::from([
        ("tunnel1_remaining".into(), 84_000),
        ("tunnel2_remaining".into(), 173_000),
        ("tunnel3_remaining".into(), 271_000),
    ]);
    assert!(game.flags.contains("shortcut_5"));
    assert!(!consume_highscores_reset(&mut game, &mut save));
    assert_eq!(save.records.len(), 1);
    assert_eq!(game.data["tunnel1_remaining"], 84_000.);
    assert_eq!(game.data["tunnel2_remaining"], 173_000.);
    assert_eq!(game.data["tunnel3_remaining"], 271_000.);
    game.flags.insert("highscores_clear_requested".into());
    assert!(consume_highscores_reset(&mut game, &mut save));
    assert!(!consume_highscores_reset(&mut game, &mut save));
    assert!(save.records.is_empty());
    assert!(!save.first_time, "the current process flag is unchanged");
    assert!(save.challenge_records.is_empty());
    assert_eq!(
        save.unlocks,
        std::collections::BTreeSet::from(["character_tunnelman".into()])
    );
    assert!(!game.flags.contains("shortcut_5"));
    assert_eq!(game.data["tunnel1_remaining"], 100_001.);
    assert_eq!(game.data["tunnel2_remaining"], 200_001.);
    assert!(!game.data.contains_key("tunnel3_remaining"));
    assert_eq!(
        save.tunnel_remaining,
        std::collections::BTreeMap::from([
            ("tunnel1_remaining".into(), 100_001),
            ("tunnel2_remaining".into(), 200_001),
        ])
    );
    save.tunnel_remaining
        .extend(donation_ui::profile_progress(&game));
    assert_eq!(save.tunnel_remaining["tunnel1_remaining"], 100_001);
    assert_eq!(save.tunnel_remaining["tunnel2_remaining"], 200_001);
    let mut reset_profile = crate::storage::Store::fresh_for_test();
    reset_profile.data = save.clone();
    let reset_on_next_process = reset_profile.reload_for_test().unwrap();
    assert!(!reset_on_next_process.data.first_time);
    let reopened = crate::storage::SaveData::from_json(&save.to_json().unwrap()).unwrap();
    assert!(
        !reopened.first_time,
        "the current session remains established"
    );
    let mut next = Game::shell(8, reopened.settings.rules);
    hydrate_run(&mut next, &reopened);
    assert_eq!(
        spelunky_core::characters::selected(&next),
        spelunky_core::characters::Character::TunnelMan
    );
    assert_eq!(next.lifetime_stats.total_crates, 17);
    assert!(!next.flags.contains("first_time"));
}

#[test]
fn completed_second_tunnel_marker_survives_profile_round_trip() {
    use spelunky_core::{Game, RulesPreset, RunState};

    let mut game = Game::shell(8, RulesPreset::Classic);
    game.world.level = 8;
    game.state = RunState::Transition;
    game.flags.insert("shortcut_5".into());
    game.data.insert("tunnel2_remaining".into(), 200_000.);
    game.player.money = 200_000;
    assert_eq!(
        spelunky_core::progression::donate_to_tunnel(&mut game, 200_000),
        200_000
    );

    let mut save = crate::storage::SaveData::default();
    save.tunnel_remaining = donation_ui::profile_progress(&game);
    assert_eq!(save.tunnel_remaining["tunnel3_remaining"], 300_001);
    let reopened = crate::storage::SaveData::from_json(&save.to_json().unwrap()).unwrap();

    let mut next = Game::shell(9, RulesPreset::Classic);
    hydrate_run(&mut next, &reopened);
    next.world.level = 12;
    next.state = RunState::Transition;
    assert_eq!(spelunky_core::progression::tunnel_offer(&next), None);
}

#[test]
fn source_record_markers_compare_previous_scores_and_eligible_winning_times() {
    let old = Record {
        seed: 1,
        rng_algorithm: spelunky_core::RngAlgorithm::LegacySplitMix64V1,
        simulation_version: 0,
        rules: spelunky_core::RulesPreset::Classic,
        score: 100,
        level: 16,
        ticks: 0,
        elapsed_ms: Some(500_000),
        fastest_eligible: true,
        won: true,
        kills: 5,
        rescues: 2,
    };
    assert!(
        record_improvements(
            &old,
            std::slice::from_ref(&old),
            crate::storage::SourceHighscores::default(),
        )
        .is_empty()
    );
    let mut next = old.clone();
    next.score += 1;
    next.kills += 1;
    next.rescues += 1;
    next.elapsed_ms = Some(499_000);
    assert_eq!(
        record_improvements(
            &next,
            std::slice::from_ref(&old),
            crate::storage::SourceHighscores::default(),
        ),
        ["new_money", "new_kills", "new_saves", "new_time"]
            .map(str::to_owned)
            .into_iter()
            .collect()
    );
    next.fastest_eligible = false;
    assert!(
        !record_improvements(
            &next,
            std::slice::from_ref(&old),
            crate::storage::SourceHighscores::default(),
        )
        .contains("new_time")
    );
    next.fastest_eligible = true;
    next.won = false;
    assert!(
        !record_improvements(
            &next,
            std::slice::from_ref(&old),
            crate::storage::SourceHighscores::default(),
        )
        .contains("new_time")
    );
    next.won = true;
    assert!(
        record_improvements(&next, &[], crate::storage::SourceHighscores::default(),)
            .contains("new_time")
    );

    let mut source_best = crate::storage::SourceHighscores::default();
    source_best.money = next.score + 1;
    assert!(!record_improvements(&next, &[], source_best).contains("new_money"));
}

#[test]
fn challenge_highscore_snapshots_store_global_bests_and_tunnel_progress_once() {
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    game.load_hub(spelunky_core::hub::HubKind::Sun);
    game.flags.insert("hub_challenge_finished".into());
    game.flags.insert("source_highscore_update_pending".into());
    game.data.insert("mini1".into(), 38.0);
    game.data.insert("kills".into(), 72.0);
    game.data.insert("damsels".into(), 3.0);
    game.data.insert("tunnel1_remaining".into(), 64_000.0);
    game.data.insert("tunnel2_remaining".into(), 170_000.0);
    game.data.insert("tunnel3_remaining".into(), 290_000.0);
    game.player.money = 260_000;

    let mut save = crate::storage::SaveData::default();
    assert!(commit_source_highscore_update(&mut game, &mut save));
    assert_eq!(
        save.source_highscores,
        crate::storage::SourceHighscores {
            money: 260_000,
            kills: 72,
            saves: 3,
        }
    );
    assert_eq!(save.challenge_records["mini1"], 38);
    assert_eq!(save.tunnel_remaining["tunnel1_remaining"], 64_000);
    assert_eq!(save.tunnel_remaining["tunnel2_remaining"], 170_000);
    assert_eq!(save.tunnel_remaining["tunnel3_remaining"], 290_000);
    assert!(game.flags.contains("new_money"));
    assert!(game.flags.contains("new_kills"));
    assert!(game.flags.contains("new_saves"));
    assert!(!game.flags.contains("source_highscore_update_pending"));
    assert!(!commit_source_highscore_update(&mut game, &mut save));

    let mut profile = crate::storage::Store::fresh_for_test();
    profile.data = save;
    let reopened = profile.reload_for_test().unwrap();
    assert!(!reopened.data.first_time);
    assert_eq!(reopened.data.source_highscores.money, 260_000);
    assert_eq!(reopened.data.challenge_records["mini1"], 38);
    assert_eq!(reopened.data.tunnel_remaining["tunnel1_remaining"], 64_000);
}

#[test]
fn challenge_score_updates_leave_first_time_as_process_state() {
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    game.load_hub(spelunky_core::hub::HubKind::Sun);
    game.flags.insert("hub_challenge_finished".into());
    game.flags.insert("source_highscore_update_pending".into());
    game.data.insert("mini1".into(), 42.0);

    let mut profile = crate::storage::Store::fresh_for_test();
    assert!(profile.data.first_time);
    assert!(commit_source_highscore_update(&mut game, &mut profile.data));
    assert_eq!(profile.data.challenge_records["mini1"], 42);
    assert_eq!(profile.data.source_highscores, Default::default());
    assert!(profile.data.first_time);
    assert!(!profile.reload_for_test().unwrap().data.first_time);

    let mut game = Game::shell(8, spelunky_core::RulesPreset::Classic);
    game.load_hub(spelunky_core::hub::HubKind::Sun);
    game.flags.insert("hub_challenge_finished".into());
    game.flags.insert("source_highscore_update_pending".into());
    game.player.money = 1;

    assert!(commit_source_highscore_update(&mut game, &mut profile.data));
    assert_eq!(profile.data.source_highscores.money, 1);
    assert!(profile.data.first_time);
    assert!(!profile.reload_for_test().unwrap().data.first_time);
}

#[test]
fn challenge_death_highscore_uses_lethal_step_counters() {
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    game.load_hub(spelunky_core::hub::HubKind::Moon);
    game.flags.insert("source_highscore_update_pending".into());
    game.state = RunState::Dead;
    game.player.money = 260_000;
    game.data.insert("kills".into(), 72.0);
    game.data.insert("damsels".into(), 3.0);
    game.death_stats_snapshot = Some(spelunky_core::DeathStatsSnapshot {
        money: 50_000,
        kills: 12,
        saves: 1,
    });

    let mut save = crate::storage::SaveData::default();
    assert!(commit_source_highscore_update(&mut game, &mut save));
    assert_eq!(
        save.source_highscores,
        crate::storage::SourceHighscores {
            money: 50_000,
            kills: 12,
            saves: 1,
        }
    );
}

#[test]
fn challenge_score_thresholds_project_saved_trophies_and_doors() {
    let mut save = crate::storage::SaveData::default();
    save.source_highscores.kills = 119;
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    game.flags.insert("source_highscore_update_pending".into());
    game.state = RunState::Dead;
    game.death_stats_snapshot = Some(spelunky_core::DeathStatsSnapshot {
        money: 0,
        kills: 120,
        saves: 0,
    });

    assert!(commit_source_highscore_update(&mut game, &mut save));
    assert_eq!(save.source_highscores.kills, 120);
    assert!(save.unlocks.contains("trophy_kills_3"));
    assert!(save.unlocks.contains("unlock_stars"));

    let scores = spelunky_core::hub::world(spelunky_core::hub::HubKind::Scores, &save.unlocks);
    assert!(scores.entities.iter().any(|entity| {
        entity.object == "oTrophy"
            && entity.pos == spelunky_core::Vec2::new(32.0, 96.0)
            && entity.sprite == "sGoldTrophy"
    }));
    assert!(scores.entities.iter().any(|entity| {
        entity.object == "oXStars" && entity.pos == spelunky_core::Vec2::new(32.0, 112.0)
    }));

    let mut old_save = crate::storage::SaveData::default();
    old_save.source_highscores.kills = 120;
    let scores = ProfileScores::calculate(old_save.source_highscores, &old_save.records);
    assert!(scores.capture_unlocks(&mut old_save.unlocks));
    assert!(old_save.unlocks.contains("unlock_stars"));
}

#[test]
fn custom_highscore_gate_discards_pending_score_updates_and_campaign_records() {
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    game.load_hub(spelunky_core::hub::HubKind::Moon);
    game.flags.insert("scores_disabled".into());
    game.flags.insert("hub_challenge_finished".into());
    game.flags.insert("source_highscore_update_pending".into());
    game.data.insert("mini2".into(), 50.0);
    game.player.money = 90_000;
    game.state = RunState::Dead;
    game.flags.remove("hub");

    let mut save = crate::storage::SaveData::default();
    assert!(!commit_source_highscore_update(&mut game, &mut save));
    assert_eq!(
        save.source_highscores,
        crate::storage::SourceHighscores::default()
    );
    assert!(save.challenge_records.is_empty());
    assert!(save.tunnel_remaining.is_empty());
    assert!(campaign_record(&game).is_none());
    assert!(!game.flags.contains("source_highscore_update_pending"));
}

#[test]
fn cheat_used_runs_do_not_persist_scores_challenges_or_unlocks() {
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    let mut cheats = crate::cheat_ui::CheatUi::default();
    assert!(!cheats.key(winit::keyboard::KeyCode::Enter, &mut game));
    assert!(game.flags.contains("cheats_used"));
    assert_eq!(game.player.health, 99.0);

    game.flags.extend(
        [
            "hub",
            "hub_challenge_finished",
            "source_highscore_update_pending",
            "shortcut_5",
            "unlock_stars",
            "trophy_kills_3",
        ]
        .map(str::to_owned),
    );
    game.data.insert("mini1".into(), 99.0);
    game.data.insert("kills".into(), 500.0);
    game.data.insert("damsels".into(), 12.0);
    game.state = RunState::Dead;
    assert!(campaign_record(&game).is_none());

    let mut save = crate::storage::SaveData::default();
    assert!(!commit_source_highscore_update(&mut game, &mut save));
    assert!(!capture_challenge_records(
        &game,
        &mut save.challenge_records
    ));
    assert!(!capture_live_persistent_unlocks(&game, &mut save));
    assert_eq!(
        save.source_highscores,
        crate::storage::SourceHighscores::default()
    );
    assert!(save.challenge_records.is_empty());
    assert!(save.tunnel_remaining.is_empty());
    assert!(save.unlocks.is_empty());
    assert!(!game.flags.contains("source_highscore_update_pending"));
}

#[test]
fn lifetime_snapshots_survive_new_runs_without_aggregating_deaths() {
    use spelunky_core::statistics::{EnemyKill, LifetimeCounter};
    let mut save = crate::storage::SaveData::default();
    save.lifetime_stats.enemy_kills[0] = 3;
    let mut game = Game::shell(7, save.settings.rules);
    hydrate_run(&mut game, &save);
    assert_eq!(game.lifetime_stats.enemy_kills[0], 3);
    game.lifetime_stats.enemy_kill(EnemyKill::Snake);
    game.lifetime_stats.increment(LifetimeCounter::TotalCrates);
    assert!(capture_lifetime_stats(&game, &mut save));
    assert!(!capture_lifetime_stats(&game, &mut save));
    let reopened = crate::storage::SaveData::from_json(&save.to_json().unwrap()).unwrap();
    let mut next = Game::shell(8, reopened.settings.rules);
    hydrate_run(&mut next, &reopened);
    assert_eq!(next.lifetime_stats, game.lifetime_stats);
    assert_eq!(next.lifetime_stats.level_deaths, [0; 16]);
    assert_eq!(next.lifetime_stats.misc_deaths, [0; 12]);
    assert_eq!(next.lifetime_stats.total_crates, 1);
}
#[test]
fn exit_snapshot_persists_final_lifetime_stats_without_another_run_event() {
    use spelunky_core::statistics::LifetimeCounter;

    let mut save = crate::storage::SaveData::default();
    let mut game = Game::shell(7, save.settings.rules);
    game.lifetime_stats.increment(LifetimeCounter::TotalChests);

    assert!(capture_lifetime_stats(&game, &mut save));
    assert!(!capture_lifetime_stats(&game, &mut save));

    let reopened = crate::storage::SaveData::from_json(&save.to_json().unwrap()).unwrap();
    assert_eq!(reopened.lifetime_stats, game.lifetime_stats);
    assert_eq!(reopened.lifetime_stats.total_chests, 1);
}
#[test]
fn host_classic_stats_import_replaces_once_and_persists_the_legacy_marker() {
    let mut legacy = spelunky_core::statistics::LifetimeStats::default();
    legacy.total_crates = 23;
    legacy.enemy_kills[8] = 4;
    legacy.total_monkey_kills = 5;
    let report = legacy.to_classic_report();

    let mut save = crate::storage::SaveData::default();
    save.lifetime_stats.total_crates = 99;
    let mut current_game = Game::shell(3, save.settings.rules);
    current_game.lifetime_stats = save.lifetime_stats.clone();
    apply_classic_stats_import(&mut save, &mut current_game, &report).unwrap();
    assert!(save.first_time);
    assert_eq!(
        CampaignEntry::Adventure.for_profile(&save),
        CampaignEntry::Tutorial
    );
    assert_eq!(save.lifetime_stats, legacy);
    assert_eq!(current_game.lifetime_stats, legacy);
    assert!(save.classic_stats_imported);

    let reopened = crate::storage::SaveData::from_json(&save.to_json().unwrap()).unwrap();
    assert_eq!(reopened.lifetime_stats, legacy);
    assert!(reopened.classic_stats_imported);
    assert!(apply_classic_stats_import(&mut save, &mut current_game, &report).is_err());
    assert_eq!(save.lifetime_stats, legacy);
    assert_eq!(current_game.lifetime_stats, legacy);
}

fn test_snapshot(screen: Screen, game: &Game, alpha: f64, pixel_snap: bool) -> serde_json::Value {
    frame_snapshot(screen, game, alpha, pixel_snap, Viewport::canonical())
}

#[test]
fn browser_snapshot_reports_cinematic_gates_without_advancing_them() {
    use spelunky_core::ending::{EndingKind, EndingStage, EndingState};
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    game.data.insert("xmoney".into(), 123.);
    game.data.insert("time".into(), 549_000.);
    let mut ending = EndingState::new(&game, EndingKind::Transition, EndingStage::Transition);
    ending.draw_loot = 2;
    ending.money_count = 123;
    game.ending = Some(ending);
    game.state = RunState::Ending;
    let hash = game.state_hash();
    let snapshot = test_snapshot(Screen::Playing, &game, HostTiming::default().alpha(), false);
    assert_eq!(snapshot["ending"]["kind"], "Transition");
    assert_eq!(snapshot["ending"]["stage"], "Transition");
    assert_eq!(snapshot["ending"]["drawLoot"], 2);
    assert_eq!(snapshot["ending"]["levelMoney"], 123);
    assert_eq!(snapshot["ending"]["moneyCount"], 123);
    assert_eq!(snapshot["sourceTimeMs"], 549_000);
    assert_eq!(hash, game.state_hash());
}
#[test]
fn cinematic_start_cannot_confirm_or_pay_a_tunnel_donation() {
    use spelunky_core::{
        InputFrame, RulesPreset,
        ending::{self, EndingKind, EndingStage},
    };
    let mut game = Game::shell(25, RulesPreset::Classic);
    game.world.level = 4;
    game.player.money = 100_000;
    game.data.insert("tunnel1_remaining".into(), 100_000.);
    ending::begin_exit(&mut game, EndingKind::Transition);
    for _ in 0..100 {
        if game.ending.as_ref().unwrap().stage == EndingStage::Transition {
            break;
        }
        game.step(&InputFrame::default());
    }
    let tunnel = game
        .world
        .entities
        .iter()
        .find(|entity| entity.object == "oTunnelMan")
        .unwrap()
        .id;
    for _ in 0..100 {
        if game.world.entity(tunnel).unwrap().value("talk") == 1. {
            break;
        }
        game.step(&InputFrame::default());
    }
    assert_eq!(game.world.entity(tunnel).unwrap().value("talk"), 1.);
    let mut input = InputFrame::default();
    let mut pending = true;
    apply_cinematic_start(&mut input, &mut pending);
    assert!(input.start_pressed);
    assert!(!input.attack_pressed);
    assert!(!pending);
    game.step(&input);
    assert_eq!(game.world.entity(tunnel).unwrap().value("talk"), 1.);
    assert_eq!(game.player.money, 100_000);
    let mut controls = InputState::default();
    controls.key(KeyCode::KeyX, true, false);
    let attack = controls.take_tick();
    assert!(attack.attack_pressed);
    game.step(&attack);
    assert_eq!(game.world.entity(tunnel).unwrap().value("talk"), 2.);
    let up = InputFrame {
        up: true,
        ..Default::default()
    };
    for _ in 0..20 {
        game.step(&up);
    }
    assert_eq!(
        game.world.entity(tunnel).unwrap().value("donate"),
        100.,
        "the transition controller applies the initial direction press"
    );
    game.step(&up);
    assert_eq!(game.world.entity(tunnel).unwrap().value("donate"), 200.);
    game.step(&input);
    assert_eq!(game.world.entity(tunnel).unwrap().value("talk"), 2.);
    assert_eq!(game.player.money, 100_000);
    let donation = game.world.entity(tunnel).unwrap().value("donate") as u32;
    game.step(&attack);
    assert_eq!(game.world.entity(tunnel).unwrap().value("talk"), 3.);
    assert_eq!(game.player.money, 100_000 - donation);
    assert_eq!(
        game.data["tunnel1_remaining"],
        f64::from(100_000 - donation)
    );
    assert_eq!(game.state, RunState::Ending);
}
#[test]
fn adaptive_snapshot_projects_live_and_frozen_hidden_actors_without_mutation() {
    let level = spelunky_core::level::Level::parse(include_str!(
        "../../tests/fixtures/adaptive-gameplay/ultrawide-snake.LVL"
    ))
    .unwrap();
    for (width, height) in [(320., 240.), (f64::from(573.3333_f32), 240.)] {
        let mut game = Game::shell(5, spelunky_core::RulesPreset::Classic);
        game.load_custom(&level, "observer", "");
        game.set_simulation_view_extent(width, height).unwrap();
        for _ in 0..3 {
            game.step(&spelunky_core::InputFrame::default());
        }
        let before = serde_json::to_vec(&game).unwrap();
        let drawn_before = serde_json::to_vec(game.presentation()).unwrap();
        let source_actors: Vec<_> = game
            .world
            .entities
            .iter()
            .chain(game.dispatcher.hidden_entities())
            .filter(|entity| entity.object == "oSnake")
            .collect();
        assert_eq!(source_actors.len(), 1);
        let source = source_actors[0];
        assert_eq!(source.engine_active, width != 320.);
        // Animation completion restores authoritative storage; Draw retains
        // the parked inactive instance from its earlier capture.
        assert!(game.dispatcher.hidden_entities().is_empty());
        assert_eq!(
            game.presentation()
                .dispatcher
                .hidden_entities()
                .iter()
                .any(|entity| entity.id == source.id),
            width == 320.,
            "natural far Snake must be parked in canonical frozen Draw"
        );
        for alpha in [0., 0.5, 1.] {
            let value = test_snapshot(Screen::Playing, &game, alpha, false);
            assert_eq!(
                value["simulationView"],
                serde_json::to_value(game.simulation_view).unwrap()
            );
            let rect = game.simulation_view_rect();
            assert_eq!(
                value["simulationViewRect"],
                serde_json::json!({"x":rect.x,"y":rect.y,"w":rect.w,"h":rect.h})
            );
            assert_eq!(value["actorCounts"]["authoritative"], 1);
            assert_eq!(value["actors"][0]["id"], source.id.to_string());
            assert_eq!(value["actors"][0]["x"], source.pos.x);
            assert_eq!(value["actors"][0]["previousX"], source.previous_pos.x);
            assert_eq!(value["actors"][0]["alive"], source.alive);
            assert_eq!(value["actors"][0]["engineActive"], source.engine_active);
            assert_eq!(
                value["actors"][0]["hidden"],
                game.dispatcher
                    .hidden_entities()
                    .iter()
                    .any(|entity| entity.id == source.id)
            );
            let draw = game.presentation();
            let frozen = draw
                .world
                .entities
                .iter()
                .chain(draw.dispatcher.hidden_entities())
                .find(|entity| entity.id == source.id)
                .unwrap();
            assert_eq!(value["drawActors"][0]["x"], frozen.pos.x);
            assert_eq!(value["drawActors"][0]["previousX"], frozen.previous_pos.x);
            assert_eq!(value["drawActors"][0]["frame"], frozen.animation);
            assert_eq!(
                value["drawActors"][0]["hidden"],
                draw.dispatcher
                    .hidden_entities()
                    .iter()
                    .any(|entity| entity.id == source.id)
            );
            assert_eq!(serde_json::to_vec(&game).unwrap(), before);
            assert_eq!(
                serde_json::to_vec(game.presentation()).unwrap(),
                drawn_before
            );
        }
    }
}

#[test]
fn browser_snapshot_is_read_only_and_tracks_effective_presentation() {
    let mut game = Game::tutorial(42, spelunky_core::RulesPreset::Classic);
    game.player.previous_pos = spelunky_core::Vec2::new(96., 98.);
    game.player.pos = spelunky_core::Vec2::new(100., 100.);
    game.previous_camera = spelunky_core::Vec2::new(80., 80.);
    game.camera = spelunky_core::Vec2::new(84., 82.);
    game.player.bombs = 2.0;
    game.player.ropes = 3.0;
    game.player.money = 1234;
    let hash = game.state_hash();
    let mut timing = HostTiming::with_interpolation_for_test(0.25);
    let snapshot = test_snapshot(Screen::Playing, &game, timing.alpha(), false);
    assert_eq!(snapshot["screen"], "Playing");
    assert_eq!(snapshot["seed"], "42");
    assert_eq!(snapshot["rngAlgorithm"], "gm8_lcg32_v1");
    assert_eq!(
        snapshot["simulationVersion"],
        spelunky_core::SIMULATION_VERSION
    );
    assert_eq!(snapshot["rngState"], game.rng.state_bits().to_string());
    assert_eq!(snapshot["player"]["x"], 100.);
    assert_eq!(snapshot["rendered"]["x"], 97.5);
    assert_eq!(snapshot["rendered"]["screenX"], 16.);
    assert_eq!(snapshot["rendered"]["screenY"], 18.);
    assert_eq!(snapshot["player"]["bombs"], 2.0);
    assert_eq!(snapshot["player"]["ropes"], 3.0);
    assert_eq!(snapshot["money"], 1234);
    assert_eq!(snapshot["world"]["name"], game.world.name);
    assert_eq!(snapshot["world"]["width"], game.world.width);
    assert_eq!(snapshot["world"]["height"], game.world.height);
    assert_eq!(snapshot["world"]["level"], game.world.level);
    assert_eq!(snapshot["world"]["entityCount"], game.world.entities.len());
    for (screen, name) in [
        (Screen::Settings(SettingsOrigin::Title), "Settings"),
        (Screen::Settings(SettingsOrigin::Pause), "Settings"),
        (Screen::Cheats(CheatsOrigin::Playing), "Cheats"),
        (Screen::Cheats(CheatsOrigin::Pause), "Cheats"),
    ] {
        let modal = test_snapshot(screen, &game, timing.alpha(), false);
        assert_eq!(modal["screen"], name);
    }
    assert_eq!(game.state_hash(), hash);
    timing.reset(10.);
    let paused = test_snapshot(Screen::Pause, &game, timing.alpha(), false);
    assert_eq!(paused["alpha"], 1.);
    assert_eq!(paused["rendered"]["x"], paused["player"]["x"]);
    timing.mark_history_ready();
    game.flags.insert("render_discontinuity".into());
    let teleported = test_snapshot(Screen::Playing, &game, timing.alpha(), false);
    assert_eq!(teleported["alpha"], 1.);
    assert_eq!(teleported["rendered"]["x"], teleported["player"]["x"]);
}
#[test]
fn gameplay_input_reset_retires_direction_history_without_moving_the_world() {
    let mut level = spelunky_core::level::Level::default();
    level.set_tile(4, 20, '@').unwrap();
    for x in 0..40 {
        level.set_tile(x, 21, '1').unwrap();
    }
    let mut game = Game::shell(42, spelunky_core::RulesPreset::Classic);
    game.load_custom(&level, "input-reset-history", "");
    for _ in 0..4 {
        game.step(&Default::default());
    }
    assert!(game.player.grounded);
    let mut input = InputState::default();
    input.key(KeyCode::ArrowRight, true, false);
    game.step(&input.take_tick());
    assert_eq!(game.player.vel.x, 0.0);
    assert_eq!(game.player.data.get("previous_right"), Some(&1.0));
    let before = game.clone();
    let rng = game.rng.clone().next_u64();
    reset_gameplay_input(&mut input, &mut game, false);
    assert_eq!(
        serde_json::to_value(&game.player).unwrap(),
        serde_json::to_value(&before.player).unwrap(),
        "source controller caches remain intact"
    );
    assert_eq!(
        serde_json::to_value(&game.world).unwrap(),
        serde_json::to_value(&before.world).unwrap()
    );
    assert_eq!(
        (game.tick, game.level_tick, game.camera),
        (before.tick, before.level_tick, before.camera)
    );
    assert_eq!(game.events, before.events);
    assert_eq!(game.rng.clone().next_u64(), rng);
    let resumed = input.take_tick();
    assert_eq!(
        resumed,
        spelunky_core::InputFrame::default(),
        "blocked pause/focus controls produce no queued release"
    );
    game.step(&resumed);
    assert_eq!(
        game.player.vel.x, 0.0,
        "SOURCE_HOST_RESET_DOES_NOT_INVENT_A_RESUME_RELEASE"
    );
}

#[test]
fn host_suspension_reset_discards_keyboard_state_and_elapsed_time() {
    let mut input = InputState::default();
    input.key(KeyCode::ArrowRight, true, false);
    assert!(input.take_tick().right);
    let mut timing = HostTiming::default();
    timing.reset(10.0);
    let sampled_before_resume = timing.begin_frame(50.0);
    let mut source_controller_step = SourceControllerStep {
        previous: SourceScreenActionEdges {
            start_pressed: true,
            ..Default::default()
        },
    };
    timing.reset_for_suspension(50.0, &mut input, &mut source_controller_step);
    assert_eq!(
        source_controller_step.advance(SourceScreenActionEdges::default()),
        SourceScreenActionEdges::default()
    );
    assert_eq!(timing.advance(sampled_before_resume).ticks, 0);

    let first_frame = timing.begin_frame(50.001);
    assert!((first_frame.elapsed - 0.001).abs() < 1e-9);
    assert_eq!(input.take_tick(), spelunky_core::InputFrame::default());
}

fn camera_follow_fixture() -> Game {
    use spelunky_core::{RulesPreset, Vec2, World};
    let mut game = Game::shell(7, RulesPreset::Classic);
    game.world = World::new(40, 40, Area::Mines, 1);
    game.world.set_tile_row(0..game.world.width, 30, "oBlock");
    game.player.place_at(Vec2::new(224., 248.));
    game.player.vel = Vec2::new(3., 1.);
    game.player.state = spelunky_core::PlayerState::Falling;
    game.player.sprite = "sFallLeft".into();
    game.camera = Vec2::new(32., 104.);
    game.previous_camera = game.camera;
    game
}
fn drawn_player_anchor(game: &Game, alpha: f64, atlas: &Atlas) -> [f64; 2] {
    drawn_player_anchor_in_view(game, alpha, atlas, Viewport::canonical(), false)
}
fn drawn_player_anchor_in_view(
    game: &Game,
    alpha: f64,
    atlas: &Atlas,
    viewport: Viewport,
    pixel_snap: bool,
) -> [f64; 2] {
    let player = &game.presentation().player;
    let animation = player.animation;
    let frame = atlas.sprite(&player.sprite, animation).unwrap();
    let mirrored = player.facing > 0;
    let quads = scene::game_scene_in_view(game, alpha, pixel_snap, atlas, viewport);
    let quad = quads
        .iter()
        .find(|quad| quad_matches_sprite_frame(atlas, quad.uv, &player.sprite, animation, mirrored))
        .unwrap();
    [
        f64::from(
            quad.rect[0]
                + if mirrored {
                    frame.size[0] - frame.origin[0]
                } else {
                    frame.origin[0]
                },
        ),
        f64::from(quad.rect[1] + frame.origin[1]),
    ]
}
#[test]
fn camera_follow_actual_scene_stays_continuous_across_high_refresh_ticks() {
    let atlas = Atlas::load().unwrap();
    let mut game = camera_follow_fixture();
    for _ in 0..4 {
        let previous_camera = game.camera;
        game.step(&spelunky_core::InputFrame {
            right: true,
            ..Default::default()
        });
        assert!(game.camera.x > previous_camera.x);
        assert!(game.camera.y > previous_camera.y);
        let hash = game.state_hash();
        for alpha in [0., 0.125, 0.25, 0.5, 0.875, 1.] {
            let anchor = drawn_player_anchor(&game, alpha, &atlas);
            assert!((anchor[0] - 192.).abs() < 0.0001, "{alpha}: {anchor:?}");
            assert!((anchor[1] - 144.).abs() < 0.0001, "{alpha}: {anchor:?}");
            let timing = HostTiming::with_interpolation_for_test(alpha);
            let snapshot = test_snapshot(Screen::Playing, &game, timing.alpha(), false);
            assert!((snapshot["rendered"]["screenX"].as_f64().unwrap() - anchor[0]).abs() < 0.0001);
            assert!((snapshot["rendered"]["screenY"].as_f64().unwrap() - anchor[1]).abs() < 0.0001);
            assert_eq!(
                snapshot["rendered"]["frame"],
                game.presentation().player.animation
            );
        }
        assert_eq!(game.state_hash(), hash, "presentation is read-only");
    }
}
#[test]
fn camera_follow_room_entry_and_teleport_keep_snap_controls() {
    use spelunky_core::{InputFrame, PlayerState, RulesPreset, Vec2};
    let atlas = Atlas::load().unwrap();
    let mut game = camera_follow_fixture();
    game.step(&InputFrame {
        right: true,
        ..Default::default()
    });
    assert!(game.draw_view.is_some());
    let mut room = spelunky_core::level::Level::default();
    room.set_tile(1, 1, '@').unwrap();
    game.load_custom(&room, "new-room", "");
    assert!(game.draw_view.is_none());
    assert_eq!(game.camera, game.previous_camera);
    assert_eq!(game.player.pos, game.player.previous_pos);
    let room_anchor = drawn_player_anchor(&game, 1., &atlas);
    for alpha in [0., 0.125, 0.5, 0.875] {
        assert_eq!(drawn_player_anchor(&game, alpha, &atlas), room_anchor);
    }

    let mut game = Game::shell(11, RulesPreset::Classic);
    game.world.set_tile_row(0..game.world.width, 11, "oBlock");
    game.player.place_at(Vec2::new(160., 168.));
    game.player.state = PlayerState::Standing;
    game.player.grounded = true;
    let teleporter = game.spawn("oTeleporter", game.player.pos);
    game.world.entity_mut(teleporter).unwrap().held = true;
    game.player.held = Some(teleporter);
    game.step(&InputFrame {
        attack_pressed: true,
        ..Default::default()
    });
    assert!(game.flags.contains("render_discontinuity"));
    assert!(game.player.pos.x > 160.);
    assert_eq!(game.presentation().camera, game.camera);
    let target = drawn_player_anchor(&game, 1., &atlas);
    for alpha in [0., 0.125, 0.5, 0.875] {
        assert_eq!(drawn_player_anchor(&game, alpha, &atlas), target);
    }
}
#[test]
fn browser_snapshot_preserves_source_darkness_and_cached_light_distances() {
    let mut game = Game::tutorial(42, spelunky_core::RulesPreset::Classic);
    game.world.dark = true;
    game.data.insert("darkness".into(), -0.3);
    game.data.insert("darkness_lerp".into(), 0.7);
    game.player
        .data
        .insert("dist_to_nearest_light_source".into(), 37.);
    let flare = game
        .world
        .spawn("oFlare", spelunky_core::Vec2::new(96., 96.));
    game.world
        .entity_mut(flare)
        .unwrap()
        .data
        .insert("dist_to_player".into(), 18.);
    let hash = game.state_hash();
    let snapshot = test_snapshot(Screen::Playing, &game, HostTiming::default().alpha(), false);
    assert_eq!(snapshot["world"]["dark"], true);
    assert_eq!(snapshot["darkness"], -0.3);
    assert_eq!(snapshot["darkness_lerp"], 0.7);
    assert_eq!(snapshot["player"]["dist_to_nearest_light_source"], 37.);
    assert_eq!(snapshot["flares"][0]["id"], flare);
    assert_eq!(snapshot["flares"][0]["dist_to_player"], 18.);
    assert_eq!(
        snapshot["lighting"]["final_tint_rgb"],
        serde_json::json!([76, 77, 0])
    );
    assert_eq!(snapshot["lighting"]["circles"][0]["x"], game.player.pos.x);
    assert_eq!(snapshot["lighting"]["circles"][0]["radius"], 115.2);
    assert_eq!(
        snapshot["lighting"]["red_lamp_distances"],
        serde_json::json!([null, null])
    );
    assert_eq!(game.state_hash(), hash);
    game.data.remove("darkness");
    let uninitialized = test_snapshot(Screen::Playing, &game, HostTiming::default().alpha(), false);
    assert!(uninitialized["darkness"].is_null());
}
#[test]
fn reset_keeps_current_snapshot_until_a_new_tick_at_high_refresh() {
    let atlas = Atlas::load().unwrap();
    let mut game = Game::tutorial(42, spelunky_core::RulesPreset::Classic);
    game.player.previous_pos = game.player.pos;
    game.player.pos.x += 4.;
    let hash = game.state_hash();
    let expected: Vec<_> = scene::game_scene(&game, 1., false, &atlas)
        .iter()
        .map(|quad| quad.rect)
        .collect();
    let mut timing = HostTiming::default();
    timing.reset(10.);
    for frame in 1..8 {
        let stamp = timing.begin_frame(10. + f64::from(frame) / 240.);
        assert_eq!(timing.advance(stamp).ticks, 0);
        let actual: Vec<_> = scene::game_scene(&game, timing.alpha(), false, &atlas)
            .iter()
            .map(|quad| quad.rect)
            .collect();
        assert_eq!(actual, expected, "frame {frame} rewound the player");
        assert_eq!(game.state_hash(), hash);
    }
    let stamp = timing.begin_frame(10. + 1. / 30.);
    assert_eq!(timing.advance(stamp).ticks, 1);
    game.step(&spelunky_core::InputFrame::default());
    timing.mark_history_ready();
    assert!(timing.alpha() < 0.001);
}
#[test]
fn low_saved_cap_host_clock_admits_native_interval_and_discards_pre_resume_sample() {
    for cap in [1, 2, 3] {
        let mut timing = HostTiming::default();
        timing.reset(10.);
        let interval = 1. / f64::from(cap);
        let sampled = timing.begin_frame(10. + interval);
        assert_eq!(
            timing
                .advance_with_presentation_cap(sampled, Some(cap))
                .ticks,
            spelunky_core::TICK_RATE / cap
        );
        let before_resume = timing.begin_frame(120.);
        timing.reset(120.);
        assert_eq!(
            timing
                .advance_with_presentation_cap(before_resume, Some(cap))
                .ticks,
            0
        );
        assert_eq!(timing.alpha(), 1.);
        let next = timing.begin_frame(120. + 1. / 240.);
        assert_eq!(
            timing.advance_with_presentation_cap(next, Some(cap)).ticks,
            0
        );
    }
}

#[test]
fn resuming_during_gamepad_poll_discards_pre_resume_elapsed() {
    for pause in [0.25, 5., 120.] {
        let mut timing = HostTiming::default();
        timing.reset(1.);
        let sampled_before_resume = timing.begin_frame(1. + pause);
        timing.reset(1. + pause);
        assert_eq!(timing.advance(sampled_before_resume).ticks, 0);
        assert_eq!(timing.alpha(), 1.);
        let next = timing.begin_frame(1. + pause + 1. / 240.);
        assert_eq!(timing.advance(next).ticks, 0);
        let first_tick = timing.begin_frame(1. + pause + 1. / 30.);
        assert_eq!(timing.advance(first_tick).ticks, 1);
    }
}

#[test]
fn classic_pause_resume_advances_the_already_admitted_source_tick_once() {
    let mut app = App::new_for_test(Store::fresh_for_test());
    app.game = Game::new(7, spelunky_core::RulesPreset::Classic);
    app.screen = Screen::Pause;
    app.input.sample_controller_buttons_for_test(0);
    app.input.take_source_tick_phased();
    app.input
        .sample_controller_buttons_for_test(crate::controller::Button::Start.mask());
    app.timing.reset(1.);
    let interval = 1. / f64::from(spelunky_core::TICK_RATE);
    let first = app.timing.begin_frame(1. + interval);
    assert_eq!(app.advance_ui_frame(first), UiFrame::ContinueUpdate);
    assert_eq!(app.screen, Screen::Pause);

    let source_tick_frame = app.timing.begin_frame(1. + 4. * interval);
    assert_eq!(
        app.advance_ui_frame(source_tick_frame),
        UiFrame::ResumeSourceTick
    );
    assert_eq!(app.screen, Screen::Playing);
    let timing = &mut app.timing;
    assert_eq!(timing.advance(source_tick_frame).ticks, 0);

    let resumed = timing.advance_source_resume_tick(source_tick_frame.sampled_at, None);
    assert_eq!(resumed.ticks, 1);
    assert_eq!(
        timing.alpha_sample_for_test(),
        Some(source_tick_frame.sampled_at)
    );
    assert_eq!(timing.advance(source_tick_frame).ticks, 0);

    let game = &mut app.game;
    let game_tick = game.tick;
    for _ in 0..resumed.ticks {
        game.step(&InputFrame::default());
    }
    assert_eq!(game.tick, game_tick + 1);
}

#[test]
fn source_game_over_keeps_corpse_and_world_simulating_without_automatic_return() {
    use spelunky_core::{Area, InputFrame, RulesPreset, Vec2, World};
    let mut game = Game::shell(42, RulesPreset::Classic);
    game.world = World::new(30, 20, Area::Mines, 1);
    game.world.set_tile_row(0..30, 10, "oBlock");
    game.player.pos = Vec2::new(80., 64.);
    game.player.vel = Vec2::new(3., -4.);
    game.player.health = 0.0;
    let rock = game.world.spawn("oRock", Vec2::new(200., 64.));
    game.step(&InputFrame::default());
    let lethal_tick = game.tick;
    assert_eq!(game.state, RunState::Dead);
    assert!(game.game_over.destination.is_none());
    assert_eq!(
        game.events
            .iter()
            .filter(|event| matches!(event, GameEvent::Died))
            .count(),
        1
    );
    let corpse_start = game.player.pos;
    let rock_start = game.world.entity(rock).unwrap().pos;
    for elapsed in 1..=100 {
        game.step(&InputFrame::default());
        assert_eq!(game.tick, lethal_tick + elapsed);
        assert_eq!(game.state, RunState::Dead);
        assert!(game.game_over.destination.is_none());
        assert!(
            !game
                .events
                .iter()
                .any(|event| matches!(event, GameEvent::Died))
        );
        assert!(
            !game
                .events
                .iter()
                .any(|event| matches!(event, GameEvent::Sound { name, .. } if name == "sndDie"))
        );
        if elapsed == 5 {
            assert_ne!(game.player.pos, corpse_start);
            assert_ne!(game.world.entity(rock).unwrap().pos, rock_start);
        }
    }
    let menu_tick = game.tick;
    game.step(&InputFrame::default());
    assert_eq!(
        game.tick,
        menu_tick + 1,
        "the visible menu must not freeze the room"
    );
}

#[test]
fn source_game_over_return_cannot_consume_the_same_presentation_frame_twice() {
    let mut game = Game::shell(42, spelunky_core::RulesPreset::Classic);
    game.player.health = 0.0;
    game.step(&spelunky_core::InputFrame::default());
    let tick_before_return = game.tick;
    let mut timing = HostTiming::default();
    timing.reset(1.);
    let now = 1. + 1. / 30.;
    let sampled = timing.begin_frame(now);
    for _ in 0..timing.advance(sampled).ticks {
        game.step(&spelunky_core::InputFrame::default());
    }
    assert_eq!(game.tick, tick_before_return + 1);
    // A host route resets timing; an already sampled frame cannot advance
    // the destination room a second time after that reset.
    timing.reset(now);
    for _ in 0..timing.advance(sampled).ticks {
        game.step(&spelunky_core::InputFrame::default());
    }
    assert_eq!(game.tick, tick_before_return + 1);
    assert_eq!(timing.alpha(), 1.);
}

#[test]
fn source_start_acknowledges_game_over_after_hastening_without_a_death_aggregate() {
    let mut game = Game::shell(42, spelunky_core::RulesPreset::Classic);
    let mut save = crate::storage::SaveData::default();
    game.player.health = 0.0;
    game.step(&spelunky_core::InputFrame::default());
    capture_lifetime_stats(&game, &mut save);
    assert_eq!(save.lifetime_stats.level_deaths[0], 0);
    assert_eq!(game.lifetime_stats.level_deaths[0], 0);
    let mut input = spelunky_core::InputFrame::default();
    let mut pending = true;
    apply_cinematic_start(&mut input, &mut pending);
    game.step(&input);
    assert!(game.game_over.destination.is_none());
    assert_eq!(game.lifetime_stats.level_deaths[0], 0);
    game.step(&spelunky_core::InputFrame::default());
    game.step(&input);
    assert_eq!(
        game.game_over.destination,
        Some(spelunky_core::progression::GameOverDestination::Scores)
    );
    assert_eq!(game.lifetime_stats.level_deaths[0], 1);
    assert!(capture_lifetime_stats(&game, &mut save));
    let reopened = crate::storage::SaveData::from_json(&save.to_json().unwrap()).unwrap();
    assert_eq!(reopened.lifetime_stats.level_deaths[0], 1);
    game.step(&input);
    assert_eq!(game.lifetime_stats.level_deaths[0], 1);
}

#[test]
fn source_game_over_start_uses_escape_without_inventing_an_enter_attack() {
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    game.state = RunState::Dead;
    let controls = cinematic_controls(&game).unwrap();
    assert!(controls.accepts_start(KeyCode::Escape));
    assert!(!controls.accepts_start(KeyCode::Enter));
    assert!(!controls.accepts_start(KeyCode::KeyP));
    assert!(CinematicControls::EnterOrEscape.accepts_start(KeyCode::Enter));
    let mut input = spelunky_core::InputFrame::default();
    let mut pending = controls.accepts_start(KeyCode::Escape);
    apply_cinematic_start(&mut input, &mut pending);
    assert!(input.start_pressed);
    assert!(!input.attack_pressed);
    assert!(!pending);
}

#[test]
fn source_transition_cinematic_does_not_accept_enter_as_start() {
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    game.state = RunState::Ending;
    game.ending = Some(spelunky_core::ending::EndingState::new(
        &game,
        spelunky_core::ending::EndingKind::Campaign,
        spelunky_core::ending::EndingStage::Transition,
    ));

    let controls = cinematic_controls(&game).unwrap();
    assert!(!controls.accepts_start(KeyCode::Enter));
    assert!(controls.accepts_start(KeyCode::Escape));

    game.ending.as_mut().unwrap().stage = spelunky_core::ending::EndingStage::Summary;
    assert!(
        cinematic_controls(&game)
            .unwrap()
            .accepts_start(KeyCode::Enter)
    );
}

#[test]
fn host_pause_routes_wait_for_the_title_player_instance() {
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    game.flags.insert("first_time".into());
    game.flags.insert("title_start:0".into());
    game.load_hub(spelunky_core::hub::HubKind::Title);
    for _ in 0..270 {
        game.step(&spelunky_core::InputFrame::default());
    }

    let opening = game
        .opening
        .as_ref()
        .expect("title dummy is still entering");
    assert!(opening.can_pause);
    assert!(!opening.player_present);
    let bindings = std::collections::BTreeMap::from([("pause".into(), "Escape".into())]);
    assert!(!source_keyboard_pause_requested(
        &game,
        KeyCode::Escape,
        &bindings
    ));
    assert!(!source_controller_pause_requested(&game, UiButton::Pause));

    for _ in 0..150 {
        if game.opening.is_none() {
            break;
        }
        game.step(&spelunky_core::InputFrame::default());
    }
    assert!(game.opening.is_none());
    assert_eq!(game.player.data.get("active"), Some(&1.));
    assert!(source_keyboard_pause_requested(
        &game,
        KeyCode::Escape,
        &bindings
    ));
    assert!(source_controller_pause_requested(&game, UiButton::Pause));
}

#[test]
fn gameplay_bomb_and_rope_edges_take_priority_over_escape_before_a_host_tick() {
    let bindings = std::collections::BTreeMap::from([("pause".into(), "Escape".into())]);

    for (action_key, action_name) in [(KeyCode::KeyA, "bomb"), (KeyCode::KeyS, "rope")] {
        for keys in [[action_key, KeyCode::Escape], [KeyCode::Escape, action_key]] {
            // Isolate the source inventory action from generated ceiling
            // geometry that can legitimately reject a rope throw.
            let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
            game.world = spelunky_core::World::new(40, 24, Area::Mines, 1);
            game.world.name = "priority_fixture".into();
            game.flags.insert("custom_level".into());
            game.player.place_at(spelunky_core::Vec2::new(160.0, 160.0));
            game.player.vel = spelunky_core::Vec2::default();
            game.player.data.insert("active".into(), 1.0);
            let mut input = InputState::default();
            let mut pause = PauseInput::default();

            // Model two Winit key-down events arriving before update's
            // first fixed tick. InputState retains the action edge while
            // App.key queues Escape for priority resolution on that tick.
            for key in keys {
                input.key(key, true, false);
                pause.request_start(source_keyboard_pause_requested(&game, key, &bindings));
            }

            let (frame, requested) = pause.playing_tick(&mut input);
            let mut screen = Screen::Playing;
            if requested {
                screen = Screen::Pause;
            } else {
                game.step(&frame);
            }

            assert_eq!(screen, Screen::Playing, "{action_name} must beat Escape");
            match action_name {
                "bomb" => {
                    assert!(frame.bomb_pressed);
                    assert_eq!(
                        game.player.bombs, 3.0,
                        "the source bomb action must execute on the unpaused gameplay tick"
                    );
                    assert!(
                        game.world
                            .entities
                            .iter()
                            .any(|entity| { entity.alive && entity.object == "oBomb" })
                    );
                }
                "rope" => {
                    assert!(frame.rope_pressed);
                    assert_eq!(game.player.ropes, 3.0);
                }
                _ => unreachable!(),
            }
            assert!(
                !pause.playing_tick(&mut input).1,
                "the Start edge is consumed with the tick"
            );
        }
    }
}

#[test]
fn controller_start_uses_previous_source_tick_edges_for_priority() {
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    game.player.health = 0.0;
    for (button, expected) in [
        (
            crate::controller::Button::LeftTrigger,
            SourcePausedControl::Blocked,
        ),
        (
            crate::controller::Button::RightTrigger,
            SourcePausedControl::Quit,
        ),
    ] {
        let mut input = InputState::default();
        input.sample_controller_buttons_for_test(0);
        input.take_source_tick_phased();
        let mut source_step = SourceControllerStep::default();
        input.sample_controller_buttons_for_test(
            crate::controller::Button::Start.mask() | button.mask(),
        );

        let (_, _, sampled) = input.take_source_tick_phased();
        assert!(sampled.start_pressed);
        assert_eq!(
            sampled.bomb_pressed,
            button == crate::controller::Button::LeftTrigger
        );
        assert_eq!(
            sampled.rope_pressed,
            button == crate::controller::Button::RightTrigger
        );
        let before_start_is_visible = source_step.advance(sampled);
        assert_eq!(before_start_is_visible, SourceScreenActionEdges::default());

        // The just-sampled fixed-tick edges become visible together at
        // the next source Begin Step, preserving Bomb/Rope priority.
        let (_, _, sampled) = input.take_source_tick_phased();
        let visible = source_step.advance(sampled);
        assert!(visible.start_pressed);
        assert_eq!(
            visible.bomb_pressed,
            button == crate::controller::Button::LeftTrigger
        );
        assert_eq!(
            visible.rope_pressed,
            button == crate::controller::Button::RightTrigger
        );
        assert!(!pause_requested(visible));
        assert_eq!(source_paused_control(&game, visible), Some(expected));
    }
}

#[test]
fn source_controller_screen_edges_wait_one_tick_while_keyboard_is_immediate() {
    let mut input = InputState::default();
    input.sample_controller_buttons_for_test(0);
    input.take_source_tick_phased();
    input.sample_controller_buttons_for_test(crate::controller::Button::LeftTrigger.mask());
    input.key(KeyCode::KeyA, true, false);

    let mut source_step = SourceControllerStep::default();
    let (_, keyboard, sampled) = input.take_source_tick_phased();
    let first = source_step.advance(sampled);
    assert_eq!(first, SourceScreenActionEdges::default());
    assert_eq!(
        screen_controls(keyboard, first, false),
        SourceScreenActionEdges {
            bomb_pressed: true,
            ..Default::default()
        }
    );

    let (_, keyboard, sampled) = input.take_source_tick_phased();
    assert_eq!(keyboard, SourceScreenActionEdges::default());
    let after_gamepad_step = source_step.advance(sampled);
    assert!(after_gamepad_step.bomb_pressed);
}

#[test]
fn source_controller_pause_priority_is_stable_at_60_and_240_hz() {
    let mut outcomes = Vec::new();
    for rate in [60, 240] {
        let mut clock = crate::timing::FixedClock::new();
        let mut input = InputState::default();
        input.sample_controller_buttons_for_test(0);
        input.take_source_tick_phased();
        input.sample_controller_buttons_for_test(crate::controller::Button::Start.mask());
        let mut source_step = SourceControllerStep::default();
        let mut tick_outcomes = Vec::new();

        for _ in 0..rate {
            for _ in 0..clock.advance(1. / f64::from(rate)).ticks {
                let (_, _, sampled) = input.take_source_tick_phased();
                let visible = source_step.advance(sampled);
                let pauses = pause_requested(visible);
                tick_outcomes.push((pauses, visible.start_pressed, visible.bomb_pressed));
                if pauses {
                    break;
                }
            }
            if tick_outcomes.len() == 2 {
                break;
            }
        }

        assert_eq!(
            tick_outcomes,
            [(false, false, false), (true, true, false)],
            "source controls must not depend on {rate} Hz presentation sampling"
        );
        outcomes.push(tick_outcomes);
    }
    assert_eq!(outcomes[0], outcomes[1]);
}

#[test]
fn paused_controller_start_bomb_and_rope_follow_source_tick_order() {
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    game.player.health = 0.0;
    for (button, expected) in [
        (None, SourcePausedControl::Resume),
        (
            Some(crate::controller::Button::LeftTrigger),
            SourcePausedControl::Blocked,
        ),
        (
            Some(crate::controller::Button::RightTrigger),
            SourcePausedControl::Quit,
        ),
    ] {
        let mut input = InputState::default();
        input.sample_controller_buttons_for_test(0);
        input.take_source_tick_phased();
        let mut source_step = SourceControllerStep::default();
        let held = crate::controller::Button::Start.mask()
            | button.map_or(0, crate::controller::Button::mask);
        input.sample_controller_buttons_for_test(held);

        let (_, _, sampled) = input.take_source_tick_phased();
        let before_controller_step = source_step.advance(sampled);
        assert_eq!(before_controller_step, SourceScreenActionEdges::default());
        assert_eq!(source_paused_control(&game, before_controller_step), None);

        let (_, _, sampled) = input.take_source_tick_phased();
        let visible = source_step.advance(sampled);
        assert!(visible.start_pressed);
        assert_eq!(source_paused_control(&game, visible), Some(expected));
    }
}

#[test]
fn credits_keyboard_skip_stays_distinct_from_generic_controller_start() {
    let mut app = App::new_for_test(Store::fresh_for_test());
    app.game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    app.game.state = RunState::Ending;
    app.game.ending = Some(spelunky_core::ending::EndingState::new(
        &app.game,
        EndingKind::Campaign,
        EndingStage::Credits,
    ));
    for key in [KeyCode::Enter, KeyCode::Escape, KeyCode::KeyP] {
        app.key(key, None, None);
        assert_eq!(
            std::mem::take(&mut app.cinematic_action),
            key != KeyCode::KeyP
        );
        let mut input = spelunky_core::InputFrame {
            start_pressed: true,
            ..Default::default()
        };
        apply_credits_keyboard_skip(&mut input, &mut app.credits_keyboard_skip);
        assert!(
            input.start_pressed,
            "controller Start remains a separate edge"
        );
        assert_eq!(input.credits_keyboard_skip_pressed, key != KeyCode::KeyP);
        assert!(!app.credits_keyboard_skip);
    }
}

#[test]
fn tutorial_manual_return_uses_its_authored_title_door_and_resets_run_inventory() {
    let mut game = Game::tutorial(42, spelunky_core::RulesPreset::Classic);
    spelunky_core::characters::apply(&mut game, spelunky_core::characters::Character::TunnelMan);
    game.flags.insert("unlock_tunnel_man".into());
    game.player.health = 1.0;
    game.player.bombs = 7.0;
    game.player.ropes = 8.0;
    game.player.money = 42_000;
    game.player.equipment.insert("Jetpack".into());
    for _ in 0..5 {
        game.step(&spelunky_core::InputFrame::default());
    }
    game.step(&spelunky_core::InputFrame {
        up: true,
        ..Default::default()
    });
    for _ in 0..100 {
        game.step(&spelunky_core::InputFrame::default());
        if game.state == RunState::Transition {
            break;
        }
    }
    assert!(game.flags.contains("hub_destination:title"));
    game.load_hub(spelunky_core::hub::HubKind::Title);
    assert_eq!(game.player.pos, spelunky_core::Vec2::new(344., 184.));
    assert_eq!(
        (game.player.health, game.player.bombs, game.player.ropes),
        (2.0, 0.0, 0.0)
    );
    assert_eq!(game.player.money, 0);
    assert!(game.player.equipment.is_empty());
    assert!(game.flags.contains("unlock_tunnel_man"));
    assert_eq!(
        spelunky_core::characters::selected(&game),
        spelunky_core::characters::Character::TunnelMan
    );
    assert_eq!(game.state, RunState::Playing);
}

#[test]
fn onboarding_is_hydrated_without_overriding_explicit_campaign_or_tutorial_choices() {
    let mut save = crate::storage::SaveData::default();
    for tutorial in [false, true] {
        let mut game = if tutorial {
            Game::tutorial(42, save.settings.rules)
        } else {
            Game::new(42, save.settings.rules)
        };
        hydrate_run(&mut game, &save);
        assert_eq!(game.flags.contains("tutorial"), tutorial);
        assert!(game.flags.contains("first_time"));
        consume_onboarding(&mut game, &mut save);
        assert!(
            save.first_time,
            "an explicit start does not consume firstTime"
        );
        game.flags.remove("first_time");
        game.flags.insert("onboarding_consumed".into());
        consume_onboarding(&mut game, &mut save);
        assert!(!save.first_time);
        assert!(!game.flags.contains("onboarding_consumed"));
        save.first_time = true;
    }
    let mut completed = Game::tutorial(42, save.settings.rules);
    hydrate_run(&mut completed, &save);
    completed
        .player
        .place_at(spelunky_core::Vec2::new(56., 248.));
    for _ in 0..5 {
        completed.step(&spelunky_core::InputFrame::default());
    }
    completed.step(&spelunky_core::InputFrame {
        up: true,
        ..Default::default()
    });
    for _ in 0..100 {
        completed.step(&spelunky_core::InputFrame::default());
        if completed.world.name == "rTransition1" {
            break;
        }
    }
    assert_eq!(completed.world.name, "rTransition1");
    consume_onboarding(&mut completed, &mut save);
    assert!(!save.first_time);
    assert!(!completed.flags.contains("first_time"));
    let mut next = Game::new(43, save.settings.rules);
    hydrate_run(&mut next, &save);
    assert!(!next.flags.contains("first_time"));
}
#[test]
fn custom_file_links_select_the_return_entrance_without_rewriting_documents() {
    let mut level = spelunky_core::level::Level::default();
    level.set_tile(1, 1, '@').unwrap();
    level.set_tile(15, 10, '@').unwrap();
    level.exit_targets = vec!["elsewhere".into(), "previous".into()];
    let original = level.clone();
    let mut game = Game::new(42, spelunky_core::RulesPreset::Classic);
    load_custom(&mut game, &level, "next.lvl", "previous");
    assert_eq!(game.player.pos, spelunky_core::Vec2::new(264., 184.));
    assert_eq!(game.player.previous_pos, game.player.pos);
    assert_eq!(game.previous_camera, game.camera);
    assert_eq!(game.world.name, "next");
    assert_eq!(level, original);
}

#[test]
fn custom_return_entrance_matches_classic_case_sensitive_source_name() {
    let first = spelunky_core::level::Level::default();
    let mut next = spelunky_core::level::Level::default();
    next.set_tile(1, 1, '@').unwrap();
    next.set_tile(15, 10, '@').unwrap();
    next.exit_targets = vec!["room".into(), "ROOM".into()];
    let levels = std::collections::BTreeMap::from([("next".into(), next.to_text())]);

    let mut game = Game::new(42, spelunky_core::RulesPreset::Classic);
    // Classic's selector uppercases the selected filename before loading.
    load_custom_catalog(&mut game, &first, "room", "");
    game.flags.insert("custom_level:NEXT".into());

    assert_eq!(
        custom_exit(&mut game, &levels, false),
        CustomExit::Continued
    );
    assert_eq!(game.world.name, "next");
    assert_eq!(
        game.player.pos,
        spelunky_core::Vec2::new(264.0, 184.0),
        "Classic matches the uppercase source level name to the second entrance"
    );
}

#[test]
fn mixed_case_selector_names_use_the_classic_uppercase_source_name() {
    let mut level = spelunky_core::level::Level::default();
    level.set_tile(1, 1, '@').unwrap();
    level.set_tile(15, 10, '@').unwrap();
    level.exit_targets = vec!["elsewhere".into(), "NEXT".into()];
    let mut game = Game::new(42, spelunky_core::RulesPreset::Classic);
    load_custom_catalog(&mut game, &level, "Next", "NEXT");
    assert_eq!(game.world.name, "next");
    assert_eq!(game.player.pos, spelunky_core::Vec2::new(264., 184.));
    assert_eq!(level.exit_targets[1], "NEXT");
    let mut double_extension = spelunky_core::level::Level::default();
    double_extension.author = "DOUBLE EXTENSION".into();
    let levels = std::collections::BTreeMap::from([
        ("Next".into(), level.to_text()),
        ("next.lvl".into(), double_extension.to_text()),
    ]);
    assert_eq!(
        custom_level_source(&levels, "next"),
        Some(levels["Next"].as_str())
    );
    assert_eq!(
        spelunky_core::level::Level::parse(custom_level_source(&levels, "NEXT.LVL").unwrap())
            .unwrap()
            .author,
        "DOUBLE EXTENSION"
    );
    assert!(custom_level_source(&levels, "C:\\levels\\Next.LVL").is_none());
    assert!(custom_level_source(&levels, "missing.lvl").is_none());
}

#[test]
fn authored_lvl_suffix_loads_the_double_extension_custom_file() {
    let mut ordinary = spelunky_core::level::Level::default();
    ordinary.author = "ORDINARY".into();
    let mut double_extension = spelunky_core::level::Level::default();
    double_extension.author = "DOUBLE EXTENSION".into();
    let levels = std::collections::BTreeMap::from([
        ("room".into(), ordinary.to_text()),
        ("room.lvl".into(), double_extension.to_text()),
    ]);
    let mut game = Game::new(42, spelunky_core::RulesPreset::Classic);
    load_custom_catalog(
        &mut game,
        &spelunky_core::level::Level::default(),
        "start",
        "",
    );
    game.flags.insert("custom_level:ROOM.LVL".into());

    assert_eq!(
        custom_exit(&mut game, &levels, false),
        CustomExit::Continued
    );
    assert_eq!(game.world.name, "room.lvl");
    assert_eq!(
        custom_level_source(&levels, &game.world.name)
            .and_then(|text| spelunky_core::level::Level::parse(text).ok())
            .map(|level| level.author),
        Some("DOUBLE EXTENSION".into())
    );
}

#[test]
fn double_extension_custom_start_selects_the_authored_return_entrance() {
    let mut linked = spelunky_core::level::Level::default();
    linked.set_tile(1, 1, '@').unwrap();
    linked.set_tile(15, 10, '@').unwrap();
    linked.exit_targets = vec!["OTHER".into(), "ROOM.LVL".into()];
    let levels = std::collections::BTreeMap::from([("next".into(), linked.to_text())]);

    let mut game = Game::new(42, spelunky_core::RulesPreset::Classic);
    load_custom_catalog(
        &mut game,
        &spelunky_core::level::Level::default(),
        "room.lvl",
        "",
    );
    game.flags.insert("custom_level:NEXT".into());

    assert_eq!(
        game.flags
            .iter()
            .find_map(|flag| flag.strip_prefix("custom_previous_level:")),
        Some("ROOM.LVL")
    );
    assert_eq!(
        custom_exit(&mut game, &levels, false),
        CustomExit::Continued
    );
    assert_eq!(game.world.name, "next");
    assert_eq!(
        game.player.pos,
        spelunky_core::Vec2::new(264.0, 184.0),
        "the double-extension selector name must match the authored return entrance"
    );
}

#[test]
fn editing_double_extension_selector_entry_keeps_its_file_name_on_save() {
    let mut editor = EditorUi::new();
    editor
        .load_catalog_key(
            "room.lvl",
            &spelunky_core::level::Level::default().to_text(),
        )
        .unwrap();
    assert_eq!(editor.level_name(), "room.lvl.lvl");
    let EditorCommand::Save { name, .. } = editor.key(KeyCode::KeyS, None, true) else {
        panic!("Ctrl+S should save the selected level");
    };
    assert_eq!(name, "room.lvl.lvl");
    assert_eq!(level_name(&name), "room.lvl");
}
#[test]
fn linked_custom_exit_retains_filename_through_the_authored_transition_room() {
    use spelunky_core::{InputFrame, RulesPreset, Vec2, World};
    let mut next = spelunky_core::level::Level::default();
    next.set_tile(1, 1, '@').unwrap();
    next.set_tile(15, 10, '@').unwrap();
    next.exit_targets = vec!["elsewhere".into(), "PREVIOUS".into()];
    let levels = std::collections::BTreeMap::from([("Next".into(), next.to_text())]);
    let mut game = Game::shell(7, RulesPreset::Classic);
    game.world = World::new(40, 20, Area::Mines, 2);
    game.world.name = "previous".into();
    game.flags.insert("custom".into());
    game.set_custom_previous_level("PREVIOUS");
    game.world.set_tile_row(0..game.world.width, 4, "oBrick");
    let exit = game.world.spawn("oExit", Vec2::new(128., 48.));
    game.world
        .entity_mut(exit)
        .unwrap()
        .text
        .insert("leadsTo".into(), "NEXT".into());
    game.player.place_at(Vec2::new(136., 56.));
    game.player.grounded = true;
    game.step(&InputFrame {
        up: true,
        ..Default::default()
    });
    for _ in 0..1_000 {
        if game.state == RunState::Transition {
            assert!(game.world.name.starts_with("rTransition"));
            assert_eq!(game.ending.as_ref().unwrap().completed_name, "previous");
            assert_eq!(
                custom_exit(&mut game, &levels, false),
                CustomExit::Continued
            );
            assert_eq!(game.world.name, "next");
            assert_eq!(game.player.pos, Vec2::new(264., 184.));
            assert!(!game.player.is_exiting());
            let spawn_x = game.player.pos.x;
            for _ in 0..3 {
                game.step(&InputFrame {
                    right: true,
                    ..Default::default()
                });
            }
            assert!(
                game.player.pos.x > spawn_x,
                "Linked-room arrival must restore player movement"
            );
            return;
        }
        game.step(&InputFrame {
            attack_pressed: true,
            ..Default::default()
        });
    }
    panic!("The linked adventure never completed its authored transition");
}
#[test]
fn custom_and_editor_starts_preserve_the_unlocked_character_selection() {
    for (flag, unlock, expected) in [
        (
            "character_damsel",
            "unlock_damsel",
            spelunky_core::characters::Character::Damsel,
        ),
        (
            "character_tunnelman",
            "unlock_tunnel_man",
            spelunky_core::characters::Character::TunnelMan,
        ),
    ] {
        let mut save = crate::storage::SaveData::default();
        save.unlocks.extend([flag.into(), unlock.into()]);
        let mut level = spelunky_core::level::Level::default();
        level.starting_life = 7;
        level.starting_bombs = 8;
        level.starting_ropes = 9;
        let mut game = Game::new(42, save.settings.rules);
        hydrate_run(&mut game, &save);
        load_custom(&mut game, &level, "custom.lvl", "");
        assert_eq!(spelunky_core::characters::selected(&game), expected);
        assert_eq!(
            (game.player.health, game.player.bombs, game.player.ropes),
            (7.0, 8.0, 9.0)
        );
    }
    let mut save = crate::storage::SaveData::default();
    save.unlocks.insert("character_tunnelman".into());
    let mut game = Game::new(42, save.settings.rules);
    hydrate_run(&mut game, &save);
    assert_eq!(
        spelunky_core::characters::selected(&game),
        spelunky_core::characters::Character::TunnelMan
    );
}
#[test]
fn destination_music_resets_before_first_step_then_preserves_tick_frequency() {
    let mut game = Game::legacy(42, spelunky_core::RulesPreset::Classic);
    game.set_source_music_frequency("musCave", 34_100);
    game.source_music.take_commands();
    game.next_level();
    assert_eq!(game.world.level, 2);
    assert_eq!(game.level_tick, 0);
    assert_eq!(
        game.source_music.take_commands(),
        source_music_start_and_rate("musCave")
    );

    game.flags.insert("music_fade".into());
    for hz in [44_000, 43_900] {
        game.step(&Default::default());
        assert_eq!(
            game.source_music.take_commands(),
            [SourceMusicCommand::Frequency {
                name: "musCave".into(),
                hz,
            }]
        );
    }
    assert_eq!(game.source_music.frequency("musCave"), 43_900);
}

#[test]
fn room_entry_skips_frequency_reset_for_inactive_boss_title_and_live_exit() {
    let mut boss = Game::legacy(42, spelunky_core::RulesPreset::Classic);
    boss.set_source_music_frequency("musBoss", 34_100);
    boss.source_music.take_commands();
    boss.data.insert("next_level".into(), 16.0);
    boss.next_level();
    assert_eq!(boss.level_tick, 0);
    assert_eq!(boss.player.data["active"], 0.0);
    assert!(boss.source_music.take_commands().is_empty());
    assert_eq!(boss.source_music.frequency("musBoss"), 34_100);

    let mut game = Game::legacy(42, spelunky_core::RulesPreset::Classic);
    game.source_music.take_commands();
    game.load_hub(spelunky_core::hub::HubKind::Title);
    assert_eq!(
        game.source_music.take_commands(),
        [source_play("musTitle", true, true)]
    );

    let mut game = Game::legacy_shell(42, spelunky_core::RulesPreset::Classic);
    spelunky_core::opening::begin_title(&mut game, 0);
    assert!(game.source_music.take_commands().is_empty());

    let mut game = Game::legacy(42, spelunky_core::RulesPreset::Classic);
    game.set_source_music_frequency("musCave", 34_100);
    game.source_music.take_commands();
    spelunky_core::ending::begin_exit(&mut game, spelunky_core::ending::EndingKind::Transition);
    assert!(game.is_level(), "Exit remains in the level room");
    assert!(game.source_music.take_commands().is_empty());
    game.step(&Default::default());
    assert_eq!(game.source_music.frequency("musCave"), 34_100);
    assert!(
        !game
            .source_music
            .take_commands()
            .iter()
            .any(|command| matches!(command, SourceMusicCommand::Frequency { .. }))
    );
}

#[test]
fn custom_music_tracks_are_independent_from_campaign_area_rules() {
    for (code, track) in [
        ("CAVE", "musCave"),
        ("LUSH", "musLush"),
        ("ICE", "musIce"),
        ("TEMPLE", "musTemple"),
        ("BOSS", "musBoss"),
        ("JUNGLE", "musCave"),
        ("unknown", "musCave"),
    ] {
        let mut level = spelunky_core::level::Level::default();
        level.music = code.into();
        let mut game = Game::shell(42, spelunky_core::RulesPreset::Classic);
        load_custom(&mut game, &level, "music.lvl", "");
        assert_eq!(
            game.world.area,
            Area::Mines,
            "{code} must not change gameplay rules"
        );
        assert_eq!(
            game.source_music.take_commands(),
            source_music_start_and_rate(track),
            "custom music code {code}"
        );
        game.player.health = 0.0;
        game.step(&Default::default());
        assert_eq!(game.state, RunState::Dead);
        assert_eq!(
            game.source_music.take_commands(),
            [SourceMusicCommand::StopAll]
        );
    }
}

#[test]
fn natural_custom_summary_requests_victory_once() {
    let mut game = Game::shell(42, spelunky_core::RulesPreset::Classic);
    spelunky_core::ending::begin_custom(&mut game);
    assert!(game.source_music.take_commands().is_empty());
    for _ in 0..49 {
        game.step(&spelunky_core::InputFrame::default());
        assert!(game.source_music.take_commands().is_empty());
    }
    game.step(&Default::default());
    assert_eq!(
        game.source_music.take_commands(),
        [source_play("musVictory", false, true)]
    );
    for _ in 0..100 {
        game.step(&spelunky_core::InputFrame::default());
        assert!(game.source_music.take_commands().is_empty());
    }
}

#[test]
fn boss_music_waits_for_the_natural_intro_unlock() {
    let mut game = Game::new(42, spelunky_core::RulesPreset::Classic);
    while game.world.level < 16 {
        game.source_music.take_commands();
        game.next_level();
    }
    assert!(game.source_music.take_commands().is_empty());
    for _ in 0..600 {
        game.step(&spelunky_core::InputFrame::default());
        let commands = game.source_music.take_commands();
        if game.player.data.get("active") == Some(&1.0) {
            assert_eq!(commands, [source_play("musBoss", true, true)]);
            return;
        }
        assert!(commands.is_empty());
    }
    panic!("Olmec intro never restored player control and boss music");
}

#[test]
fn source_opening_and_hub_music_follow_room_alarms() {
    use spelunky_core::{InputFrame, RulesPreset, hub::HubKind, opening};
    let mut game = Game::shell(42, RulesPreset::Classic);
    opening::begin_intro(&mut game);
    assert!(game.source_music.take_commands().is_empty());
    game.flags.insert("title_start:0".into());
    game.load_hub(HubKind::Title);
    assert!(game.source_music.take_commands().is_empty());
    for _ in 0..266 {
        game.step(&InputFrame::default());
        assert!(game.source_music.take_commands().is_empty());
    }
    game.step(&InputFrame::default());
    assert_eq!(
        game.source_music.take_commands(),
        [source_play("musTitle", false, false)]
    );
    game.load_hub(HubKind::Scores);
    assert!(game.source_music.take_commands().is_empty());
    for kind in [HubKind::Sun, HubKind::Moon, HubKind::Stars] {
        game.load_hub(kind);
        assert!(game.source_music.take_commands().is_empty());
        for _ in 0..99 {
            game.step(&InputFrame::default());
            assert!(game.source_music.take_commands().is_empty());
        }
        game.step(&InputFrame::default());
        assert_eq!(
            game.source_music.take_commands(),
            source_music_start_and_rate("musBoss")
        );
    }
}

#[test]
fn linked_custom_rooms_keep_run_resources_instead_of_reapplying_start_headers() {
    let mut first = spelunky_core::level::Level::default();
    first.starting_life = 8;
    first.starting_bombs = 9;
    first.starting_ropes = 10;
    let mut second = spelunky_core::level::Level::default();
    second.set_tile(1, 1, '@').unwrap();
    second.set_tile(15, 10, '@').unwrap();
    second.exit_targets = vec!["elsewhere.lvl".into(), "FIRST".into()];
    second.starting_life = 99;
    second.starting_bombs = 99;
    second.starting_ropes = 99;
    let original = second.clone();
    let mut game = Game::new(42, spelunky_core::RulesPreset::Classic);
    load_custom(&mut game, &first, "first.lvl", "");
    game.player.health = 3.0;
    game.player.bombs = 2.0;
    game.player.ropes = 1.0;
    game.player.money = 12_345;
    game.player.equipment.insert("cape".into());
    let gun = game.world.spawn("oPistol", game.player.pos);
    let entity = game.world.entity_mut(gun).unwrap();
    entity.held = true;
    entity.data.insert("ammo".into(), 3.);
    game.player.held = Some(gun);
    game.flags.insert("carry:oPistol".into());
    continue_custom(&mut game, &second, "second.lvl", "FIRST");
    assert_eq!(game.player.pos, spelunky_core::Vec2::new(264., 184.));
    assert_eq!(
        (game.player.health, game.player.bombs, game.player.ropes),
        (3.0, 2.0, 1.0)
    );
    assert_eq!(game.player.money, 12_345);
    assert!(game.player.equipment.contains("cape"));
    let gun = game.world.entity(game.player.held.unwrap()).unwrap();
    assert_eq!(gun.object, "oPistol");
    assert!(
        !gun.data.contains_key("ammo"),
        "Source recreates a fresh unlimited-ammo pistol by type"
    );
    assert_eq!(gun.value("cost"), 0.);
    assert_eq!(gun.value("new"), 0.);
    assert!(gun.held);
    assert_eq!(gun.previous_pos, gun.pos);
    assert_eq!(second, original);
    continue_custom(&mut game, &first, "first.lvl", "second.lvl");
    assert_eq!(
        (game.player.health, game.player.bombs, game.player.ropes),
        (3.0, 2.0, 1.0)
    );
    assert_eq!(game.player.money, 12_345);
}
#[test]
fn editor_playtest_uses_document_name_and_source_spawn_offset() {
    let mut editor = EditorUi::new();
    // The source editor starts blank. Author the entrance whose offset
    // this test verifies rather than relying on the old seeded template.
    let mut authored = spelunky_core::level::Level::default();
    authored.set_tile(2, 30, '@').unwrap();
    let mut lines: Vec<String> = authored.to_text().lines().map(str::to_owned).collect();
    lines[34] = "0.75".into();
    lines[35] = "12.9".into();
    lines[36] = "1000.25".into();
    editor.load("custom.lvl", &lines.join("\n")).unwrap();
    let EditorCommand::Play(test) = editor.key(KeyCode::F5, None, false) else {
        panic!("F5 must play the current document");
    };
    let mut game = Game::new(42, spelunky_core::RulesPreset::Classic);
    let name = runtime_level_name(editor.level_name());
    game.load_custom_editor_test(
        &test.level,
        &name,
        &runtime_level_name(""),
        test.starting_inventory,
    );
    assert_eq!(game.world.name, "custom");
    assert_eq!(game.player.pos, spelunky_core::Vec2::new(56., 504.));
    assert_eq!(
        (game.player.health, game.player.bombs, game.player.ropes),
        (0.75, 12.9, 1000.25),
        "editor test play uses source real(raw inventory)"
    );
    assert_eq!(game.player.previous_pos, game.player.pos);
    assert_eq!(game.previous_camera, game.camera);
}

#[test]
fn editor_retest_uses_classic_previous_level_until_a_new_editor_session() {
    use super::{App, EditorCommand, Screen};
    use crate::storage::Store;
    use spelunky_core::{RunState, Vec2, level::Level};
    use winit::keyboard::KeyCode;

    fn test_level(app: &mut App) {
        let command = app.editor.key(KeyCode::F5, None, false);
        assert!(matches!(&command, EditorCommand::Play(_)));
        app.editor_command(command);
    }

    fn finish_test_exit(app: &mut App) {
        app.game.state = RunState::Transition;
        app.transition();
        assert_eq!(app.screen, Screen::Editor);
    }

    let mut level = Level::default();
    level.set_tile(1, 1, '@').unwrap();
    level.set_tile(10, 1, '@').unwrap();
    // The first entrance is the initial blank-link spawn. Classic retains
    // ROOM as prevCustomLevel after that test returns, selecting the second
    // entrance on the next playtest.
    level.exit_targets = vec![String::new(), "ROOM".into()];
    let source = level.to_text();

    let mut app = App::new_with_store(None, Store::fresh_for_test());
    app.screen = Screen::Editor;
    app.editor.load("room.lvl", &source).unwrap();

    test_level(&mut app);
    assert_eq!(app.game.player.pos, Vec2::new(40.0, 40.0));
    finish_test_exit(&mut app);
    assert_eq!(app.editor_test_previous_level, "ROOM");

    test_level(&mut app);
    assert_eq!(app.game.player.pos, Vec2::new(184.0, 40.0));
    finish_test_exit(&mut app);
    assert_eq!(app.editor_test_previous_level, "ROOM");

    // Acknowledging death clears Classic's global before the editor room
    // is reopened, so the next F5 starts from a blank-link entrance again.
    test_level(&mut app);
    app.game.state = RunState::Transition;
    app.game.game_over.destination = Some(spelunky_core::progression::GameOverDestination::Editor);
    assert!(app.handle_room_exit());
    assert!(app.editor_test_previous_level.is_empty());
    test_level(&mut app);
    assert_eq!(app.game.player.pos, Vec2::new(40.0, 40.0));
    finish_test_exit(&mut app);

    // Opening another editor from the title resets Classic's global and
    // must not carry the prior test's linked-return destination forward.
    app.enter_fresh_editor();
    assert!(app.editor_test_previous_level.is_empty());
    app.editor.load("room.lvl", &source).unwrap();
    test_level(&mut app);
    assert_eq!(app.game.player.pos, Vec2::new(40.0, 40.0));
}

#[test]
fn editor_playtest_carries_pending_solid_destroy_water_check_into_first_step() {
    use super::{EditorCommand, EditorUi, apply_editor_water_check, runtime_level_name};
    use spelunky_core::{Game, InputFrame, RulesPreset, level::Level};
    use winit::keyboard::KeyCode;

    let mut level = Level::default();
    level.set_tile(2, 30, '@').unwrap();
    level.set_tile(4, 2, '1').unwrap();
    level.set_tile(8, 2, 'w').unwrap();

    let mut editor = EditorUi::new();
    editor.load("water-check.lvl", &level.to_text()).unwrap();
    editor.pointer(36.0, 56.0, false, true);
    editor.pointer(0.0, 0.0, false, false);
    assert!(editor.source_check_water());

    let EditorCommand::Play(test) = editor.key(KeyCode::F5, None, false) else {
        panic!("F5 must start the authored level");
    };
    assert_eq!(test.level.get_tile(4, 2), Some('0'));
    assert_eq!(test.level.get_tile(8, 2), Some('w'));
    let mut game = Game::new(42, RulesPreset::Classic);
    game.load_custom_editor_test(
        &test.level,
        &runtime_level_name(editor.level_name()),
        &runtime_level_name(""),
        test.starting_inventory,
    );
    assert!(
        game.world
            .tiles
            .iter()
            .any(|tile| tile.object == "oWaterSwim")
    );
    assert!(!game.world.fluid_dirty);

    apply_editor_water_check(&mut game, editor.source_check_water());
    assert!(game.world.fluid_dirty);
    game.step(&InputFrame::default());
    assert!(
        !game
            .world
            .tiles
            .iter()
            .any(|tile| tile.object == "oWaterSwim")
            && !game
                .world
                .entities
                .iter()
                .any(|entity| entity.alive && entity.object == "oWaterSwim"),
        "the carried checkWater request must run on the first test-play step"
    );
}
#[test]
fn editor_live_preview_rebuilds_after_f5_and_an_ordinary_authored_door_exit() {
    let mut level = spelunky_core::level::Level::default();
    level.set_tile(1, 12, '@').unwrap();
    level.set_tile(3, 12, 'X').unwrap();
    level.set_tile(8, 12, '{').unwrap();
    for x in 0..20 {
        level.set_tile(x, 13, '1').unwrap();
    }
    level.exit_targets = vec!["NONE".into(), "NONE".into()];
    let mut editor = EditorUi::new();
    editor.load("roundtrip.lvl", &level.to_text()).unwrap();
    // The source editor opens at the room origin. Erase beside the
    // anchored door in row 12, then verify the serialized anchor survives.
    editor.pointer(76.0, 136.0, false, true);
    editor.pointer(0.0, 0.0, false, false);
    let atlas = Atlas::load().unwrap();
    let mega = atlas.sprite("sMegaMouthTile", 0.0).unwrap().uv;
    let has_mega = |editor: &EditorUi| {
        let mut quads = Vec::new();
        editor.draw(&atlas, &mut quads);
        quads
            .iter()
            .any(|q| q.uv == mega && q.rect[0] < 240.0 && q.rect[1] >= 36.0)
    };
    assert!(!has_mega(&editor), "off-anchor erase removed live preview");
    let EditorCommand::Play(test) = editor.key(KeyCode::F5, None, false) else {
        panic!("F5");
    };
    assert_eq!(
        test.level.get_tile(8, 12),
        Some('{'),
        "serialized anchor was preserved"
    );
    let mut game = Game::shell(937, spelunky_core::RulesPreset::Classic);
    game.rng = editor.source_rng().clone();
    game.load_custom_editor_test(
        &test.level,
        editor.level_name(),
        "",
        test.starting_inventory,
    );
    game.flags.insert("editor_test".into());
    for _ in 0..160 {
        game.step(&spelunky_core::InputFrame {
            right: true,
            up: true,
            ..Default::default()
        });
        if game.state == RunState::Transition {
            break;
        }
    }
    assert_eq!(
        game.state,
        RunState::Transition,
        "normal movement and Up must exit authored door"
    );
    assert!(
        game.ending.is_none(),
        "editor return bypasses transition room"
    );
    assert_eq!(
        custom_exit(&mut game, &BTreeMap::new(), true),
        CustomExit::Editor
    );
    editor.set_source_rng(game.rng.clone());
    editor.return_from_playtest();
    assert!(
        has_mega(&editor),
        "source return rebuilds saved F5 document"
    );
}

#[test]
fn editor_playtest_exits_return_to_editor_before_following_or_finishing_links() {
    let level = spelunky_core::level::Level::default();
    let levels = std::collections::BTreeMap::from([("next".into(), level.to_text())]);
    for target in ["NONE", "NEXT.LVL", "missing.lvl"] {
        let mut game = Game::new(42, spelunky_core::RulesPreset::Classic);
        load_custom(&mut game, &level, "edited.lvl", "");
        game.flags.insert(format!("custom_level:{target}"));
        game.state = RunState::Transition;
        game.player.health = 2.0;
        let original = game.state_hash();
        assert_eq!(custom_exit(&mut game, &levels, true), CustomExit::Editor);
        assert_eq!(game.world.name, "edited");
        assert_eq!(game.state_hash(), original);
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn native_continuation_refreshes_created_changed_and_deleted_targets() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    std::fs::create_dir_all(root.join("sub")).unwrap();
    let mut store = Store::fresh_for_test();
    store.data.custom_levels = BTreeMap::from([
        ("imported".into(), "saved import".into()),
        ("sub/next".into(), "shadowed import".into()),
    ]);
    let mut app = App::new_for_test(store);
    let path = root.join("sub/next.lvl");
    let mut next = spelunky_core::level::Level::default();
    next.author = "created".into();
    std::fs::write(&path, next.to_text()).unwrap();
    refresh_native_custom_target(root, "sub/next", &mut app.native_levels).unwrap();
    let mut game = Game::new(42, spelunky_core::RulesPreset::Classic);
    load_custom(
        &mut game,
        &spelunky_core::level::Level::default(),
        "first.lvl",
        "",
    );
    game.flags.insert("custom_level:sub/next".into());
    assert_eq!(
        custom_exit(&mut game, app.custom_level_sources(), false),
        CustomExit::Continued
    );
    assert_eq!(game.custom_level_author.as_deref(), Some("created"));

    next.author = "changed".into();
    let changed_source = next.to_text();
    std::fs::write(&path, &changed_source).unwrap();
    refresh_native_custom_target(root, "sub/next", &mut app.native_levels).unwrap();
    game.flags.insert("custom_level:sub/next".into());
    assert_eq!(
        custom_exit(&mut game, app.custom_level_sources(), false),
        CustomExit::Continued
    );
    assert_eq!(game.custom_level_author.as_deref(), Some("changed"));

    std::fs::remove_file(path).unwrap();
    assert!(
        read_custom_level_contents(
            "sub/next",
            &app.store.data.custom_levels,
            &mut app.native_levels,
        )
        .is_err()
    );
    assert!(app.native_levels["sub/next"].blocks_selector_read());
    assert_eq!(
        app.custom_level_sources().get("sub/next"),
        Some(changed_source.as_str())
    );
    refresh_native_custom_target(root, "sub/next", &mut app.native_levels).unwrap();
    game.flags.insert("custom_level:sub/next".into());
    assert_eq!(
        custom_exit(&mut game, app.custom_level_sources(), false),
        CustomExit::Finished
    );
    refresh_native_custom_target(root, "imported", &mut app.native_levels).unwrap();
    assert_eq!(
        app.custom_level_sources().get("imported"),
        Some("saved import")
    );
    assert!(matches!(
        app.native_levels.get("sub/next"),
        Some(NativeLevel::Removed)
    ));
    temp.close().unwrap();
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn native_continuation_index_error_rejects_stale_file_but_keeps_imports() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let path = root.join("next.lvl");
    let level = spelunky_core::level::Level::default();
    std::fs::write(&path, level.to_text()).unwrap();
    let mut native = BTreeMap::new();
    refresh_native_custom_target(root, "next", &mut native).unwrap();
    let saved = BTreeMap::from([
        ("next".into(), level.to_text()),
        ("imported".into(), level.to_text()),
    ]);
    // A regular file cannot be listed as a directory, even as root.
    let invalid_directory = root.join("not-a-directory");
    std::fs::write(&invalid_directory, "").unwrap();
    assert!(refresh_native_custom_target(&invalid_directory, "next", &mut native).is_err());
    let levels = CustomLevelSources {
        saved: &saved,
        native: Some(&native),
    };
    assert!(native["next"].blocks_selector_read());
    assert_eq!(levels.get("next"), None);
    assert!(levels.get("imported").is_some());
    assert!(refresh_native_custom_target(&invalid_directory, "imported", &mut native).is_err());
    let levels = CustomLevelSources {
        saved: &saved,
        native: Some(&native),
    };
    assert!(levels.get("imported").is_some());
    let mut game = Game::new(42, spelunky_core::RulesPreset::Classic);
    load_custom(&mut game, &level, "first.lvl", "");
    game.flags.insert("custom_level:next".into());
    assert_eq!(custom_exit(&mut game, levels, false), CustomExit::Finished);
    temp.close().unwrap();
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn native_transition_does_not_use_import_when_target_lookup_fails() {
    const CHILD: &str = "SPELUNKY_TRANSITION_LOOKUP_ERROR_CHILD";
    if std::env::var_os(CHILD).is_some() {
        let level = spelunky_core::level::Level::default();
        let mut store = crate::storage::Store::fresh_for_test();
        store
            .data
            .custom_levels
            .insert("next".into(), level.to_text());
        let mut app = App::new_for_test(store);
        let mut game = Game::new(42, spelunky_core::RulesPreset::Classic);
        load_custom(&mut game, &level, "first.lvl", "");
        game.flags.insert("custom_level:next".into());
        app.game = game;
        app.transition();
        assert_eq!(app.game.state, RunState::Ending);
        assert!(app.custom_level_sources().get("next").is_some());
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    // A file cannot be read as the native levels directory, independent
    // of the test runner's permissions.
    std::fs::write(root.join("levels"), "").unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .current_dir(root)
        .env(CHILD, "1")
        .args([
            "--exact",
            "host::tests::native_transition_does_not_use_import_when_target_lookup_fails",
        ])
        .status()
        .unwrap();
    temp.close().unwrap();
    assert!(status.success());
}

#[test]
fn ordinary_custom_exit_follows_links_and_ends_missing_or_final_rooms() {
    let level = spelunky_core::level::Level::default();
    let levels = std::collections::BTreeMap::from([("Next".into(), level.to_text())]);
    let mut game = Game::new(42, spelunky_core::RulesPreset::Classic);
    load_custom(&mut game, &level, "first.lvl", "");
    game.player.health = 2.0;
    game.player.bombs = 1.0;
    game.flags.insert("custom_level:NEXT".into());
    assert_eq!(
        custom_exit(&mut game, &levels, false),
        CustomExit::Continued
    );
    assert_eq!(game.world.name, "next");
    assert_eq!((game.player.health, game.player.bombs), (2.0, 1.0));
    game.flags.insert("custom_level:missing.lvl".into());
    game.data.insert("pending_damsel_kisses".into(), 1.);
    assert_eq!(custom_exit(&mut game, &levels, false), CustomExit::Finished);
    assert_eq!(game.player.health, 3.0);
    assert!(!game.data.contains_key("pending_damsel_kisses"));
    assert_eq!(game.state, RunState::Ending);
    assert_eq!(
        game.ending.as_ref().unwrap().kind,
        spelunky_core::ending::EndingKind::Custom
    );
    assert!(campaign_record(&game).is_none());
    continue_custom(&mut game, &level, "next.lvl", "first.lvl");
    game.flags.remove("custom_level:missing.lvl");
    game.flags.insert("custom_level:NONE".into());
    game.data.insert("pending_damsel_kisses".into(), 1.);
    assert_eq!(custom_exit(&mut game, &levels, false), CustomExit::Finished);
    assert_eq!(game.player.health, 4.0);
    assert!(!game.data.contains_key("pending_damsel_kisses"));
    assert_eq!(game.state, RunState::Ending);
}

#[test]
fn custom_exit_rejects_rooted_and_escaping_links_even_with_matching_imports() {
    let level = spelunky_core::level::Level::default();
    let levels = std::collections::BTreeMap::from([("next".into(), level.to_text())]);
    for target in ["/next", "../next", "C:/next"] {
        let mut game = Game::new(42, spelunky_core::RulesPreset::Classic);
        load_custom(&mut game, &level, "first.lvl", "");
        game.flags.insert(format!("custom_level:{target}"));
        assert_eq!(custom_exit(&mut game, &levels, false), CustomExit::Finished);
    }
}

#[test]
fn empty_existing_custom_link_loads_as_blank_room_not_missing() {
    let mut game = Game::new(42, spelunky_core::RulesPreset::Classic);
    load_custom(
        &mut game,
        &spelunky_core::level::Level::default(),
        "first.lvl",
        "",
    );
    game.flags.insert("custom_level:broken".into());
    let levels = std::collections::BTreeMap::from([("broken".into(), String::new())]);

    let result = custom_exit(&mut game, &levels, false);
    assert_eq!(result, CustomExit::Continued);
    assert_eq!(game.world.name, "broken");
    assert_eq!([game.world.width, game.world.height], [42, 34]);
    assert!(game.ending.is_none());
}

#[test]
fn hidden_source_custom_level_remains_available_to_authored_links() {
    let next = spelunky_core::level::Level::default();
    let levels = std::collections::BTreeMap::from([("!secret".into(), next.to_text())]);
    assert!(visible_custom_level_names(levels.keys()).is_empty());

    let mut game = Game::new(42, spelunky_core::RulesPreset::Classic);
    load_custom(
        &mut game,
        &spelunky_core::level::Level::default(),
        "first.lvl",
        "",
    );
    game.flags.insert("custom_level:!SECRET".into());

    assert_eq!(
        custom_exit(&mut game, &levels, false),
        CustomExit::Continued
    );
    assert_eq!(game.world.name, "!secret");
}

#[test]
fn default_none_target_loads_none_level_when_that_file_exists() {
    let first = spelunky_core::level::Level::default();
    assert_eq!(first.next_level, "NONE");
    let next = spelunky_core::level::Level::default();
    let levels = std::collections::BTreeMap::from([("none".into(), next.to_text())]);

    let mut game = Game::new(42, spelunky_core::RulesPreset::Classic);
    load_custom(&mut game, &first, "first.lvl", "");
    assert!(game.flags.contains("default_next_custom:NONE"));
    assert_eq!(
        custom_exit(&mut game, &levels, false),
        CustomExit::Continued
    );
    assert_eq!(game.world.name, "none");
}

#[test]
fn nested_custom_link_keeps_its_path_and_never_falls_back_to_a_basename() {
    let mut root_room = spelunky_core::level::Level::default();
    root_room.author = "ROOT".into();
    let mut nested_room = spelunky_core::level::Level::default();
    nested_room.author = "NESTED".into();
    let levels = std::collections::BTreeMap::from([
        ("room".into(), root_room.to_text()),
        ("sub/room".into(), nested_room.to_text()),
    ]);

    let source = custom_level_source(&levels, "sub\\ROOM").unwrap();
    assert_eq!(
        spelunky_core::level::Level::parse(source).unwrap().author,
        "NESTED"
    );
    assert!(custom_level_source(&levels, "missing/room").is_none());

    let mut game = Game::new(42, spelunky_core::RulesPreset::Classic);
    load_custom(
        &mut game,
        &spelunky_core::level::Level::default(),
        "first.lvl",
        "",
    );
    game.flags.insert("custom_level:sub\\ROOM".into());
    assert_eq!(
        custom_exit(&mut game, &levels, false),
        CustomExit::Continued
    );
    assert_eq!(game.world.name, "sub/room");
}

#[test]
fn imported_nested_levels_survive_storage_and_keep_editor_save_path() {
    let mut start = spelunky_core::level::Level::default();
    start.next_level = "sub/next".into();
    let mut next = spelunky_core::level::Level::default();
    next.author = "NESTED TARGET".into();
    let imported = canonical_imported_level_sources(vec![
        ("start.lvl".into(), start.to_text()),
        ("sub/next.lvl".into(), next.to_text()),
    ])
    .unwrap();
    let mut save = crate::storage::SaveData::default();
    save.custom_levels = imported;
    let restored = crate::storage::SaveData::from_json(&save.to_json().unwrap()).unwrap();
    assert!(restored.custom_levels.contains_key("start"));
    assert!(restored.custom_levels.contains_key("sub/next"));

    let mut editor = EditorUi::new();
    open_saved_editor_level(&mut editor, &restored.custom_levels, "sub/next");
    assert_eq!(editor.level_name(), "sub/next.lvl");
    let EditorCommand::Save { name, .. } = editor.key(KeyCode::KeyS, None, true) else {
        panic!("nested editor level should save");
    };
    assert_eq!(editor_level_key(&name).unwrap(), "sub/next");

    let mut game = Game::new(42, spelunky_core::RulesPreset::Classic);
    load_custom(&mut game, &start, "start.lvl", "");
    game.flags.insert("custom_level:sub/next".into());
    assert_eq!(
        custom_exit(&mut game, &restored.custom_levels, false),
        CustomExit::Continued
    );
    assert_eq!(game.world.name, "sub/next");
    assert_eq!(
        custom_level_source(&restored.custom_levels, "sub/next"),
        Some(restored.custom_levels["sub/next"].as_str())
    );
}

#[test]
fn editing_a_level_named_with_lvl_keeps_the_double_extension_save_target() {
    let mut editor = EditorUi::new();
    let source = spelunky_core::level::Level::default().to_text();
    open_saved_editor_level(
        &mut editor,
        &BTreeMap::from([("room.lvl".into(), source)]),
        "room.lvl",
    );
    assert_eq!(editor.level_name(), "room.lvl.lvl");

    editor.stage_pointer(20.0, 212.0, true, false);
    editor.stage_pointer(20.0, 212.0, false, false);
    for _ in 0..7 {
        editor.key(KeyCode::Enter, None, false);
    }

    let EditorCommand::Save { name, .. } = editor.key(KeyCode::KeyS, None, true) else {
        panic!("edited level should save");
    };
    assert_eq!(name, "room.lvl.lvl");
    assert_eq!(editor_level_key(&name).unwrap(), "room.lvl");
}

#[test]
fn directory_import_rejects_unsafe_and_duplicate_paths_before_importing() {
    let valid = spelunky_core::level::Level::default().to_text();
    assert!(
        canonical_imported_level_sources(vec![("../escape.lvl".into(), valid.clone(),)]).is_err()
    );
    assert!(
        canonical_imported_level_sources(vec![
            ("sub/room.lvl".into(), valid.clone()),
            ("SUB/ROOM.LVL".into(), valid),
        ])
        .is_err()
    );
}

#[test]
fn linked_custom_exit_loads_none_named_level_and_skips_start_inventory_conversion() {
    let mut next = spelunky_core::level::Level::default();
    next.next_level.clear();
    let mut lines: Vec<String> = next.to_text().lines().map(str::to_owned).collect();
    lines[34] = "invalid-life".into();
    lines[35] = "invalid-bombs".into();
    lines[36] = "invalid-ropes".into();
    lines[38].clear();
    let source = lines.join("\n");
    assert!(spelunky_core::level::Level::parse(&source).is_err());
    assert!(spelunky_core::level::Level::parse_for_linked_load(&source).is_ok());

    let levels = std::collections::BTreeMap::from([("none".into(), source)]);
    let mut game = Game::new(42, spelunky_core::RulesPreset::Classic);
    load_custom(
        &mut game,
        &spelunky_core::level::Level::default(),
        "first.lvl",
        "",
    );
    game.player.health = 2.0;
    game.player.bombs = 3.0;
    game.player.ropes = 4.0;
    game.data.insert("pending_damsel_kisses".into(), 1.0);
    game.flags.insert("custom_level:NONE".into());

    assert_eq!(
        custom_exit(&mut game, &levels, false),
        CustomExit::Continued
    );
    assert_eq!(game.world.name, "none");
    assert_eq!(
        (game.player.health, game.player.bombs, game.player.ropes),
        (3.0, 3.0, 4.0),
        "linked loads preserve run inventory and apply the pending reward once"
    );
    assert!(!game.data.contains_key("pending_damsel_kisses"));
    assert_eq!(custom_exit(&mut game, &levels, false), CustomExit::Finished);
    assert_eq!(
        game.player.health, 3.0,
        "the reward must not be applied twice"
    );
}
#[test]
fn challenge_score_is_captured_before_scores_room_clears_run_counters() {
    let mut game = Game::new(42, spelunky_core::RulesPreset::Classic);
    game.flags.extend(["unlock_moon".into(), "hub".into()]);
    game.load_hub(spelunky_core::hub::HubKind::Moon);
    game.data.insert("mini2".into(), 12.);
    game.flags.insert("hub_challenge_finished".into());
    let mut records = std::collections::BTreeMap::new();
    records.insert("mini2".into(), 5);
    assert!(capture_challenge_records(&game, &mut records));
    game.load_hub(spelunky_core::hub::HubKind::Scores);
    capture_challenge_records(&game, &mut records);
    assert_eq!(records["mini2"], 12);
}
#[test]
fn challenge_death_returns_to_its_scores_door() {
    use spelunky_core::hub::HubKind;

    for (kind, expected) in [
        (HubKind::Sun, spelunky_core::Vec2::new(40., 56.)),
        (HubKind::Moon, spelunky_core::Vec2::new(72., 88.)),
        (HubKind::Stars, spelunky_core::Vec2::new(40., 120.)),
    ] {
        let mut app = App::new_for_test(Store::fresh_for_test());
        app.game = Game::shell(7, spelunky_core::RulesPreset::Classic);
        app.store
            .data
            .unlocks
            .extend(["unlock_sun", "unlock_moon", "unlock_stars"].map(str::to_owned));
        app.open_hub(kind);
        app.game.player.health = 0.0;
        app.game.step(&InputFrame::default());
        assert_eq!(app.game.state, RunState::Dead, "{kind:?}");
        assert_eq!(app.screen, Screen::Playing);

        let attack = InputFrame {
            attack_pressed: true,
            ..Default::default()
        };
        app.game.step(&attack);
        assert!(!app.handle_room_exit());
        app.game.step(&InputFrame::default());
        app.game.step(&attack);
        assert!(app.handle_room_exit());
        assert_eq!(app.screen, Screen::Playing);
        assert_eq!(app.game.state, RunState::Playing);
        assert!(app.game.flags.contains("hub_scores"));
        assert_eq!(app.game.player.pos, expected, "{kind:?}");
    }
}

#[test]
fn death_record_uses_live_source_clock_and_excludes_shortcut_fastest_time() {
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    game.tick = 18_300;
    game.data.insert("time".into(), 549_000.);
    game.player.money = 1_500;
    game.state = RunState::Dead;
    let record = campaign_record(&game).unwrap();
    assert_eq!(record.elapsed_seconds(), 549);
    assert!(!record.won);
    game.flags.insert("used_shortcut".into());
    assert!(!campaign_record(&game).unwrap().fastest_eligible);
    for flag in ["custom", "hub"] {
        game.flags.insert(flag.into());
        assert!(campaign_record(&game).is_none(), "{flag}");
        game.flags.remove(flag);
    }
    game.state = RunState::Won;
    assert!(
        campaign_record(&game).is_none(),
        "A win without completed credits cannot be persisted"
    );
}

#[test]
fn death_record_uses_the_source_lethal_step_counter_snapshot() {
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    game.state = RunState::Dead;
    game.player.money = 150;
    game.data.insert("kills".into(), 5.0);
    game.data.insert("damsels".into(), 7.0);
    game.death_stats_snapshot = Some(spelunky_core::DeathStatsSnapshot {
        money: 50,
        kills: 2,
        saves: 3,
    });

    let record = campaign_record(&game).unwrap();
    assert_eq!(record.score, 50);
    assert_eq!(record.kills, 2);
    assert_eq!(record.rescues, 3);
}

#[test]
fn tutorial_deaths_update_title_highscores_without_counting_as_campaign_wins() {
    use spelunky_core::InputFrame;

    let mut game = Game::tutorial(7, spelunky_core::RulesPreset::Classic);
    game.player.money = 50_000;
    game.data.insert("time".into(), 549_000.);
    game.player.health = 0.0;
    game.step(&InputFrame::default());
    assert_eq!(game.state, RunState::Dead);

    let record =
        campaign_record(&game).expect("Title keeps scoring enabled when it enters rTutorial");
    assert!(!record.won);
    assert_eq!(record.level, 0);
    assert_eq!(record.score, 50_000);
    assert_eq!(record.elapsed_seconds(), 549);
    let improvements =
        record_improvements(&record, &[], crate::storage::SourceHighscores::default());
    assert!(improvements.contains("new_money"));
    let unlocks = spelunky_core::hub::record_unlocks(
        record.score,
        (record.won && record.fastest_eligible).then_some(record.elapsed_seconds() as f64),
        record.kills,
        record.rescues,
    );
    assert!(unlocks.contains("trophy_money_1"));
    assert!(!unlocks.contains("unlock_moon"));

    // The source death path invokes scrUpdateHighscores(0). That call
    // leaves the current process flag alone; startup on a later process
    // is false because Classic already wrote reset highscore sentinels.
    let mut profile = crate::storage::Store::fresh_for_test();
    assert!(profile.data.first_time);
    commit_campaign_source_highscores(&mut profile.data, &record);
    profile.data.records.push(record);
    assert!(profile.data.first_time);
    let next_process = profile.reload_for_test().unwrap();
    assert!(!next_process.data.first_time);
}
#[test]
fn campaign_win_record_waits_for_bonus_and_credits_completion() {
    use spelunky_core::{InputFrame, RulesPreset, Vec2, World};
    let mut game = Game::shell(7, RulesPreset::Classic);
    game.world = World::new(40, 20, Area::Boss, 16);
    game.world.set_tile_row(0..game.world.width, 4, "oTemple");
    game.world.spawn("oXEnd", Vec2::new(128., 48.));
    game.player.place_at(Vec2::new(136., 56.));
    game.player.grounded = true;
    game.player.money = 150_000;
    game.data.insert("time".into(), 549_000.);
    game.step(&InputFrame {
        up: true,
        ..Default::default()
    });
    assert_eq!(game.state, RunState::Ending);
    assert_eq!(game.player.money, 150_000);
    assert!(campaign_record(&game).is_none());
    let mut clock = None;
    let mut bonus_seen = false;
    for _ in 0..3_000 {
        game.step(&InputFrame {
            attack: true,
            attack_pressed: true,
            ..Default::default()
        });
        if game.ending.as_ref().unwrap().stage != spelunky_core::ending::EndingStage::Exit {
            assert_eq!(
                game.source_elapsed_ms(),
                *clock.get_or_insert(game.source_elapsed_ms()),
                "Cinematics freeze the run clock"
            );
        }
        bonus_seen |= game.player.money == 200_000;
        if let Some(record) = campaign_record(&game) {
            assert_eq!(game.state, RunState::Won);
            assert!(bonus_seen);
            assert_eq!(record.score, 200_000);
            assert_eq!(record.elapsed_seconds(), 549);
            let unlocks = spelunky_core::hub::record_unlocks(
                record.score,
                record
                    .fastest_eligible
                    .then_some(record.elapsed_seconds() as f64),
                record.kills,
                record.rescues,
            );
            assert!(unlocks.contains("unlock_sun"));
            assert!(unlocks.contains("unlock_moon"));
            game.flags.insert("used_shortcut".into());
            game.ending.as_mut().unwrap().shortcut_used = true;
            let shortcut = campaign_record(&game).unwrap();
            let unlocks = spelunky_core::hub::record_unlocks(
                shortcut.score,
                shortcut
                    .fastest_eligible
                    .then_some(shortcut.elapsed_seconds() as f64),
                shortcut.kills,
                shortcut.rescues,
            );
            assert!(unlocks.contains("unlock_sun"));
            assert!(!unlocks.contains("unlock_moon"));
            return;
        }
    }
    panic!("Campaign credits never reached the source record boundary");
}
#[test]
fn custom_summary_awards_its_bonus_without_a_campaign_record() {
    let level = spelunky_core::level::Level::default();
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    load_custom(&mut game, &level, "final.lvl", "");
    game.player.money = 150_000;
    assert_eq!(
        custom_exit(&mut game, &BTreeMap::new(), false),
        CustomExit::Finished
    );
    for _ in 0..2_000 {
        assert!(campaign_record(&game).is_none());
        if game.ending.as_ref().unwrap().stage == spelunky_core::ending::EndingStage::Complete {
            assert_eq!(game.player.money, 200_000);
            assert!(game.ending.as_ref().unwrap().bonus_awarded);
            assert!(!game.ending.as_ref().unwrap().record_ready);
            return;
        }
        game.step(&spelunky_core::InputFrame {
            attack_pressed: true,
            ..Default::default()
        });
    }
    panic!("Custom summary never completed");
}
#[test]
fn pointer_letterbox_coordinates_match_renderer() {
    for (actual, expected) in [
        (logical_pointer(240., 0., 1920, 1080), [0., 0.]),
        (logical_pointer(1680., 1080., 1920, 1080), [320., 240.]),
        (logical_pointer(0., 100., 800, 800), [0., 0.]),
    ] {
        for index in 0..2 {
            assert!((actual[index] - expected[index]).abs() < 0.0001);
        }
    }
    assert!(
        logical_pointer(0., 0., 0, 100)
            .iter()
            .all(|value| !value.is_finite())
    );
}
#[test]
fn resized_editor_pointer_paints_the_same_source_cells_without_joining_strokes() {
    let mut editor = EditorUi::new();
    for _ in 0..3 {
        editor.wheel(1.0);
    }
    for ((width, height), [source_x, source_y]) in
        [((1920, 1080), [12., 48.]), ((800, 800), [100., 72.])]
    {
        // Derive physical positions from the fixed UI's independent
        // surface centering contract, then exercise the real editor.
        let scale = (width as f64 / 320.).min(height as f64 / 240.);
        let x = (width as f64 - 320. * scale) * 0.5 + source_x * scale;
        let y = (height as f64 - 240. * scale) * 0.5 + source_y * scale;
        let [logical_x, logical_y] = logical_pointer(x, y, width, height);
        editor.pointer(logical_x, logical_y, true, false);
        editor.cancel_pointer();
    }
    let EditorCommand::Play(test) = editor.key(KeyCode::F5, None, false) else {
        panic!("Editor did not produce its painted level");
    };
    assert_eq!(test.level.get_tile(1, 1), Some('1'));
    assert_eq!(test.level.get_tile(12, 4), Some('1'));
    assert_eq!(test.level.get_tile(6, 2), Some('0'));
}
#[test]
fn viewport_diagnostics_match_actual_player_projection_without_mutating_core() {
    let atlas = Atlas::load().unwrap();
    let mut game = camera_follow_fixture();
    game.step(&spelunky_core::InputFrame {
        right: true,
        ..Default::default()
    });
    let hash = game.state_hash();
    for (width, height) in [(1920, 1080), (800, 800), (1080, 1920), (320, 240)] {
        let viewport = Viewport::from_surface(width, height);
        for alpha in [0., 0.25, 0.5, 1.] {
            for pixel_snap in [false, true] {
                let snapshot = frame_snapshot(Screen::Playing, &game, alpha, pixel_snap, viewport);
                let anchor =
                    drawn_player_anchor_in_view(&game, alpha, &atlas, viewport, pixel_snap);
                for (index, key) in ["screenX", "screenY"].into_iter().enumerate() {
                    assert!(
                        (snapshot["rendered"][key].as_f64().unwrap() - anchor[index]).abs()
                            < 0.0001,
                        "{width}x{height}, alpha={alpha}, pixel_snap={pixel_snap}, {key}"
                    );
                }
                assert_eq!(snapshot["camera"]["authoritativeX"], game.camera.x);
                assert_eq!(snapshot["camera"]["authoritativeY"], game.camera.y);
                assert_eq!(snapshot["viewport"]["surfaceWidth"], width);
                assert_eq!(snapshot["viewport"]["surfaceHeight"], height);
            }
        }
    }
    assert_eq!(
        game.state_hash(),
        hash,
        "viewport diagnostics changed simulation"
    );
}
// Exercise the host admission predicate, clock, physical edge queue, and
// viewport-sized activation without creating a window, GPU, or hardware
// provider. This fixture covers the tick boundary; it does not call App::update.
fn viewport_tick_boundary(
    timing: &mut HostTiming,
    input: &mut InputState,
    game: &mut Game,
    screen: Screen,
    focused: bool,
    occluded: bool,
    now: f64,
    view: Viewport,
) -> Vec<spelunky_core::InputFrame> {
    let frame = timing.begin_frame(now);
    let mut admitted = Vec::new();
    if render_clock_running(screen, focused, occluded) {
        for _ in 0..timing.advance(frame).ticks {
            configure_simulation_view(game, view);
            let (input, _, _) = input.take_source_tick_phased();
            game.step(&input);
            admitted.push(input);
        }
    }
    admitted
}

#[test]
fn viewport_resize_applies_gameplay_extent_on_ticks_and_preserves_short_keyboard_edges() {
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    game.load_custom(&spelunky_core::level::Level::default(), "resize", "");
    let mut expected = game.clone();
    let initial = serde_json::to_vec(&game).unwrap();
    let mut input = InputState::default();
    let mut timing = HostTiming::default();
    timing.reset(0.0);
    input.key(KeyCode::KeyZ, true, false);
    input.key(KeyCode::KeyZ, false, false);
    let view = Viewport::from_surface(1920, 1080);
    for (now, resized) in [
        (0.001, Viewport::from_surface(600, 1200)),
        (0.002, view),
        (0.003, Viewport::from_surface(3840, 2160)),
    ] {
        assert!(
            viewport_tick_boundary(
                &mut timing,
                &mut input,
                &mut game,
                Screen::Playing,
                true,
                false,
                now,
                resized
            )
            .is_empty()
        );
        assert_eq!(
            serde_json::to_vec(&game).unwrap(),
            initial,
            "resize or a presentation-only callback advanced or mutated the game"
        );
    }
    let admitted = viewport_tick_boundary(
        &mut timing,
        &mut input,
        &mut game,
        Screen::Playing,
        true,
        false,
        0.04,
        view,
    );
    assert_eq!(admitted.len(), 1);
    assert!(admitted[0].jump_pressed && admitted[0].jump_released && !admitted[0].jump);
    configure_simulation_view(&mut expected, view);
    expected.step(&admitted[0]);
    assert_eq!(game.state_hash(), expected.state_hash());
    assert_eq!(game.tick, 1);
    assert_eq!(game.simulation_view_rect().w, f64::from(view.width));
    assert_eq!(game.simulation_view_rect().h, f64::from(view.height));
    let following = viewport_tick_boundary(
        &mut timing,
        &mut input,
        &mut game,
        Screen::Playing,
        true,
        false,
        0.08,
        view,
    );
    assert_eq!(following.len(), 1);
    assert!(!following[0].jump_pressed && !following[0].jump_released);
    configure_simulation_view(&mut expected, view);
    expected.step(&following[0]);
    assert_eq!(game.state_hash(), expected.state_hash());
    assert_eq!(game.rng.clone().next_u64(), expected.rng.clone().next_u64());
    assert_eq!(
        serde_json::to_vec(&game.events).unwrap(),
        serde_json::to_vec(&expected.events).unwrap()
    );
}

#[test]
fn viewport_resize_during_pause_focus_or_occlusion_waits_for_resume_and_dead_tick() {
    let mut game = Game::shell(7, spelunky_core::RulesPreset::Classic);
    game.load_custom(&spelunky_core::level::Level::default(), "resize-paused", "");
    let mut input = InputState::default();
    let mut timing = HostTiming::default();
    timing.reset(0.0);
    let view = Viewport::from_surface(600, 1200);
    let before = serde_json::to_vec(&game).unwrap();
    for (screen, focused, occluded, now) in [
        (Screen::Pause, true, false, 1.0),
        (Screen::Playing, false, false, 2.0),
        (Screen::Playing, true, true, 3.0),
    ] {
        assert!(
            viewport_tick_boundary(
                &mut timing,
                &mut input,
                &mut game,
                screen,
                focused,
                occluded,
                now,
                view
            )
            .is_empty()
        );
        assert_eq!(serde_json::to_vec(&game).unwrap(), before);
    }
    // The source freeze reset retires keyboard input without turning a
    // previously neutral controller into a blocked held control.
    input.key(KeyCode::KeyX, true, false);
    timing.reset_for_suspension(3.0, &mut input, &mut SourceControllerStep::default());
    assert!(
        viewport_tick_boundary(
            &mut timing,
            &mut input,
            &mut game,
            Screen::Playing,
            true,
            false,
            3.001,
            view
        )
        .is_empty()
    );
    assert_eq!(serde_json::to_vec(&game).unwrap(), before);
    input.key(KeyCode::KeyZ, true, false);
    let admitted = viewport_tick_boundary(
        &mut timing,
        &mut input,
        &mut game,
        Screen::Playing,
        true,
        false,
        3.04,
        view,
    );
    assert_eq!(admitted.len(), 1);
    assert!(admitted[0].jump_pressed && !admitted[0].attack_pressed);
    assert_eq!(game.simulation_view_rect().w, f64::from(view.width));
    assert_eq!(game.simulation_view_rect().h, f64::from(view.height));
    assert_eq!(game.tick, 1);
    // The lethal Step leaves the room playing so another admitted tick can
    // apply the resized view and deliver Attack to the source reveal.
    game.player.health = 0.0;
    let lethal = viewport_tick_boundary(
        &mut timing,
        &mut input,
        &mut game,
        Screen::Playing,
        true,
        false,
        3.08,
        view,
    );
    assert_eq!(lethal.len(), 1);
    assert_eq!(game.state, RunState::Dead);
    let mut expected = game.clone();
    let dead_view = Viewport::from_surface(3440, 1440);
    input.key(KeyCode::KeyX, true, false);
    let admitted = viewport_tick_boundary(
        &mut timing,
        &mut input,
        &mut game,
        Screen::Playing,
        true,
        false,
        3.12,
        dead_view,
    );
    assert_eq!(admitted.len(), 1);
    assert!(admitted[0].attack_pressed);
    assert_eq!(game.game_over.draw_status, 3);
    assert!(game.game_over.destination.is_none());
    configure_simulation_view(&mut expected, dead_view);
    expected.step(&admitted[0]);
    assert_eq!(game.state_hash(), expected.state_hash());
    assert_eq!(game.tick, 3);
    assert_eq!(game.simulation_view_rect().w, f64::from(dead_view.width));
    assert_eq!(game.simulation_view_rect().h, f64::from(dead_view.height));
}

#[test]
fn expanded_view_during_game_over_advances_actors_in_the_extra_region() {
    let level = spelunky_core::level::Level::parse(include_str!(
        "../../tests/fixtures/adaptive-gameplay/ultrawide-snake.LVL"
    ))
    .unwrap();
    let mut game = Game::shell(5, spelunky_core::RulesPreset::Classic);
    game.load_custom(&level, "game-over-viewport-activation", "");
    let snake_id = game
        .world
        .entities
        .iter()
        .find(|entity| entity.object == "oSnake")
        .expect("authored offscreen Snake")
        .id;
    game.player.health = 0.0;
    game.step(&InputFrame::default());
    assert_eq!(game.state, RunState::Dead);
    let offscreen_snake = game
        .world
        .entities
        .iter()
        .chain(game.dispatcher.hidden_entities())
        .find(|entity| entity.id == snake_id)
        .expect("authored offscreen Snake");
    assert!(!offscreen_snake.engine_active);
    let initial = offscreen_snake.pos;
    let mut timing = HostTiming::default();
    timing.reset(0.0);
    let mut input = InputState::default();
    let view = Viewport::from_surface(3440, 1440);

    // oLevel reactivates the Snake after oSnake's turn in the Step order.
    for (now, should_move) in [(0.04, false), (0.08, true)] {
        let admitted = viewport_tick_boundary(
            &mut timing,
            &mut input,
            &mut game,
            Screen::Playing,
            true,
            false,
            now,
            view,
        );

        assert_eq!(admitted.as_slice(), &[InputFrame::default()]);
        assert_eq!(game.state, RunState::Dead);
        assert_eq!(game.simulation_view_rect().w, f64::from(view.width));
        assert_eq!(game.simulation_view_rect().h, f64::from(view.height));
        let snake = game
            .world
            .entity(snake_id)
            .expect("Snake retained across the game-over tick");
        assert!(snake.engine_active, "the wide view reactivates the Snake");
        assert_eq!(snake.pos != initial, should_move, "Snake movement at {now}");
    }
}

#[test]
fn expanded_gameplay_view_advances_actors_visible_only_in_the_extra_region() {
    let level = spelunky_core::level::Level::parse(include_str!(
        "../../tests/fixtures/adaptive-gameplay/ultrawide-snake.LVL"
    ))
    .unwrap();
    let mut game = Game::shell(5, spelunky_core::RulesPreset::Classic);
    game.load_custom(&level, "viewport-activation", "");
    let snake = game
        .world
        .entities
        .iter()
        .find(|entity| entity.object == "oSnake")
        .expect("authored offscreen Snake")
        .id;
    let mut reference = game.clone();
    for _ in 0..3 {
        game.step(&spelunky_core::InputFrame::default());
        reference.step(&spelunky_core::InputFrame::default());
    }
    let source_actor = game
        .world
        .entities
        .iter()
        .chain(game.dispatcher.hidden_entities())
        .find(|entity| entity.id == snake)
        .expect("authored offscreen Snake");
    let original_position = source_actor.pos;
    assert!(!source_actor.engine_active);
    assert_eq!(
        original_position,
        reference
            .world
            .entities
            .iter()
            .chain(reference.dispatcher.hidden_entities())
            .find(|entity| entity.id == snake)
            .expect("Classic source Snake remains present")
            .pos
    );
    let mut expanded_reference = game.clone();

    let mut timing = HostTiming::default();
    timing.reset(0.0);
    let mut input = InputState::default();
    for (now, view) in [
        (0.04, Viewport::from_surface(1920, 1080)),
        (0.08, Viewport::from_surface(3440, 1440)),
    ] {
        let admitted = viewport_tick_boundary(
            &mut timing,
            &mut input,
            &mut game,
            Screen::Playing,
            true,
            false,
            now,
            view,
        );
        assert_eq!(admitted.len(), 1);
        assert_eq!(admitted[0], spelunky_core::InputFrame::default());
        configure_simulation_view(&mut expanded_reference, view);
        expanded_reference.step(&spelunky_core::InputFrame::default());
        assert_eq!(game.state_hash(), expanded_reference.state_hash());
        assert_eq!(
            game.rng.clone().next_u64(),
            expanded_reference.rng.clone().next_u64()
        );
        assert_eq!(game.simulation_view_rect().w, f64::from(view.width));
        assert_eq!(game.simulation_view_rect().h, f64::from(view.height));
        let render_camera = view.camera(
            game.camera,
            game.world.width as f64 * 16.0,
            game.world.height as f64 * 16.0,
        );
        assert_eq!(
            [game.simulation_view_rect().x, game.simulation_view_rect().y],
            [render_camera.x, render_camera.y],
            "simulation activation follows the rendered view's clamp and centering"
        );
        let snake = game
            .world
            .entities
            .iter()
            .chain(game.dispatcher.hidden_entities())
            .find(|entity| entity.id == snake)
            .expect("Snake retained across a viewport resize");
        assert!(
            snake.engine_active,
            "the expanded activation region schedules the actor"
        );
        if view.width > 500.0 {
            let classic_camera = Viewport::canonical().camera(
                game.camera,
                game.world.width as f64 * 16.0,
                game.world.height as f64 * 16.0,
            );
            assert!(original_position.x >= classic_camera.x + 320.0);
            assert!(original_position.x < render_camera.x + f64::from(view.width));
            assert_ne!(
                snake.pos, original_position,
                "visible Snake advances normally"
            );
        }
    }
}

#[test]
fn canonical_viewport_keeps_small_room_authored_camera_in_diagnostics_and_scene() {
    use spelunky_core::{Vec2, World};
    let atlas = Atlas::load().unwrap();
    let mut game = camera_follow_fixture();
    game.world = World::new(10, 8, Area::Mines, 1);
    game.player.previous_pos = Vec2::new(76., 62.);
    game.player.pos = Vec2::new(80., 64.);
    game.previous_camera = Vec2::new(9., 5.);
    game.camera = Vec2::new(11., 7.);
    game.flags.remove("render_discontinuity");
    let hash = game.state_hash();
    for (width, height) in [(320, 240), (960, 720), (1920, 1440)] {
        let viewport = Viewport::from_surface(width, height);
        assert_eq!([viewport.width, viewport.height], [320., 240.]);
        for alpha in [0., 0.5, 1.] {
            let authored_camera =
                scene::interpolated_move_to(game.previous_camera, game.camera, alpha);
            let snapshot = frame_snapshot(Screen::Playing, &game, alpha, false, viewport);
            assert_eq!(snapshot["camera"]["renderedX"], authored_camera.x);
            assert_eq!(snapshot["camera"]["renderedY"], authored_camera.y);
            let anchor = drawn_player_anchor_in_view(&game, alpha, &atlas, viewport, false);
            for (index, key) in ["screenX", "screenY"].into_iter().enumerate() {
                assert!(
                    (snapshot["rendered"][key].as_f64().unwrap() - anchor[index]).abs() < 0.0001
                );
            }
        }
    }
    assert_eq!(
        game.state_hash(),
        hash,
        "canonical presentation changed core"
    );
}
#[test]
fn sign_messages_preserve_lines_and_wrap_without_losing_words() {
    assert_eq!(wrap_message("FIRST\nSECOND", 54), ["FIRST", "SECOND"]);
    let message = "A MESSAGE WITH WORDS THAT MUST WRAP";
    let lines = wrap_message(message, 12);
    assert!(lines.iter().all(|line| line.chars().count() <= 12));
    assert_eq!(lines.join(" "), message);
    assert_eq!(
        wrap_message("SUPERCALIFRAGILISTIC", 8).join(""),
        "SUPERCALIFRAGILISTIC"
    );
}
#[test]
fn imported_names_are_portable() {
    assert_eq!(level_name("/tmp/example.lvl"), "example");
    assert_eq!(level_name("C:\\levels\\example.lvl"), "example");
    assert_eq!(level_name("C:\\levels\\Example.LVL"), "example");
    assert_eq!(level_name("map.lvl.lvl"), "map.lvl");
    assert_eq!(runtime_level_name("sub/ROOM.LVL"), "sub/room");
    assert_eq!(runtime_level_name(r"sub\ROOM.LVL"), "sub/room");
}
#[test]
fn editor_exit_save_failure_keeps_the_draft_until_success_then_returns_to_authored_title() {
    let mut editor = EditorUi::new();
    for _ in 0..3 {
        editor.wheel(1.0);
    }
    set_name_through_editor_button(&mut editor, "savedroom");
    // A genuine pointer edit, followed by ordinary source Escape/Y input.
    // Keep the same global source tile after the editor starts at (0, 0).
    editor.pointer(4., 128., true, false);
    editor.pointer(4., 128., false, false);
    assert!(matches!(
        editor.key(KeyCode::Escape, None, false),
        EditorCommand::None
    ));
    let EditorCommand::Save { name, text } = editor.key(KeyCode::KeyY, None, false) else {
        panic!("source Y must request saving before leaving");
    };
    assert_eq!(name, "SAVEDROOM.lvl");
    assert_eq!(
        spelunky_core::level::Level::parse(&text)
            .unwrap()
            .get_tile(0, 11),
        Some('1')
    );
    assert!(matches!(
        EditorSave::ProfileOnly.complete(&mut editor, &name, Err("quota exhausted".into())),
        EditorCommand::None
    ));
    let EditorCommand::Save {
        name: retry_name,
        text: retry_text,
    } = editor.key(KeyCode::KeyY, None, false)
    else {
        panic!("a failed save must preserve the confirmation and draft for retry");
    };
    assert_eq!((&retry_name, &retry_text), (&name, &text));
    let mut save = crate::storage::SaveData::default();
    save.custom_levels.insert(level_name(&name), text.clone());
    let restored = crate::storage::SaveData::from_json(&save.to_json().unwrap()).unwrap();
    assert_eq!(restored.custom_levels["savedroom"], text);
    assert!(matches!(
        EditorSave::ProfileOnly.complete(&mut editor, &name, Ok(())),
        EditorCommand::Back
    ));
    let mut game = Game::shell(19, spelunky_core::RulesPreset::Classic);
    game.load_custom(&spelunky_core::level::Level::default(), "savedroom", "");
    game.flags.insert("title_start:1".into());
    prepare_editor_return(&mut game);
    game.load_hub(spelunky_core::hub::HubKind::Title);
    assert_eq!(game.world.name, "rTitle");
    assert_eq!(game.player.pos, spelunky_core::Vec2::new(600., 184.));
    assert_eq!(game.player.facing, -1);
    assert!(!game.flags.contains("custom"));
    assert!(!game.flags.contains("custom_level"));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn native_editor_continues_exit_and_new_after_profile_save_failure() {
    let mut exit_editor = EditorUi::new();
    for _ in 0..3 {
        exit_editor.wheel(1.0);
    }
    set_name_through_editor_button(&mut exit_editor, "savedroom");
    exit_editor.key(KeyCode::Escape, None, false);
    let EditorCommand::Save { name, .. } = exit_editor.key(KeyCode::KeyY, None, false) else {
        panic!("source Y must request saving before leaving");
    };
    assert!(matches!(
        EditorSave::NativeFileWritten.complete(
            &mut exit_editor,
            &name,
            Err("profile locked".into())
        ),
        EditorCommand::Back
    ));

    let mut new_editor = EditorUi::new();
    new_editor.key(KeyCode::KeyN, None, true);
    let EditorCommand::Save { name, .. } = new_editor.key(KeyCode::KeyY, None, false) else {
        panic!("source NEW/Y must save before creating another level");
    };
    assert!(matches!(
        EditorSave::NativeFileWritten.complete(
            &mut new_editor,
            &name,
            Err("profile locked".into())
        ),
        EditorCommand::None
    ));
    new_editor.key(KeyCode::KeyF, Some("fresh"), false);
    assert!(matches!(
        new_editor.key(KeyCode::Enter, None, false),
        EditorCommand::OpenLevel { .. }
    ));
}

#[test]
fn editor_new_save_failure_does_not_clear_old_level_and_success_restarts_source_defaults() {
    let mut editor = EditorUi::new();
    let mut old = spelunky_core::level::Level::default();
    old.starting_life = 9;
    old.author = "OLD AUTHOR".into();
    old.set_tile(0, 11, 'I').unwrap();
    old.set_tile(1, 11, 'X').unwrap();
    old.exit_targets = vec!["PRESERVE THIS EXIT".into()];
    old.signs = vec!["PRESERVE THIS AUTHORED SIGN".into()];
    editor.load("old.lvl", &old.to_text()).unwrap();
    editor.key(KeyCode::KeyN, None, true);
    let EditorCommand::Save { name, text } = editor.key(KeyCode::KeyY, None, false) else {
        panic!("source New/Y must save the old document first");
    };
    assert_eq!(spelunky_core::level::Level::parse(&text).unwrap(), old);
    EditorSave::ProfileOnly.complete(&mut editor, &name, Err("write failed".into()));
    let EditorCommand::Save { text: retry, .. } = editor.key(KeyCode::KeyY, None, false) else {
        panic!("retry");
    };
    assert_eq!(retry, text);
    assert!(matches!(
        EditorSave::ProfileOnly.complete(&mut editor, &name, Ok(())),
        EditorCommand::None
    ));
    editor.key(KeyCode::KeyF, Some("fresh"), false);
    let EditorCommand::OpenLevel { name: fresh_name } = editor.key(KeyCode::Enter, None, false)
    else {
        panic!("successful New save restarts into the open-or-create prompt");
    };
    open_saved_editor_level(&mut editor, &std::collections::BTreeMap::new(), &fresh_name);
    let EditorCommand::Save { name, text } = editor.key(KeyCode::KeyS, None, true) else {
        panic!("fresh save");
    };
    assert_eq!(name, "fresh.lvl");
    assert_eq!(
        spelunky_core::level::Level::parse(&text).unwrap(),
        spelunky_core::level::Level::default()
    );
}
#[test]
fn reactivated_falling_debris_does_not_replay_frozen_motion_at_display_rates() {
    let atlas = Atlas::load().unwrap();
    for rate in [60, 144, 240] {
        let (game, id, frozen) = reactivated_falling_debris();
        let live = game.world.entity(id).unwrap();
        assert!(live.engine_active);
        assert_eq!(live.pos, frozen.pos, "Rubble Step precedes reactivation");
        assert_eq!(
            live.previous_pos, frozen.previous_pos,
            "source xprevious must remain unchanged for collision reversion"
        );
        assert_ne!(
            live.previous_pos, live.pos,
            "the witness needs stale motion"
        );
        let draw = game.presentation();
        let jar = draw.world.entity(id).unwrap();
        let frame = atlas.sprite(&jar.sprite, jar.animation).unwrap();
        let view = Viewport::from_surface(2400, 720);
        let hash = game.state_hash();
        let draw_hash = draw.state_hash();
        let rng = game.rng.clone().next_u64();
        // Samples inside one simulation interval. 144 Hz has a fractional
        // number of callbacks per source tick; no integer-slot shortcut.
        for alpha in (0..((rate + 29) / 30))
            .map(|callback| f64::from(callback) * 30. / f64::from(rate))
            .filter(|alpha| *alpha < 1.)
            .chain(std::iter::once(1.))
        {
            let camera = view.camera(
                draw.previous_camera.lerp(draw.camera, alpha),
                draw.world.width as f64 * 16.,
                draw.world.height as f64 * 16.,
            );
            let quads = scene::game_scene_in_view(&game, alpha, false, &atlas, view);
            let q = quads.iter().find(|q| q.uv == frame.uv).unwrap();
            let actual = [
                f64::from(q.rect[0] + frame.origin[0]) + camera.x,
                f64::from(q.rect[1] + frame.origin[1]) + camera.y,
            ];
            assert!(
                (actual[0] - frozen.pos.x).abs() < 1e-4 && (actual[1] - frozen.pos.y).abs() < 1e-4,
                "{rate} Hz alpha {alpha}: frozen={:?}, rendered={actual:?}",
                frozen.pos
            );
            assert_eq!(game.state_hash(), hash);
            assert_eq!(game.presentation().state_hash(), draw_hash);
            assert_eq!(game.rng.clone().next_u64(), rng);
        }
    }
}

fn reactivated_falling_debris() -> (Game, u64, spelunky_core::Entity) {
    use spelunky_core::{InputFrame, PlayerState, RulesPreset, Vec2, World};
    let mut game = Game::shell(5, RulesPreset::Classic);
    game.world = World::new(80, 40, Area::Mines, 1);
    game.world.set_tile_row(0..80, 10, "oBrick");
    game.player.place_at(Vec2::new(500., 152.));
    game.player.state = PlayerState::Standing;
    game.player.grounded = true;
    game.update_camera();
    game.previous_camera = game.camera;
    let id = game.spawn("oRubbleDark", Vec2::new(214., 40.));
    let mut frozen = None;
    for _ in 0..30 {
        game.step(&InputFrame {
            right: true,
            ..Default::default()
        });
        let jar = game.world.entity(id).expect("falling witness must survive");
        if !jar.engine_active {
            assert_ne!(
                jar.previous_pos, jar.pos,
                "gravity must move before freezing"
            );
            frozen = Some(jar.clone());
            break;
        }
    }
    let frozen = frozen.expect("walking right must freeze the debris");
    let atlas = Atlas::load().unwrap();
    let view = Viewport::from_surface(2400, 720);
    let draw = game.presentation();
    let hidden = draw
        .dispatcher
        .hidden_entities()
        .iter()
        .find(|e| e.id == id)
        .expect("inactive debris must already be rendered from hidden storage");
    assert_eq!(hidden.pos, frozen.pos);
    let frame = atlas.sprite(&hidden.sprite, hidden.animation).unwrap();
    let hash = game.state_hash();
    for alpha in [0., 0.25, 0.5, 0.75, 1.] {
        let camera = view.camera(
            draw.previous_camera.lerp(draw.camera, alpha),
            draw.world.width as f64 * 16.,
            draw.world.height as f64 * 16.,
        );
        let quads = scene::game_scene_in_view(&game, alpha, false, &atlas, view);
        let q = quads.iter().find(|q| q.uv == frame.uv).unwrap();
        assert!((f64::from(q.rect[1] + frame.origin[1]) + camera.y - frozen.pos.y).abs() < 1e-4);
        assert_eq!(game.state_hash(), hash);
    }
    for _ in 0..30 {
        game.step(&InputFrame {
            left: true,
            ..Default::default()
        });
        let jar = game.world.entity(id).expect("frozen witness must survive");
        if jar.engine_active {
            return (game, id, frozen);
        }
        assert_eq!(jar.pos, frozen.pos);
    }
    panic!("walking back must reactivate the debris");
}

#[test]
fn reactivation_preserves_authoritative_trace_and_active_debris_motion() {
    let (mut game, id, frozen) = reactivated_falling_debris();
    println!(
        "REACTIVATION_TRACE initial hash={} rng={} jar={:?} previous={:?}",
        game.state_hash(),
        game.rng.clone().next_u64(),
        game.world.entity(id).unwrap().pos,
        game.world.entity(id).unwrap().previous_pos
    );
    // The next normal active tick must interpolate actual newly simulated
    // gravity. A global freeze or a map leaking into later frames fails.
    game.step(&spelunky_core::InputFrame::default());
    let live = game.world.entity(id).unwrap();
    let draw = game.presentation().world.entity(id).unwrap();
    assert!(live.engine_active);
    assert_eq!(live.previous_pos, frozen.pos);
    assert_ne!(live.pos, frozen.pos);
    assert_eq!(draw.previous_pos, live.previous_pos);
    assert_eq!(draw.pos, live.pos);
    for tick in 0..10 {
        println!(
            "REACTIVATION_TRACE tick={tick} hash={} rng={} events={:?}",
            game.state_hash(),
            game.rng.clone().next_u64(),
            game.events
        );
        game.step(&spelunky_core::InputFrame::default());
    }
}

#[test]
fn host_input_natural_ledge_climb_lands_above_wall_at_all_refresh_rates() {
    use spelunky_core::{Area, PlayerState, RulesPreset, Vec2, World};

    for rate in [60_u32, 120, 144, 240] {
        for facing in [-1, 1] {
            let mut game = Game::shell(42, RulesPreset::Classic);
            game.world = World::new(20, 20, Area::Mines, 1);
            game.world.set_tile_row(0..20, 10, "oBlock");
            for y in 0..20 {
                game.world.set_tile(0, y, "oBlock");
                game.world.set_tile(19, y, "oBlock");
            }
            for x in 10..14 {
                for y in 5..10 {
                    game.world.set_tile(x, y, "oBlock");
                }
            }
            game.world
                .set_tile(if facing > 0 { 8 } else { 15 }, 5, "oBlock");
            game.player
                .place_at(Vec2::new(if facing > 0 { 136. } else { 248. }, 72.));
            game.player.facing = facing;
            game.player.state = PlayerState::Falling;
            game.player.grounded = false;

            let toward = if facing > 0 {
                KeyCode::ArrowRight
            } else {
                KeyCode::ArrowLeft
            };
            let mut input = InputState::default();
            let mut timing = HostTiming::default();
            timing.reset(0.);
            let mut phase = 0_u8;
            let mut settling_ticks = 0_u8;
            let mut jump_presses = 0_u8;
            let mut jump_releases = 0_u8;
            let mut jump_held = false;
            let mut saw_hang = false;
            let mut saw_climb = false;
            let mut landed_above = false;

            'frames: for callback in 0..rate * 5 {
                let now = f64::from(callback) / f64::from(rate);
                let host_frame = timing.begin_frame(now);
                for _ in 0..timing.advance(host_frame).ticks {
                    // This is the same phased input read used by App's
                    // Playing update, after Winit key events have reached
                    // InputState and before the source controller runs.
                    let (tick_input, _, _) = input.take_source_tick_phased();
                    assert_eq!(tick_input.left, phase > 0 && facing < 0);
                    assert_eq!(tick_input.right, phase > 0 && facing > 0);
                    assert_eq!(tick_input.jump, jump_held);
                    assert_eq!(
                        tick_input.jump_released,
                        phase == 3,
                        "{rate} Hz/{facing}: release must reach a fixed gameplay tick"
                    );
                    if tick_input.jump_pressed {
                        jump_presses += 1;
                        assert!(
                            phase == 2 && jump_presses == 1 || phase == 4 && jump_presses == 2,
                            "{rate} Hz/{facing}: unexpected jump edge at phase {phase}"
                        );
                    }
                    if tick_input.jump_released {
                        jump_releases += 1;
                    }

                    let was_hanging = game.player.state == PlayerState::Hanging;
                    game.step(&tick_input);
                    timing.mark_history_ready();

                    assert_eq!(game.state, RunState::Playing, "{rate} Hz/{facing}");
                    assert!(!game.player.is_stunned(), "{rate} Hz/{facing}");
                    assert!(game.player.health > 0.0, "{rate} Hz/{facing}");
                    assert!(game.player.pos.x.is_finite() && game.player.pos.y.is_finite());
                    assert!(
                        (0.0..=game.world.width as f64 * 16.0).contains(&game.player.pos.x)
                            && (0.0..=game.world.height as f64 * 16.0).contains(&game.player.pos.y),
                        "{rate} Hz/{facing}: player escaped the map at {:?}",
                        game.player.pos
                    );

                    match phase {
                        0 => {
                            settling_ticks += 1;
                            if settling_ticks == 2 {
                                assert!(
                                    game.player.grounded,
                                    "starting platform must catch the player"
                                );
                                input.key(toward, true, false);
                                phase = 1;
                            }
                        }
                        1 if !game.player.grounded => {
                            input.key(KeyCode::KeyZ, true, false);
                            jump_held = true;
                            phase = 2;
                        }
                        2 if game.player.state == PlayerState::Hanging => {
                            saw_hang = true;
                            input.key(KeyCode::KeyZ, false, false);
                            jump_held = false;
                            phase = 3;
                        }
                        3 => {
                            assert!(was_hanging && game.player.state == PlayerState::Hanging);
                            input.key(KeyCode::KeyZ, true, false);
                            jump_held = true;
                            phase = 4;
                        }
                        4 if tick_input.jump_pressed => {
                            assert!(was_hanging, "fresh jump edge must arrive while hanging");
                            assert_eq!(game.player.vel.y, -5.0, "Classic ledge impulse");
                            assert!(game.player.pos.y < 88.0, "jump must clear the ledge");
                            saw_climb = true;
                        }
                        _ => {}
                    }

                    landed_above |= saw_climb
                        && game.player.grounded
                        && game.player.pos.y == 72.0
                        && (155.0..=229.0).contains(&game.player.pos.x);
                    if landed_above {
                        break 'frames;
                    }
                }
            }

            assert!(
                saw_hang,
                "{rate} Hz/{facing}: natural approach never grabbed"
            );
            assert!(
                saw_climb,
                "{rate} Hz/{facing}: fresh jump did not clear the ledge"
            );
            assert!(
                landed_above,
                "{rate} Hz/{facing}: player did not land above the wall"
            );
            assert_eq!((jump_presses, jump_releases), (2, 1), "{rate} Hz/{facing}");
            assert!(game.player.grounded && !game.player.is_stunned());
        }
    }
}

#[test]
fn ordinary_ledge_snap_and_jump_away_keep_tick_edges_and_draw_phase_at_high_refresh() {
    use spelunky_core::{Area, InputFrame, PlayerState, RulesPreset, Vec2, World};
    let atlas = Atlas::load().unwrap();
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        for facing in [-1, 1] {
            for rate in [60, 120, 144, 240] {
                let mut game = Game::shell(1, rules);
                game.world = World::new(20, 20, Area::Mines, 1);
                game.world.set_tile_row(0..20, 10, "oBlock");
                game.world.set_tile(6, 7, "oBlock");
                game.world.spawn("oPushBlock", Vec2::new(96., 96.));
                game.player
                    .place_at(Vec2::new(if facing > 0 { 91. } else { 117. }, 101.));
                game.player.state = PlayerState::Falling;
                game.player.vel.y = 1.;
                game.player.facing = facing;
                game.player.grounded = true;
                // Canonical controlled fixture: no adaptive viewport or historical generation.
                assert_eq!(
                    game.generation_revision,
                    spelunky_core::GenerationRevision::SourceClassicV2
                );
                assert_eq!(
                    game.rng.algorithm(),
                    spelunky_core::RngAlgorithm::Gm8Lcg32V1
                );
                assert_eq!(
                    game.simulation_view,
                    spelunky_core::SimulationView::Original
                );
                assert_eq!(
                    (game.world.width, game.world.height, game.world.level),
                    (20, 20, 1)
                );
                let mut reference = game.clone();
                let mut timing = HostTiming::default();
                timing.reset(0.);
                let mut input = InputState::default();
                let toward = if facing > 0 {
                    KeyCode::ArrowRight
                } else {
                    KeyCode::ArrowLeft
                };
                let away = if facing > 0 {
                    KeyCode::ArrowLeft
                } else {
                    KeyCode::ArrowRight
                };
                input.key(toward, true, false);
                let mut ticks = 0;
                let mut jump_presses = 0;
                let mut jump_releases = 0;
                for callback in 0..rate {
                    let now = f64::from(u32::try_from(callback).expect("callback below 240"))
                        / f64::from(u32::try_from(rate).expect("rate at most 240"));
                    let frame = timing.begin_frame(now);
                    for _ in 0..timing.advance(frame).ticks {
                        let actual = input.take_tick();
                        let expected = match ticks {
                            0 => InputFrame {
                                right: facing > 0,
                                left: facing < 0,
                                ..Default::default()
                            },
                            1 => InputFrame {
                                left: facing > 0,
                                right: facing < 0,
                                left_released: facing < 0,
                                right_released: facing > 0,
                                jump: true,
                                jump_pressed: true,
                                ..Default::default()
                            },
                            2 => InputFrame {
                                left: facing > 0,
                                right: facing < 0,
                                jump_released: true,
                                ..Default::default()
                            },
                            _ => InputFrame {
                                left: facing > 0,
                                right: facing < 0,
                                ..Default::default()
                            },
                        };
                        assert_eq!(actual, expected, "{rate}Hz tick{ticks}");
                        jump_presses += usize::from(actual.jump_pressed);
                        jump_releases += usize::from(actual.jump_released);
                        game.step(&actual);
                        reference.step(&expected);
                        assert_eq!(
                            serde_json::to_vec(&game).unwrap(),
                            serde_json::to_vec(&reference).unwrap()
                        );
                        assert_eq!(
                            serde_json::to_vec(game.presentation()).unwrap(),
                            serde_json::to_vec(reference.presentation()).unwrap()
                        );
                        ticks += 1;
                        timing.mark_history_ready();
                        if ticks == 1 {
                            assert_eq!(game.player.state, PlayerState::Hanging);
                            // Source move_snap(1,8), before ordinary owner motion resumes.
                            assert_eq!(
                                game.player.pos,
                                Vec2::new(if facing > 0 { 91. } else { 117. }, 104.)
                            );
                            assert_eq!(game.player.vel.y, 0.);
                            assert_eq!(game.presentation().player.sprite, "sHangLeft");
                            assert_eq!(game.presentation().player.animation, 0.);
                            let drawn = game.presentation();
                            assert_eq!(
                                drawn.player.previous_pos, drawn.player.pos,
                                "snap cannot sweep the actor"
                            );
                            input.key(toward, false, false);
                            input.key(away, true, false);
                            input.key(KeyCode::KeyZ, true, false);
                        } else if ticks == 2 {
                            // Source away+jump branch: FALLING, minus normal gravity, hangCountMax3.
                            assert_eq!(game.player.state, PlayerState::Falling);
                            assert_eq!(game.player.vel.y, -1.);
                            assert_eq!(game.player.data.get("hang_count"), Some(&3.));
                            input.key(KeyCode::KeyZ, false, false);
                        }
                    }
                    // Original rLevel speed30; rational expected ticks, independent of FixedClock.
                    assert_eq!(ticks, (callback * 30 / rate) as usize);
                    if ticks > 0 {
                        let before = serde_json::to_vec(&game).unwrap();
                        let before_draw = serde_json::to_vec(game.presentation()).unwrap();
                        let alpha = timing.render_alpha(now, true);
                        let draw = game.presentation();
                        let p = scene::interpolated_move_to(
                            draw.player.previous_pos,
                            draw.player.pos,
                            alpha,
                        );
                        let camera =
                            scene::interpolated_move_to(draw.previous_camera, draw.camera, alpha);
                        let anchor = drawn_player_anchor(&game, alpha, &atlas);
                        assert!((anchor[0] - (p.x - camera.x)).abs() < 1e-4);
                        assert!((anchor[1] - (p.y - camera.y)).abs() < 1e-4);
                        let frozen_pose = (draw.player.sprite.clone(), draw.player.animation);
                        for fraction in [0., 0.125, 0.25, 0.5, 0.875, 1.] {
                            let _ = scene::game_scene(&game, fraction, false, &atlas);
                            assert_eq!(
                                (
                                    game.presentation().player.sprite.clone(),
                                    game.presentation().player.animation
                                ),
                                frozen_pose
                            );
                            assert_eq!(serde_json::to_vec(&game).unwrap(), before);
                            assert_eq!(
                                serde_json::to_vec(game.presentation()).unwrap(),
                                before_draw
                            );
                        }
                    }
                    if ticks == 4 {
                        break;
                    }
                }
                assert_eq!((ticks, jump_presses, jump_releases), (4, 1, 1));
            }
        }
    }
}
