// Author a legal room, then use only actual tick inputs. No midrun player,
// image-index, animation-speed or controller-counter assignments.
fn natural_duck_to_hang_callback(right: bool) -> Game {
    let mut level = crate::level::Level::default();
    level
        .set_tile(if right { 12 } else { 14 }, 18, '@')
        .unwrap();
    let platform = if right { 3..=13 } else { 14..=24 };
    for x in platform {
        level.set_tile(x, 19, '1').unwrap();
    }
    let mut game = Game::shell(42, crate::RulesPreset::Classic);
    game.load_custom(&level, "natural-duck-to-hang", "");
    for _ in 0..4 {
        game.step(&crate::InputFrame::default());
    }
    assert!(game.player.grounded, "authored entrance did not settle");
    let mut entered = false;
    for _ in 0..80 {
        game.step(&crate::InputFrame {
            down: true,
            right,
            left: !right,
            ..Default::default()
        });
        entered |= game.player.data.get("duck_to_hang") == Some(&1.);
        if entered && game.presentation().player.pos != game.player.pos {
            assert_eq!(game.presentation().player.sprite, "sDuckToHangL");
            assert_eq!(game.player.state, crate::PlayerState::Hanging);
            return game;
        }
    }
    panic!(
        "natural crawl failed to finish duck-to-hang: right={right}, state={:?}, pos={:?}, sprite={}, animation={}",
        game.player.state, game.player.pos, game.player.sprite, game.player.animation
    );
}
fn natural_duck_to_hang_animation_end_keeps_draw_camera_in_actor_phase(right: bool) {
    {
        let mut game = natural_duck_to_hang_callback(right);
        let drawn = game.presentation();
        // Animation End moves the live actor, but the source last Draw
        // frame remains frozen at its original position/image index.
        assert_eq!(game.player.pos.y - drawn.player.pos.y, 16.);
        assert_eq!(
            game.player.pos.x - drawn.player.pos.x,
            if right { 6. } else { -5. }
        );
        assert_eq!(game.player.previous_pos, game.player.pos);
        assert_eq!(drawn.player.previous_pos, drawn.player.pos);
        assert_eq!(drawn.player.sprite, "sDuckToHangL");
        assert_eq!(
            drawn.player.animation.floor() as usize,
            catalog::sprite_frame_count("sDuckToHangL") - 1
        );
        assert!(!drawn.flags.contains("render_discontinuity"));
        assert_eq!(
            game.camera.y,
            game.player.pos.y - 144.,
            "authoritative camera changed"
        );
        assert_eq!(
            drawn.previous_camera.y,
            drawn.player.pos.y - 144.,
            "captured previous camera changed"
        );
        assert_eq!(
            drawn.camera.y,
            drawn.player.pos.y - 144.,
            "Draw camera followed post-Animation actor"
        );
        let previous_draw_end_y = drawn.player.pos.y - drawn.camera.y;
        let live_position = game.player.pos;
        let live_camera = game.camera;
        game.step(&InputFrame::default());
        assert_eq!(
            game.player.pos, live_position,
            "source hanging actor unexpectedly moved"
        );
        assert_eq!(
            game.camera, live_camera,
            "source hanging camera unexpectedly moved"
        );
        assert_eq!(game.presentation().player.sprite, "sHangLeft");
        let next = game.presentation();
        assert_eq!(
            next.player.previous_pos.y - next.previous_camera.y,
            previous_draw_end_y,
            "joined tick boundary displaced the player on screen"
        );
    }
}
#[test]
fn natural_duck_to_hang_left_camera_in_actor_phase() {
    natural_duck_to_hang_animation_end_keeps_draw_camera_in_actor_phase(false);
}
#[test]
fn natural_duck_to_hang_right_camera_in_actor_phase() {
    natural_duck_to_hang_animation_end_keeps_draw_camera_in_actor_phase(true);
}

use super::*;
#[test]
fn seeded_tick_replay_is_reproducible() {
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        let mut a = Game::new(123, rules);
        let mut b = Game::new(123, rules);
        for tick in 0..300 {
            let input = InputFrame {
                right: tick % 80 < 40,
                jump: tick % 30 < 8,
                jump_pressed: tick % 30 == 0,
                bomb_pressed: tick == 100,
                ..InputFrame::default()
            };
            a.step(&input);
            b.step(&input);
            assert_eq!(a.state_hash(), b.state_hash());
        }
    }
}
#[test]
fn transitions_reset_interpolation_and_preserve_inventory() {
    let mut game = Game::new(42, RulesPreset::Classic);
    game.player.money = 500;
    game.next_level();
    assert_eq!(game.world.level, 2);
    assert_eq!(game.player.money, 500);
    assert_eq!(game.player.pos, game.player.previous_pos);
    assert_eq!(game.camera, game.previous_camera);
}

#[test]
fn ordinary_jungle_transition_keeps_source_lake_lottery() {
    // With this exact incoming RNG state, source rand(1, probLake) wins.
    let mut game = Game::shell(0, RulesPreset::Classic);
    game.world.level = 4;
    game.data.insert("next_level".into(), 5.0);

    game.next_level();

    assert_eq!(game.world.level, 5);
    assert_eq!(game.world.name, "Lake");
}

#[test]
fn transition_clears_prior_ice_special_before_generating_next_level() {
    let mut start = Game::shell(0, RulesPreset::Classic);
    start.start_from_hub(false, 9);
    let mut expected = start.clone();
    let mut actual = start;
    expected.data.insert("next_level".into(), 10.0);
    actual.data.insert("next_level".into(), 10.0);
    actual.flags.insert("yeti_lair".into());

    expected.next_level();
    actual.next_level();

    assert_eq!(expected.world.name, "Ice Caves");
    assert_eq!(
        actual.world.name, expected.world.name,
        "the previous level's Yeti flag must be cleared before new room generation"
    );
}
#[test]
fn campaign_level_type_matches_authored_scr_init_level_ranges() {
    for (level, expected_type) in [
        (1, 0),
        (2, 0),
        (4, 0),
        (5, 1),
        (8, 1),
        (9, 2),
        (12, 2),
        (13, 3),
        (15, 3),
        (16, 4),
    ] {
        assert_eq!(campaign_level_type(level), expected_type, "level {level}");
    }
}

#[test]
fn direct_campaign_room_setup_publishes_source_level_globals() {
    let mut game = Game::shell(17, RulesPreset::Classic);
    for (level, expected_type) in [(2, 0.), (5, 1.), (9, 2.), (13, 3.), (16, 4.)] {
        game.start_from_hub(false, level);
        assert_eq!(game.world.level, level);
        assert_eq!(game.data["currLevel"], f64::from(level));
        assert_eq!(game.data["levelType"], expected_type, "level {level}");
    }
}

#[test]
fn title_shortcut_matches_direct_classic_destination_and_replaces_title_music() {
    // Classic oPlayer1 Animation end.xml:152-171 assigns currLevel 5/9/13
    // and enters the selected destination directly; Step.xml:793 stops
    // title music before that room starts its own track.
    let music = SourceMusicState::default();
    for (level, track) in [(5, "musLush")] {
        let seed = 0x51_000 + level;
        let mut actual = Game::shell_with_music(seed, RulesPreset::Classic, music.clone());
        actual.set_graphics_high(true);
        actual.start_from_title_shortcut(level);

        let mut direct = Game::shell_with_music(seed, RulesPreset::Classic, music.clone());
        direct.set_graphics_high(true);
        direct.start_from_hub(false, level);

        assert_eq!(
            serde_json::to_value(&actual.world).unwrap(),
            serde_json::to_value(&direct.world).unwrap(),
            "level {level} must use the direct destination generation route"
        );
        assert_eq!(actual.data, direct.data, "level {level}");
        assert_eq!(actual.flags, direct.flags, "level {level}");
        assert_eq!(
            serde_json::to_value(&actual.player).unwrap(),
            serde_json::to_value(&direct.player).unwrap(),
            "level {level}"
        );
        assert_eq!(
            actual.rng.state_bits(),
            direct.rng.state_bits(),
            "level {level}"
        );
        assert_eq!(actual.world.level, level);
        assert!(actual.flags.contains("used_shortcut"));
        assert_eq!(
            actual.source_music.take_commands(),
            [
                SourceMusicCommand::StopAll,
                SourceMusicCommand::Play {
                    name: track.into(),
                    looping: true,
                    if_idle: true,
                },
                SourceMusicCommand::Frequency {
                    name: track.into(),
                    hz: 44_100,
                },
            ],
            "level {level} must stop title music before starting its room track"
        );
        assert!(matches!(
            &actual.events[..2],
            [
                GameEvent::MusicStopAll,
                GameEvent::MusicPlay { name, looping: true, if_idle: true }
            ] if name == track
        ));
    }
}

#[test]
fn direct_tutorial_constructor_enters_classics_zero_level_context() {
    let game = Game::tutorial(17, RulesPreset::Classic);

    assert_eq!(game.world.name, "Tutorial Cave");
    assert_eq!(game.world.level, 0);
    assert_eq!(game.data["currLevel"], 0.0);
    assert_eq!(game.data["levelType"], 0.0);
    assert_eq!(game.player.bombs, 0.0);
    assert_eq!(game.player.ropes, 2.0);
}

#[test]
fn tutorial_start_publishes_zero_level_globals_after_clearing_run_data() {
    let mut game = Game::shell(17, RulesPreset::Classic);
    game.data.insert("currLevel".into(), 13.0);
    game.data.insert("levelType".into(), 3.0);
    game.flags.insert("low_graphics".into());
    game.start_from_hub(true, 1);

    assert_eq!(game.world.name, "Tutorial Cave");
    assert!(game.flags.contains("tutorial"));
    assert_eq!(game.world.level, 0);
    assert_eq!(game.data["currLevel"], 0.0);
    assert_eq!(game.data["levelType"], 0.0);
    assert!(game.flags.contains("low_graphics"));
    assert!(
        !game
            .world
            .entities
            .iter()
            .any(|e| { e.object == "oGenerationDecoration" && e.value("decoration") != 0.0 })
    );
}

#[test]
fn run_resets_discard_the_previous_lethal_stats_snapshot() {
    let mut game = Game::shell(17, RulesPreset::Classic);
    let previous = crate::DeathStatsSnapshot {
        money: 50,
        kills: 2,
        saves: 3,
    };
    game.death_stats_snapshot = Some(previous);

    game.clear_run_globals();
    assert_eq!(game.death_stats_snapshot, None);

    game.death_stats_snapshot = Some(previous);
    game.start_from_hub(false, 1);
    assert_eq!(game.death_stats_snapshot, None);
}

fn flat_game() -> Game {
    let mut game = Game::shell(7, RulesPreset::Classic);
    for x in 0..game.world.width {
        game.world.set_tile(x, 3, "oBlock");
    }
    game.player.pos = Vec2::new(40.0, 40.0);
    game.player.previous_pos = game.player.pos;
    game
}
#[test]
fn camera_follow_reaches_draw_snapshot_without_advancing_frozen_actor() {
    let mut game = flat_game();
    game.player.pos.x = 224.0;
    game.player.previous_pos = game.player.pos;
    game.player.state = PlayerState::Running;
    game.player.grounded = true;
    game.player.vel.x = 3.0;
    game.camera.x = 32.0;
    game.previous_camera = game.camera;
    let before_camera = game.camera;
    game.step(&InputFrame {
        right: true,
        ..Default::default()
    });
    assert!(game.camera.x > before_camera.x);
    let drawn = game.presentation();
    assert_eq!(drawn.previous_camera, before_camera);
    assert_eq!(drawn.camera, game.camera);
    assert_eq!(drawn.player.pos, game.player.pos);
    assert!(drawn.player.image_speed() > 0.0);
    assert_ne!(
        drawn.player.animation, game.player.animation,
        "following the camera must not replace the pre-Animation actor"
    );
}

#[test]
fn held_camera_look_survives_follow_update_and_restarts_after_release() {
    let mut game = flat_game();
    for x in 0..game.world.width {
        game.world.set_tile(x, 13, "oBlock");
    }
    game.player.pos = Vec2::new(40.0, 200.0);
    game.player.previous_pos = game.player.pos;
    game.player.vel = Vec2::default();
    game.player.state = PlayerState::Standing;
    game.player.grounded = true;
    game.camera.y = 100.0;
    game.previous_camera = game.camera;

    let up = InputFrame {
        up: true,
        ..Default::default()
    };
    for _ in 0..31 {
        game.step(&up);
    }
    assert_eq!(game.camera.y, 100.0, "source waits through 31 held ticks");
    game.step(&up);
    assert_eq!(
        game.camera.y, 96.0,
        "the 32nd held tick moves the camera and camera follow keeps it"
    );

    game.step(&InputFrame::default());
    assert_eq!(game.player.data.get("view_count"), None);
    let down = InputFrame {
        down: true,
        ..Default::default()
    };
    for _ in 0..31 {
        game.step(&down);
    }
    assert_eq!(game.camera.y, 96.0);
    game.step(&down);
    assert_eq!(game.camera.y, 100.0);
}

#[test]
fn gem_collection_delay_advances_in_real_simulation() {
    let mut game = flat_game();
    let id = game.world.spawn("oRubyBig", Vec2::new(32.0, 32.0));
    game.world
        .entity_mut(id)
        .unwrap()
        .data
        .insert("gravity".into(), 0.0);
    for _ in 0..19 {
        game.step(&InputFrame::default());
    }
    assert!(game.world.entity(id).is_some());
    for _ in 0..5 {
        game.step(&InputFrame::default());
    }
    assert!(game.world.entity(id).is_none());
    assert!(game.data.get("collect").copied().unwrap_or(0.0) > 0.0 || game.player.money > 0);
}

#[test]
fn lethal_step_snapshots_campaign_stats_before_posthumous_collection() {
    let mut game = flat_game();
    game.player.health = 0.0;
    game.player.money = 50;
    game.data.insert("collect".into(), 150.0);
    game.data.insert("collectCounter".into(), 0.0);
    game.data.insert("kills".into(), 2.0);
    game.data.insert("damsels".into(), 3.0);

    game.step(&InputFrame::default());

    assert_eq!(game.state, RunState::Dead);
    assert_eq!(
        game.player.money, 150,
        "Classic still pays the collection later in this Step"
    );
    assert_eq!(
        game.death_stats_snapshot,
        Some(crate::DeathStatsSnapshot {
            money: 50,
            kills: 2,
            saves: 3,
        })
    );
}

#[test]
fn abyss_death_and_ankh_revival_use_same_integrated_tick() {
    let mut game = flat_game();
    game.player.pos.y = game.world.height as f64 * 16.0 + 32.0;
    game.step(&InputFrame::default());
    assert_eq!(game.state, RunState::Dead);
    let mut game = flat_game();
    game.player.equipment.insert("Ankh".into());
    game.player.pos.y = game.world.height as f64 * 16.0 + 32.0;
    game.step(&InputFrame::default());
    assert_eq!(game.state, RunState::Playing);
    assert_eq!(game.player.health, 4.0);
    assert!(!game.player.has("Ankh"));
    assert_eq!(game.player.pos, game.player.previous_pos);
}
#[test]
fn transition_recreates_carried_weapon_and_applies_rescue_health() {
    let mut game = Game::new(7, RulesPreset::Classic);
    let id = game.world.spawn("oShotgun", game.player.pos);
    game.world.entity_mut(id).unwrap().held = true;
    game.world
        .entity_mut(id)
        .unwrap()
        .data
        .insert("ammo".into(), 17.0);
    game.player.held = Some(id);
    game.flags.insert("carry:oShotgun".into());
    game.flags.insert("damsel_rescued".into());
    game.player.health = 2.0;
    game.next_level();
    assert_eq!(game.player.health, 3.0);
    let held = game.world.entity(game.player.held.unwrap()).unwrap();
    assert_eq!(held.object, "oShotgun");
    assert!(!held.data.contains_key("ammo"));
    assert_eq!(held.value("cost"), 0.);
    assert_eq!(held.value("new"), 0.);
    assert!(held.held);
}

#[test]
fn custom_default_next_level_preserves_none_for_catalog_lookup() {
    let mut game = Game::shell(9, RulesPreset::Classic);
    let level = level::Level::default();
    assert_eq!(level.next_level, "NONE");

    game.load_custom(&level, "first", "");

    assert!(game.flags.contains("default_next_custom:NONE"));
}

#[test]
fn linked_custom_room_clears_exit_clean_solids_before_destroy_callbacks() {
    let level = level::Level::default();
    let mut game = Game::shell(9, RulesPreset::Classic);
    game.load_custom(&level, "first", "");

    // The previous room's exit Animation End sets this global before the
    // host loads the linked custom room.
    game.data.insert("cleanSolids".into(), 1.0);
    game.flags.insert("cleanSolids".into());
    game.continue_custom(&level, "second", "first");

    assert_eq!(game.data.get("cleanSolids"), Some(&0.0));
    assert!(!game.flags.contains("cleanSolids"));

    let frozen = game.world.spawn("oFrozenCaveman", Vec2::new(80.0, 64.0));
    world_events::destroy_frozen_caveman(&mut game, frozen);
    assert!(game.world.entities.iter().any(|entity| {
        entity.alive && entity.object == "oCaveman" && entity.pos == Vec2::new(80.0, 64.0)
    }));
}

#[test]
fn linked_custom_exit_preserves_resources_and_the_carried_weapon() {
    let mut level = level::Level::default();
    level.set_tile(3, 3, '@').unwrap();
    level.set_tile(5, 3, 'X').unwrap();
    for x in 0..level::LEVEL_WIDTH {
        level.set_tile(x, 4, '1').unwrap();
    }
    let mut game = Game::shell(9, RulesPreset::Classic);
    game.load_custom(&level, "first", "");
    game.player.pos = Vec2::new(104.0, 72.0);
    game.player.health = 2.0;
    game.player.bombs = 1.0;
    game.player.ropes = 0.0;
    game.player.money = 700;
    game.player.equipment.insert("Cape".into());
    let id = game.world.spawn("oShotgun", game.player.pos);
    let gun = game.world.entity_mut(id).unwrap();
    gun.held = true;
    gun.data.insert("ammo".into(), 11.0);
    game.player.held = Some(id);
    for _ in 0..3 {
        game.step(&InputFrame {
            up: true,
            ..InputFrame::default()
        });
    }
    assert_eq!(game.state, RunState::Ending);
    assert!(game.flags.contains("carry:oShotgun"));
    let mut next = level.clone();
    next.starting_life = 99;
    next.starting_bombs = 99;
    next.starting_ropes = 99;
    game.continue_custom(&next, "second", "first");
    assert_eq!(
        (game.player.health, game.player.bombs, game.player.ropes),
        (2.0, 1.0, 0.0)
    );
    assert_eq!(game.player.money, 700);
    assert!(game.player.has("Cape"));
    let carried = game.world.entity(game.player.held.unwrap()).unwrap();
    assert_eq!(carried.object, "oShotgun");
    assert!(!carried.data.contains_key("ammo"));
    assert!(!game.flags.contains("carry:oShotgun"));
}

#[test]
fn custom_room_terrain_and_enemy_creates_follow_source_birth_order() {
    let mut game = Game::shell(0, RulesPreset::Classic);
    let mut level = level::Level::default();
    level.set_tile(2, 2, 'p').unwrap();
    level.set_tile(3, 2, '1').unwrap();

    // The Piranha is born in the first map cell and draws its facing before
    // the next cell's Brick runs its variant/content Create rolls.
    let mut expected = game.rng.clone();
    let expected_facing = if expected.range(2) == 0 { -1 } else { 1 };
    expected.chance(1, 10);
    let brick_roll = expected.range(100) + 1;
    if brick_roll >= 30 {
        let mut treasure = false;
        for denominator in [100, 120, 140] {
            if expected.chance(1, denominator) {
                treasure = true;
                break;
            }
        }
        if !treasure && expected.chance(1, 1200) {
            expected.range(19);
        }
    }

    game.load_custom(&level, "create-order", "");
    let piranha = game
        .world
        .entities
        .iter()
        .find(|entity| entity.alive && entity.object == "oPiranha")
        .expect("the custom p tile creates a Piranha");
    assert_eq!(piranha.facing, expected_facing);
    assert_ne!(
        game.rng.state_bits(),
        expected.state_bits(),
        "scrInitLevel continues with boundaries, path generation, and wall setup"
    );

    // Its first Step then creates a Bubble before choosing the next timer,
    // continuing after custom-room SetupWalls and background setup.
    expected = game.rng.clone();
    expected.range(3);
    let expected_bubble_timer = 30 + expected.range(21);
    game.step(&InputFrame::default());
    let piranha = game
        .world
        .entities
        .iter()
        .find(|entity| entity.alive && entity.object == "oPiranha")
        .expect("the Piranha remains in the pool");
    assert_eq!(
        piranha.value("bubble_timer"),
        f64::from(expected_bubble_timer)
    );
    assert_eq!(game.rng.state_bits(), expected.state_bits());
}

#[test]
fn source_custom_setup_builds_boundary_walls_and_autotiles_authored_bricks() {
    let mut game = Game::try_shell(73, RulesPreset::Classic).unwrap();
    game.set_graphics_high(false);
    let mut level = level::Level::default();
    level.set_tile(5, 5, '1').unwrap();

    game.load_custom(&level, "wall-fixture", "");

    let width = game.world.width;
    let brick_index = 6 * width + 6;
    assert_eq!(game.world.tiles[brick_index].object, "oBrick");
    let brick_pos = Vec2::new(6.0 * 16.0 + 8.0, 6.0 * 16.0 + 8.0);
    let brick = game
        .world
        .entities
        .iter()
        .find(|entity| {
            entity.alive && entity.object == "oTerrainMetadata" && entity.pos == brick_pos
        })
        .expect("authored Brick retains terrain metadata");
    assert_eq!(brick.value("terrain_setup_initialized"), 1.0);
    assert_ne!(
        brick.text.get("terrain_sprite").map(String::as_str),
        Some("sBrick"),
        "SetupWalls assigns an edge sprite to an isolated authored Brick"
    );
    assert_eq!(game.world.tiles[0].object, "oBrick");
    assert!(game.world.entities.iter().any(|entity| {
        entity.alive
            && entity.object == "oTerrainMetadata"
            && entity.value("source_boundary") == 1.0
            && entity.pos == Vec2::new(8.0, 8.0)
    }));

    let mut city_named_file = Game::try_shell(74, RulesPreset::Classic).unwrap();
    city_named_file.set_graphics_high(false);
    let mut temple_level = level::Level::default();
    temple_level.set_tile(5, 5, '4').unwrap();
    city_named_file.load_custom(&temple_level, "City of Gold", "");
    let temple_pos = Vec2::new(6.0 * 16.0 + 8.0, 6.0 * 16.0 + 8.0);
    let temple = city_named_file
        .world
        .entities
        .iter()
        .find(|entity| {
            entity.alive && entity.object == "oTerrainMetadata" && entity.pos == temple_pos
        })
        .expect("authored Temple retains terrain metadata");
    assert!(
        temple
            .text
            .get("terrain_sprite")
            .is_some_and(|sprite| sprite.starts_with("sTemple")),
        "custom filenames do not grant the City of Gold world flag"
    );
}

#[test]
fn source_custom_room_projects_create_fields_before_custom_overrides() {
    let mut game = Game::try_shell(17, crate::RulesPreset::Classic).unwrap();
    let mut level = crate::level::Level::default();
    level.set_tile(2, 2, 'c').unwrap();
    level.set_tile(5, 2, 'X').unwrap();
    level.set_tile(8, 2, '!').unwrap();
    level.exit_targets = vec!["next-room".into()];

    game.load_custom(&level, "source-custom-create", "previous-room");

    let chest = game
        .world
        .entities
        .iter()
        .find(|entity| entity.alive && entity.object == "oChest")
        .expect("custom chest was created");
    assert_eq!(chest.text.get("type").map(String::as_str), Some("Chest"));
    assert_eq!(chest.value("active"), 1.0);
    assert_eq!(chest.value("collision_left"), -6.0);
    assert_eq!(chest.value("collision_right"), 6.0);
    assert_eq!(chest.value("yAcc"), 0.2);

    let exit = game
        .world
        .entities
        .iter()
        .find(|entity| entity.alive && entity.object == "oExit")
        .expect("custom exit was created");
    assert_eq!(exit.text.get("type").map(String::as_str), Some("Exit"));
    assert_eq!(
        exit.text.get("leadsTo").map(String::as_str),
        Some("next-room")
    );

    let keeper = game
        .world
        .entities
        .iter()
        .find(|entity| entity.alive && entity.object == "oShopkeeper")
        .expect("custom shopkeeper was created");
    assert_eq!(
        keeper.text.get("type").map(String::as_str),
        Some("Shopkeeper")
    );
    assert_eq!(keeper.value("collision_left"), 2.0);
    assert_eq!(keeper.value("collision_top"), 0.0);
    assert_eq!(keeper.value("collision_right"), 14.0);
    assert_eq!(keeper.value("collision_bottom"), 16.0);
}

#[test]
fn editor_test_load_preserves_real_inventory_while_regular_load_clamps() {
    let mut level = level::Level::default();
    level.author = "UNSAVED AUTHOR".into();
    level.starting_life = 0;
    level.starting_bombs = 120;
    level.starting_ropes = -3;

    let mut regular = Game::shell(4, RulesPreset::Classic);
    regular.load_custom(&level, "regular", "");
    assert_eq!(
        (
            regular.player.health,
            regular.player.bombs,
            regular.player.ropes
        ),
        (1.0, 99.0, 0.0),
        "ordinary loading applies scrLoadLevel inventory clamps"
    );

    let mut editor = Game::shell(4, RulesPreset::Classic);
    editor.load_custom_editor_test(&level, "editor", "", [0.75, 12.9, 1000.25]);
    assert_eq!(
        editor.custom_level_author.as_deref(),
        Some("UNSAVED AUTHOR"),
        "F5 loads author metadata from the editor's test.tmp snapshot"
    );
    assert_eq!(
        (
            editor.player.health,
            editor.player.bombs,
            editor.player.ropes
        ),
        (0.75, 12.9, 1000.25),
        "editor test room assigns real(raw inventory text)"
    );
    editor.damage_player(1);
    assert_eq!(
        editor.player.health, -0.25,
        "real health loses integer damage"
    );
}

#[test]
fn editor_test_fractional_life_below_one_dies_on_player_step() {
    let level = level::Level::default();
    let mut game = Game::shell(4, RulesPreset::Classic);
    game.load_custom_editor_test(&level, "editor", "", [0.75, 4.0, 4.0]);
    game.flags.insert("editor_test".into());

    game.step(&InputFrame::default());

    assert_eq!(game.state, RunState::Dead);
    assert_eq!(game.player.health, 0.0);
    assert!(
        game.events
            .iter()
            .any(|event| matches!(event, GameEvent::Died))
    );
}

#[test]
fn editor_test_fractional_life_below_one_uses_ankh_before_death() {
    let level = level::Level::default();
    let mut game = Game::shell(4, RulesPreset::Classic);
    game.load_custom_editor_test(&level, "editor", "", [0.75, 4.0, 4.0]);
    game.flags.insert("editor_test".into());
    game.player.equipment.insert("Ankh".into());

    game.step(&InputFrame::default());

    assert_eq!(game.state, RunState::Playing);
    assert_eq!(game.player.health, 4.0);
    assert!(!game.player.has("Ankh"));
}

#[test]
fn editor_test_starting_life_of_one_does_not_trip_fractional_death_threshold() {
    let level = level::Level::default();
    let mut game = Game::shell(4, RulesPreset::Classic);
    game.load_custom_editor_test(&level, "editor", "", [1.0, 4.0, 4.0]);
    game.flags.insert("editor_test".into());

    game.step(&InputFrame::default());

    assert_eq!(game.state, RunState::Playing);
    assert_eq!(game.player.health, 1.0);
}

#[test]
fn completed_exit_recreates_source_controller_and_moves_in_linked_room() {
    use characters::Character;
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        for character in [Character::Explorer, Character::Damsel, Character::TunnelMan] {
            for custom in [true, false] {
                let mut first = level::Level::default();
                first.set_tile(6, 7, '@').unwrap();
                first.set_tile(7, 7, 'X').unwrap();
                for x in 0..level::LEVEL_WIDTH {
                    first.set_tile(x, 8, '1').unwrap();
                }
                // Keep the exact original seed. Generated campaign rooms
                // need a fresh character controller, but do not promise
                // the authored linked room's broad movement corridor.
                let mut game = Game::shell(8, rules);
                characters::apply(&mut game, character);
                game.load_custom(&first, "first", "");
                if !custom {
                    game.flags.remove("custom");
                    game.flags.remove("custom_level");
                }
                for _ in 0..60 {
                    game.step(&InputFrame {
                        right: true,
                        up: true,
                        ..Default::default()
                    });
                    if game.state == RunState::Ending {
                        break;
                    }
                }
                assert!(game.player.is_exiting(), "{rules:?}/{character:?}/{custom}");
                for _ in 0..1_000 {
                    if game.state == RunState::Transition {
                        break;
                    }
                    game.step(&InputFrame {
                        start_pressed: true,
                        ..Default::default()
                    });
                }
                assert_eq!(game.state, RunState::Transition);
                assert_eq!(
                    game.ending.as_ref().unwrap().stage,
                    ending::EndingStage::Complete
                );
                let inventory = (
                    game.player.health,
                    game.player.bombs,
                    game.player.ropes,
                    game.player.money,
                    game.player.equipment.clone(),
                );
                if custom {
                    let mut next = first.clone();
                    next.set_tile(6, 7, '0').unwrap();
                    next.set_tile(7, 7, '0').unwrap();
                    next.set_tile(15, 7, '@').unwrap();
                    next.exit_targets = vec!["first".into()];
                    game.continue_custom(&next, "second", "first");
                } else {
                    game.next_level();
                }
                // Literal characterCreateEvent + oPlayer1 Create/reset
                // contract, independent of collision-scene headroom.
                assert_eq!(game.state, RunState::Playing);
                assert!(game.ending.is_none());
                assert_eq!(game.level_tick, 0);
                assert_eq!(game.player.pos, game.world.entrance);
                assert_eq!(game.player.previous_pos, game.world.entrance);
                assert_eq!(game.player.vel, Vec2::default());
                assert_eq!(game.player.state, crate::PlayerState::Falling);
                assert_eq!(game.player.facing, 1);
                assert!(!game.player.grounded);
                assert!(game.player.engine_active);
                assert_eq!(game.player.data.get("active"), Some(&1.));
                assert!(!game.player.is_exiting());
                assert!(!game.player.is_stunned());
                assert_eq!(game.player.stun, 0);
                assert_eq!(game.player.attack_timer, 0);
                assert_eq!(game.player.invincible, 0);
                assert_eq!(game.player.animation, 0.);
                assert!(game.player.held.is_none());
                assert!(game.player.pickup_item_type.is_empty());
                assert_eq!(
                    game.player.sprite,
                    match character {
                        Character::Explorer => "sStandLeft",
                        Character::Damsel => "sDamselLeft",
                        Character::TunnelMan => "sTunnelLeft",
                    }
                );
                assert_eq!(
                    game.player.bounds(),
                    Rect::new(
                        game.world.entrance.x - 5.,
                        game.world.entrance.y - 8.,
                        10.,
                        16.
                    )
                );
                assert_eq!(
                    (
                        game.player.health,
                        game.player.bombs,
                        game.player.ropes,
                        game.player.money,
                        game.player.equipment.clone()
                    ),
                    inventory
                );
                if !custom {
                    // Current campaign construction/traversal has its own
                    // proof. Do not choose a passing seed/alter geometry to
                    // force this controller-reset test's old corridor.
                    continue;
                }
                // characterCreateEvent sets the upright platform mask to
                // (-5,-8,5,8). This corridor covers its six-tick held-jump
                // sweep; select and assert geometry before exercising the
                // controller, rather than selecting on movement outcomes.
                let entrance = game.world.entrance;
                assert!(
                    !game.world.collides_except(
                        Rect::new(entrance.x - 6., entrance.y - 40., 40., 48.),
                        0,
                    ),
                    "continued entrance headroom: {rules:?}/{character:?}/{custom}"
                );
                for offset in -5..=33 {
                    assert!(
                        game.world.tiles_point(
                            Vec2::new(entrance.x + f64::from(offset), entrance.y + 8.),
                            "oSolid",
                        ),
                        "continued entrance floor: {rules:?}/{character:?}/{custom}/{offset}"
                    );
                }
                for _ in 0..60 {
                    game.step(&InputFrame::default());
                    if game.player.grounded {
                        break;
                    }
                }
                assert!(game.player.grounded, "{rules:?}/{character:?}/{custom}");
                let start = game.player.pos;
                for tick in 0..6 {
                    game.step(&InputFrame {
                        right: true,
                        jump: true,
                        jump_pressed: tick == 0,
                        ..Default::default()
                    });
                }
                assert!(
                    game.player.pos.x > start.x + 4.,
                    "continued player did not move: {rules:?}/{character:?}/{custom}: {:?}",
                    game.player
                );
                assert!(
                    game.player.vel.y < 0. && game.player.pos.y < start.y,
                    "continued player did not jump: {rules:?}/{character:?}/{custom}"
                );
            }
        }
    }
}

#[test]
fn linked_rooms_do_not_reuse_an_old_entity_traps_fired_state() {
    let mut level = level::Level::default();
    level.set_tile(4, 4, '@').unwrap();
    level.set_tile(2, 4, '>').unwrap();
    for x in 0..level::LEVEL_WIDTH {
        level.set_tile(x, 5, '1').unwrap();
    }
    let mut game = Game::shell(10, RulesPreset::Classic);
    game.load_custom(&level, "first", "");
    game.player.vel.x = 1.0;
    game.step(&InputFrame::default());
    let fired_key = game
        .data
        .iter()
        .find_map(|(key, value)| {
            (key.starts_with("hazard_entity:") && key.ends_with(":fired") && *value == 1.0)
                .then(|| key.clone())
        })
        .expect("first room's aligned arrow trap fires");
    game.continue_custom(&level, "second", "first");
    assert!(!game.data.contains_key(&fired_key));
    game.player.vel.x = 1.0;
    game.step(&InputFrame::default());
    assert_eq!(game.data.get(&fired_key), Some(&1.0));
}

#[test]
fn linked_custom_continuation_applies_one_kiss_for_multiple_rescues() {
    let mut level = level::Level::default();
    level.set_tile(3, 3, '@').unwrap();
    level.set_tile(5, 3, 'X').unwrap();
    for x in 0..level::LEVEL_WIDTH {
        level.set_tile(x, 4, '1').unwrap();
    }
    let mut game = Game::shell(11, RulesPreset::Classic);
    game.load_custom(&level, "first", "");
    game.player.pos = Vec2::new(104.0, 72.0);
    game.player.health = 2.0;
    for _ in 0..2 {
        let damsel = game.world.spawn("oDamsel", game.player.pos);
        game.world.entity_mut(damsel).unwrap().held = true;
        game.player.held = Some(damsel);
        game.step(&InputFrame::default());
    }
    assert_eq!(game.data["pending_damsel_kisses"], 2.0);
    game.step(&InputFrame {
        up: true,
        ..Default::default()
    });
    assert_eq!(game.state, RunState::Ending);
    game.continue_custom(&level, "second", "first");
    assert_eq!(game.player.health, 3.0);
    assert!(!game.data.contains_key("pending_damsel_kisses"));
    game.continue_custom(&level, "third", "second");
    assert_eq!(game.player.health, 3.0);
}

#[test]
fn lethal_contact_keeps_corpse_physics_and_actor_clocks_running() {
    let mut game = flat_game();
    game.player.health = 1.0;
    let arrow = game.world.spawn("oArrow", Vec2::new(24.0, 40.0));
    game.world.entity_mut(arrow).unwrap().vel.x = 8.0;
    let rock = game.world.spawn("oRock", Vec2::new(160.0, 24.0));
    for _ in 0..4 {
        game.step(&InputFrame::default());
        if game.state == RunState::Dead {
            break;
        }
    }
    assert_eq!(game.state, RunState::Dead);
    assert_eq!(
        game.events
            .iter()
            .filter(|event| matches!(event, GameEvent::Died))
            .count(),
        1
    );
    let dead_pos = game.player.pos;
    let age = game.world.entity(rock).unwrap().age;
    let tick = game.tick;
    for _ in 0..8 {
        game.step(&InputFrame::default());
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
    }
    assert_ne!(game.player.pos, dead_pos);
    assert_eq!(game.world.entity(rock).unwrap().age, age + 8);
    assert_eq!(game.tick, tick + 8);
    assert_eq!(game.data.get("death_ticks"), Some(&8.0));
    game.step(&InputFrame {
        attack_pressed: true,
        ..InputFrame::default()
    });
    // Source game-over reveal is an independent controller, not the
    // elapsed corpse-physics clock. The first action skips its reveal.
    assert_eq!(game.data.get("death_ticks"), Some(&9.0));
    assert_eq!(game.game_over.draw_status, 3);
}

#[test]
fn authored_title_and_scores_restore_selected_character_life_without_using_ankh() {
    for room in [hub::HubKind::Title, hub::HubKind::Scores] {
        for character in [
            characters::Character::Explorer,
            characters::Character::Damsel,
            characters::Character::TunnelMan,
        ] {
            let mut game = Game::shell(7, RulesPreset::Classic);
            characters::apply(&mut game, character);
            game.load_hub(room);
            game.player.health = 0.0;
            game.player.state = PlayerState::Dead;
            game.state = RunState::Dead;
            game.player.equipment.insert("Ankh".into());
            game.data.insert("death_ticks".into(), 100.);
            game.step(&InputFrame::default());
            assert_eq!(game.state, RunState::Playing, "{room:?}/{character:?}");
            assert_eq!(
                game.player.health,
                if character == characters::Character::TunnelMan {
                    2.0
                } else {
                    4.0
                }
            );
            assert_ne!(game.player.state, PlayerState::Dead);
            assert!(game.player.has("Ankh"));
            assert!(!game.data.contains_key("death_ticks"));
        }
    }
}

#[test]
fn challenge_death_attack_reveals_then_routes_to_its_scores_door() {
    for (kind, start) in [
        (hub::HubKind::Sun, 1),
        (hub::HubKind::Moon, 2),
        (hub::HubKind::Stars, 3),
    ] {
        let mut game = Game::shell(7, RulesPreset::Classic);
        game.load_hub(kind);
        // A controlled terminal explosion supplies the same fatal hazard
        // path without depending on a seed's later challenge spawn RNG.
        let blast = game.world.spawn("oExplosion", game.player.pos);
        items::init_entity(game.world.entity_mut(blast).unwrap());
        game.world.entity_mut(blast).unwrap().timer = 1;
        game.step(&InputFrame::default());
        assert_eq!(game.state, RunState::Dead, "{kind:?}");
        let action = InputFrame {
            attack_pressed: true,
            ..Default::default()
        };
        game.step(&action);
        assert_eq!(game.state, RunState::Dead);
        assert_eq!(game.game_over.draw_status, 3);
        assert_eq!(game.game_over.money_count, game.player.money);
        game.step(&action);
        assert_eq!(game.state, RunState::Transition);
        assert!(game.flags.contains(&format!("scores_start:{start}")));
        assert_eq!(
            game.game_over.destination,
            Some(progression::GameOverDestination::Scores)
        );
        assert!(game.flags.contains("reset_run_on_hub"));
    }
}

#[test]
fn authored_title_rope_exit_begins_climbing_dummy_before_credits() {
    let mut game = Game::shell(7, RulesPreset::Classic);
    game.load_hub(hub::HubKind::Title);
    game.step(&InputFrame {
        up: true,
        jump: true,
        jump_pressed: true,
        ..Default::default()
    });
    for _ in 0..220 {
        game.step(&InputFrame {
            up: true,
            ..Default::default()
        });
        if game.state == RunState::Ending {
            break;
        }
    }
    let ending = game.ending.as_ref().expect("authored title rope can exit");
    assert_eq!(ending.kind, ending::EndingKind::TitleCredits);
    assert_eq!(ending.stage, ending::EndingStage::Exit);
    assert_eq!(game.world.name, "rTitle");
    let dummy = game
        .world
        .entities
        .iter()
        .find(|entity| entity.object == "oPDummy5")
        .unwrap();
    assert!(dummy.pos.y < 32.);
    assert_eq!(dummy.vel.y, -1.);
    assert_eq!(game.player.data["active"], 0.);
    assert!(!game.player.engine_active);
    assert!(
        !game
            .dispatcher
            .active_order
            .contains(&dispatcher::Instance::Player)
    );

    for _ in 0..120 {
        if game.world.name == "rCredits1" {
            break;
        }
        game.step(&InputFrame::default());
    }
    assert_eq!(
        game.world.name, "rCredits1",
        "natural title rope ascent must continue through the fade into credits"
    );
    assert_eq!(
        game.ending.as_ref().unwrap().stage,
        ending::EndingStage::Credits
    );
}

#[test]
fn source_record_clock_uses_source_units_and_excludes_hubs_and_dead_ticks() {
    let mut game = flat_game();
    for _ in 0..34 {
        game.step(&InputFrame::default());
    }
    assert_eq!(game.source_elapsed_ms(), 1020);
    assert_eq!(game.source_elapsed_seconds(), 1);
    game.player.health = 0.0;
    game.player.state = PlayerState::Dead;
    game.state = RunState::Dead;
    for _ in 0..8 {
        game.step(&InputFrame::default());
    }
    assert_eq!(game.source_elapsed_ms(), 1020);
    game.load_hub(hub::HubKind::Title);
    let before = game.source_elapsed_ms();
    for _ in 0..8 {
        game.step(&InputFrame::default());
    }
    assert_eq!(game.source_elapsed_ms(), before);
}

#[test]
fn source_clock_counts_alive_start_fatal_frame_then_freezes_during_dead_world_ticks() {
    let mut game = flat_game();
    for _ in 0..3 {
        game.step(&InputFrame::default());
    }
    assert_eq!(game.source_elapsed_ms(), 90);
    let blast = game.world.spawn("oExplosion", game.player.pos);
    items::init_entity(game.world.entity_mut(blast).unwrap());
    game.world.entity_mut(blast).unwrap().timer = 1;
    game.step(&InputFrame::default());
    assert_eq!(game.state, RunState::Dead);
    assert_eq!(game.data["time"], 120.);
    assert_eq!(game.data["xtime"], 120.);
    let run_time = game.data["time"];
    let room_time = game.data["xtime"];
    let tick = game.tick;
    for _ in 0..5 {
        game.step(&InputFrame::default());
    }
    assert_eq!(game.data["time"], run_time);
    assert_eq!(game.data["xtime"], room_time);
    assert_eq!(game.tick, tick + 5);
}

#[test]
fn source_transition_recomputes_no_dark_from_completed_room_seconds() {
    for (elapsed_ms, expected_no_dark) in [
        (20_999.0, true),
        (21_000.0, false),
        (60_000.0, true),
        (80_999.0, true),
        (81_000.0, false),
    ] {
        let mut game = Game::new(17, RulesPreset::Classic);
        game.data.insert("xtime".into(), elapsed_ms);

        game.next_level();

        assert_eq!(
            game.flags.contains("no_dark_level"),
            expected_no_dark,
            "completed room xtime={elapsed_ms}ms"
        );
        assert_eq!(game.data["xtime"], 0.0, "oLevel Create resets xtime");
    }
}

#[test]
fn editor_playtest_returns_after_exit_animation_without_transition_or_bonus() {
    let mut game = flat_game();
    game.flags.insert("custom".into());
    game.flags.insert("custom_level".into());
    game.flags.insert("editor_test".into());
    game.flags.insert("damsel_rescued".into());
    game.flags.insert("unlock_tunnel_man".into());
    game.data.insert("pending_damsel_kisses".into(), 1.);
    game.data.insert("damsels".into(), 1.);
    game.data.insert("xdamsels".into(), 1.);
    game.player.health = 2.0;
    game.player.bombs = 1.0;
    game.player.ropes = 2.0;
    game.player.money = 125;
    game.player.equipment.insert("Jetpack".into());
    game.world.name = "editor fixture".into();
    let rng = game.rng.state_bits();
    game.world.spawn("oExit", Vec2::new(32., 32.));
    game.step(&InputFrame {
        up: true,
        ..Default::default()
    });
    assert_eq!(game.state, RunState::Ending);
    for _ in 0..32 {
        game.step(&InputFrame::default());
        if game.state != RunState::Ending {
            break;
        }
    }
    assert_eq!(game.state, RunState::Transition);
    assert!(game.ending.is_none());
    assert_eq!(game.world.name, "editor fixture");
    assert_eq!(game.rng.state_bits(), rng);
    assert_eq!(
        (game.player.health, game.player.bombs, game.player.ropes),
        (4., 4., 4.)
    );
    assert_eq!(game.player.money, 0);
    assert!(game.player.equipment.is_empty());
    assert_eq!(game.data["pending_damsel_kisses"], 0.);
    assert_eq!(game.data["damsels"], 0.);
    assert_eq!(game.data["xdamsels"], 0.);
    assert!(!game.flags.contains("damsel_rescued"));
    assert!(game.flags.contains("editor_test"));
    assert!(game.flags.contains("unlock_tunnel_man"));
    assert!(!game.events.contains(&GameEvent::Won));
}

#[test]
fn standing_up_ending_advances_on_entry_frame_and_freezes_at_source_960ms() {
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        for character in [
            characters::Character::Explorer,
            characters::Character::Damsel,
            characters::Character::TunnelMan,
        ] {
            let mut game = flat_game();
            game.rules = rules;
            characters::apply(&mut game, character);
            game.world.spawn("oXEnd", Vec2::new(32., 32.));
            game.step(&InputFrame {
                up: true,
                ..Default::default()
            });
            assert_eq!(game.state, RunState::Ending);
            assert_eq!(game.player.animation, 0.5);
            assert_eq!(game.ending.as_ref().unwrap().stage_tick, 1);
            assert_eq!(game.source_elapsed_ms(), 30);
            for _ in 1..31 {
                game.step(&InputFrame::default());
                assert_eq!(
                    game.ending.as_ref().unwrap().stage,
                    ending::EndingStage::Exit
                );
            }
            game.step(&InputFrame::default());
            assert_eq!(
                game.ending.as_ref().unwrap().stage,
                ending::EndingStage::Chamber
            );
            assert_eq!(game.tick, 32);
            assert_eq!(game.source_elapsed_ms(), 960);
            game.step(&InputFrame::default());
            assert_eq!(game.source_elapsed_ms(), 960);
        }
    }
}
#[test]
fn exit_animation_keeps_live_world_and_source_clock_running_then_changes_rooms() {
    let mut game = flat_game();
    game.world.spawn("oExit", Vec2::new(32., 32.));
    let rock = game.world.spawn("oRock", Vec2::new(88., 16.));
    game.step(&InputFrame {
        up: true,
        ..Default::default()
    });
    assert_eq!(game.state, RunState::Ending);
    assert_eq!(
        game.ending.as_ref().unwrap().stage,
        ending::EndingStage::Exit
    );
    let player_pos = game.player.pos;
    let world_pos = game.world.entity(rock).unwrap().pos;
    let world_age = game.world.entity(rock).unwrap().age;
    let tick = game.tick;
    let elapsed = game.source_elapsed_ms();
    let sprite_phase = game.player.animation;
    for _ in 0..3 {
        game.step(&InputFrame {
            left: true,
            jump: true,
            attack_pressed: true,
            ..Default::default()
        });
    }
    assert_eq!(
        game.player.pos, player_pos,
        "inactive exit controller ignores movement"
    );
    assert_ne!(
        game.world.entity(rock).unwrap().pos,
        world_pos,
        "source world remains live"
    );
    assert_eq!(game.world.entity(rock).unwrap().age, world_age + 3);
    assert_eq!(game.tick, tick + 3, "one source tick per live exit step");
    assert_eq!(game.source_elapsed_ms(), elapsed + 90);
    assert_eq!(game.player.animation, sprite_phase + 1.5);
    for _ in 0..32 {
        game.step(&InputFrame::default());
        if game.ending.as_ref().unwrap().stage != ending::EndingStage::Exit {
            break;
        }
    }
    assert_eq!(
        game.ending.as_ref().unwrap().stage,
        ending::EndingStage::Transition
    );
    assert_eq!(game.world.name, "rTransition1");
    assert!(
        game.world
            .entity(rock)
            .is_none_or(|entity| entity.object != "oRock"),
        "activation must not restore old level instances into its successor room"
    );
}

#[test]
fn authored_tutorial_exit_clears_run_at_transition_entry_then_starts_level_one() {
    for character in [
        characters::Character::Explorer,
        characters::Character::Damsel,
        characters::Character::TunnelMan,
    ] {
        let mut game = Game::shell(71, RulesPreset::Classic);
        characters::apply(&mut game, character);
        game.start_from_hub(true, 1);
        game.flags.extend([
            "first_time".into(),
            "unlock_sun".into(),
            "shortcut_5".into(),
        ]);
        game.data.insert("tunnel1_remaining".into(), 12345.);
        game.data.insert("best_mini1".into(), 47.);
        game.lifetime_stats.total_chests = 17;
        game.flags.insert("used_shortcut".into());
        game.flags.insert("low_graphics".into());
        game.player.health = 1.0;
        game.player.money = 1234;
        game.player.equipment.insert("Jetpack".into());
        game.data.insert("kills".into(), 3.);
        game.data.insert("kali_punish".into(), 2.);
        game.data.insert("pending_damsel_kisses".into(), 2.);
        // Controlled placement on the original ordinary exit's supported
        // floor; its authored door, terrain, and animation are untouched.
        game.player.pos = Vec2::new(56., 248.);
        game.player.previous_pos = game.player.pos;
        for _ in 0..5 {
            game.step(&InputFrame::default());
        }
        assert!(game.player.grounded);
        game.step(&InputFrame {
            up: true,
            ..Default::default()
        });
        assert_eq!(game.state, RunState::Ending);
        assert_eq!(
            game.ending.as_ref().unwrap().stage,
            ending::EndingStage::Exit
        );
        assert_eq!(game.player.money, 1234, "reset must wait for Animation End");
        assert!(game.flags.contains("tutorial"));
        for _ in 0..100 {
            game.step(&InputFrame::default());
            if game.world.name == "rTransition1" {
                break;
            }
        }
        assert_eq!(game.world.name, "rTransition1");
        let transition = game.ending.as_ref().unwrap();
        assert_eq!(transition.stage, ending::EndingStage::Transition);
        assert_eq!(transition.completed_level, 0);
        assert_eq!(transition.source_time_ms, 0);
        assert_eq!(transition.level_time_ms, 0);
        assert_eq!(transition.level_money(), 0);
        assert_eq!(game.data["next_level"], 1.);
        assert_eq!(game.data["time"], 0.);
        assert_eq!(game.data["kills"], 0.);
        assert_eq!(game.player.money, 0);
        assert!(game.player.equipment.is_empty());
        let inventory = if character == characters::Character::TunnelMan {
            (2.0, 0.0, 0.0)
        } else {
            (4.0, 4.0, 4.0)
        };
        assert_eq!(
            (game.player.health, game.player.bombs, game.player.ropes),
            inventory
        );
        assert_eq!(characters::selected(&game), character);
        assert!(!game.flags.contains("tutorial"));
        assert!(!game.flags.contains("first_time"));
        assert!(game.flags.contains("onboarding_consumed"));
        assert!(
            game.flags.contains("used_shortcut"),
            "scrClearGlobals preserves this independent flag"
        );
        assert!(game.flags.contains("low_graphics"));
        assert!(game.flags.contains("unlock_sun"));
        assert!(game.flags.contains("shortcut_5"));
        assert_eq!(game.data["tunnel1_remaining"], 12345.);
        assert_eq!(game.data["best_mini1"], 47.);
        assert_eq!(game.lifetime_stats.total_chests, 17);
        assert!(
            !game
                .world
                .entities
                .iter()
                .any(|e| matches!(e.object.as_str(), "oDamselKiss" | "oBall2" | "oChain2"))
        );
        // Original Attack first hurries, then a new edge continues after
        // the source tally completes. No injected Ending state is used.
        for tick in 0..300 {
            game.step(&InputFrame {
                attack_pressed: tick % 2 == 0,
                ..Default::default()
            });
            if game.state == RunState::Transition {
                break;
            }
        }
        assert_eq!(game.state, RunState::Transition);
        assert!(
            !game
                .flags
                .iter()
                .any(|flag| flag.starts_with("hub_destination:"))
        );
        game.next_level();
        assert_eq!(game.world.level, 1);
        assert_eq!(game.state, RunState::Playing);
        assert!(!game.flags.contains("hub"));
        assert_eq!(
            (game.player.health, game.player.bombs, game.player.ropes),
            inventory
        );
    }
}

#[test]
fn authored_tutorial_manual_return_door_still_selects_title() {
    let mut game = Game::tutorial(72, RulesPreset::Classic);
    for _ in 0..5 {
        game.step(&InputFrame::default());
    }
    assert_eq!(game.player.pos, Vec2::new(24., 72.));
    assert!(game.player.grounded);
    game.step(&InputFrame {
        up: true,
        ..Default::default()
    });
    for _ in 0..100 {
        game.step(&InputFrame::default());
        if game.state == RunState::Transition {
            break;
        }
    }
    assert!(game.flags.contains("hub_destination:title"));
    assert!(game.flags.contains("title_start:3"));
    assert_ne!(game.world.name, "rTransition1");
    game.load_hub(hub::HubKind::Title);
    assert_eq!(game.world.name, "rTitle");
    assert_eq!(game.player.pos, Vec2::new(344., 184.));
}

#[test]
fn hub_started_moai_suppresses_a_second_moai_at_level_ten() {
    // scrLevelGen.gml:214-221 sets madeMoai during level generation;
    // GameMaker shortcuts can enter level 9 directly from the hub.
    let mut game = Game::shell(11, RulesPreset::Classic);
    game.start_from_hub(false, 9);
    assert_eq!(game.world.level, 9);
    assert!(
        game.world
            .entities
            .iter()
            .any(|e| e.alive && e.object == "oMoai")
    );
    assert!(game.flags.contains("made_moai"));

    game.data.insert("next_level".into(), 10.0);
    game.next_level();
    assert_eq!(game.world.level, 10);
    assert!(
        !game
            .world
            .entities
            .iter()
            .any(|e| e.alive && e.object == "oMoai")
    );
}

#[test]
fn forced_moai_request_is_consumed_after_its_room_generation() {
    let mut game = Game::shell(0, RulesPreset::Classic);
    game.data.insert("next_level".into(), 9.0);
    game.flags.insert("moai".into());

    game.next_level();

    assert_eq!(game.world.level, 9);
    assert!(
        game.world
            .entities
            .iter()
            .any(|e| e.alive && e.object == "oMoai")
    );
    assert!(game.flags.contains("made_moai"));
    assert!(!game.flags.contains("moai"));

    game.data.insert("next_level".into(), 10.0);
    game.next_level();

    assert_eq!(game.world.level, 10);
    assert!(
        !game
            .world
            .entities
            .iter()
            .any(|e| e.alive && e.object == "oMoai")
    );
}

#[test]
fn city_of_gold_transition_preserves_selected_sacrifice_alarm_chain() {
    let mut game = Game::new(3, RulesPreset::Classic);
    game.world.level = 14;
    game.flags.insert("city_of_gold".into());
    // This is the outgoing room's per-room value. next_level must clear it
    // before generating the target, then publish the target's fresh roll.
    game.flags.insert("sacrificePit".into());

    game.next_level();

    assert_eq!(game.world.level, 15);
    assert_eq!(game.world.name, "City of Gold");
    assert_eq!(
        game.world.source_room_path,
        Some([
            [2, 1, 0, 7],
            [2, 0, 0, 8],
            [3, 1, 2, 6],
            [0, 0, 3, 9],
            [0, 0, 0, 0],
        ])
    );
    assert!(game.flags.contains("sacrifice_pit"));
    assert!(!game.flags.contains("sacrificePit"));
    assert_eq!(game.player.alarms[0], 10);

    player::alarm(&mut game, 0);
    assert_eq!(game.player.alarms[1], 210);
    player::alarm(&mut game, 1);
    assert_eq!(game.player.alarms[4], 210);
}
