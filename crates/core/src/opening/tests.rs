use super::*;
use crate::RulesPreset;
use crate::hub;
fn title() -> Game {
    let mut game = Game::shell(7, RulesPreset::Classic);
    game.flags.insert("first_time".into());
    game.flags.insert("title_start:0".into());
    game.load_hub(hub::HubKind::Title);
    game
}

#[test]
fn intro_applies_night_sprites_to_tile_backed_desert_layers() {
    let mut game = Game::shell(7, RulesPreset::Classic);
    begin_intro(&mut game);

    let mut counts = [0usize; 2];
    for metadata in game
        .world
        .entities
        .iter()
        .filter(|entity| entity.object == "oTerrainMetadata")
    {
        let x = (metadata.pos.x / 16.0).floor() as i32;
        let y = (metadata.pos.y / 16.0).floor() as i32;
        let Some(tile) = game.world.tile(x, y) else {
            continue;
        };
        let expected = match tile.object.as_str() {
            "oDesert" => {
                counts[0] += 1;
                "sDesertNight"
            }
            "oDesert2" => {
                counts[1] += 1;
                "sDesertNight2"
            }
            _ => continue,
        };
        assert_eq!(
            metadata.text.get("terrain_sprite").map(String::as_str),
            Some(expected)
        );
    }
    assert!(counts[0] > 0, "the intro has a tile-backed oDesert row");
    assert!(counts[1] > 0, "the intro has a tile-backed oDesert2 row");
    assert!(
        game.world
            .entities
            .iter()
            .any(|entity| { entity.object == "oDesertTop" && entity.sprite == "sDesertTopNight" })
    );
}
#[test]
fn input_skipped_intro_captures_draw_before_animation_and_clears_old_room_view() {
    let mut game = Game::shell(7, RulesPreset::Classic);
    game.capture_draw_view();
    begin_intro(&mut game);
    assert!(game.draw_view.is_none());
    game.step(&InputFrame {
        attack_pressed: true,
        ..Default::default()
    });
    for _ in 0..20 {
        if game.world.entities.iter().any(|e| e.object == "oPDummy3") {
            break;
        }
        game.step(&InputFrame::default());
    }
    let live = game
        .world
        .entities
        .iter()
        .find(|e| e.object == "oPDummy3")
        .unwrap();
    let drawn = game.presentation().world.entity(live.id).unwrap();
    assert_eq!(drawn.pos, live.pos);
    assert_eq!(drawn.animation, 0.);
    assert_eq!(live.animation, 0.6);
    assert_eq!(game.presentation().camera, game.camera);
    assert_eq!(
        game.presentation().opening.as_ref().unwrap().fade_level,
        game.opening.as_ref().unwrap().fade_level
    );
    assert!(game.presentation().draw_view.is_none());
    begin_title(&mut game, 0);
    assert!(game.draw_view.is_none());
    game.capture_draw_view();
    begin_title(&mut game, 2);
    assert!(game.draw_view.is_none());
}

#[test]
fn intro_camera_uses_rintro_128px_deadzone_and_room_clamp() {
    let mut game = Game::shell(7, RulesPreset::Classic);
    begin_intro(&mut game);
    game.step(&InputFrame {
        attack_pressed: true,
        ..Default::default()
    });
    for _ in 0..30 {
        if game.world.entities.iter().any(|e| e.object == "oPDummy3") {
            break;
        }
        game.step(&InputFrame::default());
    }
    let id = game
        .world
        .entities
        .iter()
        .find(|e| e.object == "oPDummy3")
        .expect("skipping the intro reveals its travelling dummy")
        .id;

    // The source camera stays at zero through x=192, then keeps the
    // dummy at screen x=192 until it reaches the room's right clamp.
    game.world.entity_mut(id).unwrap().pos.x = 190.0;
    game.camera = Vec2::new(0.0, 0.0);
    game.step(&InputFrame::default());
    assert_eq!(game.world.entity(id).unwrap().pos.x, 192.0);
    assert_eq!(game.camera.x, 0.0);

    game.step(&InputFrame::default());
    assert_eq!(game.world.entity(id).unwrap().pos.x, 194.0);
    assert_eq!(game.camera.x, 2.0);

    // At x=904 the deadzone would request camera x=712, but rIntro is
    // only 960 pixels wide, so Classic clamps the view to x=640.
    game.world.entity_mut(id).unwrap().pos.x = 902.0;
    game.step(&InputFrame::default());
    assert_eq!(game.world.entity(id).unwrap().pos.x, 904.0);
    assert_eq!(game.camera.x, 640.0);
}
#[test]
fn title_source_alarms_precede_live_player_and_ignore_movement() {
    let mut game = title();
    assert_eq!(game.opening.as_ref().unwrap().stage, 0);
    assert_eq!(
        game.opening.as_ref().unwrap().previous_darkness,
        game.opening.as_ref().unwrap().darkness
    );
    assert_eq!(
        game.opening.as_ref().unwrap().previous_fade_level,
        game.opening.as_ref().unwrap().fade_level
    );
    assert_eq!(
        game.world
            .entities
            .iter()
            .filter(|e| e.object == "oFlare")
            .count(),
        0
    );
    let mut ignites = 0;
    for tick in 1..=270 {
        let previous_darkness = game.opening.as_ref().unwrap().darkness;
        game.step(&InputFrame {
            left: true,
            jump: true,
            up: true,
            ..Default::default()
        });
        let state = game
            .opening
            .as_ref()
            .expect("source player has not arrived");
        assert_eq!(state.previous_darkness, previous_darkness);
        assert!(!state.player_present);
        assert_eq!(
            state.stage,
            if tick < 50 {
                0
            } else if tick < 149 {
                1
            } else if tick < 218 {
                2
            } else {
                3
            }
        );
        match tick {
            50 => assert_eq!(state.alarms[1], 99),
            149 => assert_eq!(state.alarms[2], 69),
            218 => assert_eq!(state.alarms[3], 49),
            267 => assert!(state.can_pause),
            _ => {}
        }
        assert_eq!(state.can_pause, tick >= 267);
        assert_eq!(game.camera, Vec2::new(320., 0.));
        assert_eq!(game.player.data.get("hidden"), Some(&1.));
        ignites += game
            .events
            .iter()
            .filter(|event| matches!(event,crate::GameEvent::Sound{name,..} if name=="sndIgnite"))
            .count();
    }
    assert_eq!(ignites, 1);
    assert_eq!(
        game.world
            .entities
            .iter()
            .filter(|e| e.object == "oPDummy4")
            .count(),
        1
    );
    assert_eq!(
        game.world
            .entities
            .iter()
            .find(|e| e.object == "oPDummy4")
            .unwrap()
            .pos,
        Vec2::new(600., -26.)
    );
    for _ in 0..150 {
        if game.opening.is_none() {
            break;
        }
        game.step(&InputFrame::default());
    }
    assert!(game.opening.is_none());
    assert_eq!(game.player.pos, Vec2::new(600., 184.));
    assert_eq!(game.player.facing, -1);
    assert_eq!(game.player.data.get("active"), Some(&1.));
    assert!(game.flags.contains("first_time"));
    assert!(!game.world.entities.iter().any(|e| e.object == "oHintHand"));
    for _ in 0..4 {
        game.step(&InputFrame {
            left: true,
            ..Default::default()
        });
    }
    assert!(game.player.pos.x < 600.);
}

#[test]
fn title_pause_waits_until_the_authored_player_instance_arrives() {
    let mut game = title();
    for _ in 0..267 {
        game.step(&InputFrame::default());
    }

    let opening = game
        .opening
        .as_ref()
        .expect("title dummy is still entering");
    assert!(opening.can_pause, "oTitle alarm 3 enables pausing here");
    assert!(
        !opening.player_present,
        "the source creates oPlayer1 only after the dummy reaches the floor"
    );
    assert!(!source_pause_allowed(game.opening.as_ref()));

    for _ in 0..150 {
        if game.opening.is_none() {
            break;
        }
        game.step(&InputFrame::default());
    }
    assert!(game.opening.is_none());
    assert_eq!(game.player.data.get("active"), Some(&1.));
    assert!(source_pause_allowed(game.opening.as_ref()));
}

#[test]
fn each_title_skip_phase_restarts_completed_entry_without_action_leak() {
    for wait in [0, 60, 160, 230] {
        let mut game = title();
        for _ in 0..wait {
            game.step(&InputFrame::default());
        }
        game.step(&InputFrame {
            attack: true,
            attack_pressed: true,
            ..Default::default()
        });
        assert!(game.opening.is_none());
        assert_eq!(game.player.pos, Vec2::new(600., 184.));
        assert_eq!(game.player.attack_timer, 0);
        assert_eq!(
            game.world
                .entities
                .iter()
                .filter(|e| e.object == "oFlare")
                .count(),
            1
        );
        assert_eq!(
            game.world
                .entities
                .iter()
                .filter(|e| e.object == "oHintHand")
                .count(),
            1
        );
        assert!(!game.world.entities.iter().any(|e| e.object == "oPDummy4"));
        assert!(game.flags.contains("first_time"));
    }
}
#[test]
fn title_skip_stops_when_alarm_three_enables_pause() {
    let mut game = title();
    for _ in 0..267 {
        game.step(&InputFrame::default());
    }
    let id = game
        .world
        .entities
        .iter()
        .find(|e| e.object == "oPDummy4")
        .unwrap()
        .id;
    game.step(&InputFrame {
        attack_pressed: true,
        ..Default::default()
    });
    assert!(game.opening.is_some());
    assert_eq!(game.world.entity(id).unwrap().pos, Vec2::new(600., -30.));
    assert_eq!(game.player.attack_timer, 0);
}
#[test]
fn intro_narrative_reveals_then_walks_and_climbs_into_title_without_teleport() {
    let mut game = Game::shell(11, RulesPreset::Classic);
    game.flags.insert("first_time".into());
    begin_intro(&mut game);
    let lines = game.opening.as_ref().unwrap().lines.clone();
    assert_eq!(game.opening.as_ref().unwrap().previous_fade_level, 1.);
    assert_eq!(game.opening.as_ref().unwrap().previous_darkness, 1.);
    assert!(lines.iter().all(|line| !line.is_empty()));
    let mut bats = 0;
    let mut throws = 0;
    let mut dummy_seen = false;
    let mut walk_start = false;
    let mut climbed = false;
    for tick in 1..=1100 {
        if game.world.name == "rTitle" {
            break;
        }
        game.step(&InputFrame::default());
        if game.world.name == "rIntro" {
            let state = game.opening.as_ref().unwrap();
            assert_eq!(state.lines, lines);
            if tick == 260 {
                assert_eq!(state.previous_fade_level, 1.);
                assert_eq!(state.fade_level, 0.9);
            }
            if tick < 260 {
                assert_eq!(
                    state.draw_status,
                    if tick < 20 {
                        0
                    } else if tick < 100 {
                        1
                    } else if tick < 180 {
                        2
                    } else {
                        3
                    }
                );
            }
            if let Some(actor) = game.world.entities.iter().find(|e| e.object == "oPDummy3") {
                dummy_seen = true;
                walk_start |= actor.pos == Vec2::new(-30., 184.);
                climbed |= actor.pos.y > 184.;
            }
        }
        bats += game
            .events
            .iter()
            .filter(|event| matches!(event,crate::GameEvent::Sound{name,..} if name=="sndBat"))
            .count();
        throws += game
            .events
            .iter()
            .filter(|event| matches!(event,crate::GameEvent::Sound{name,..} if name=="sndThrow"))
            .count();
    }
    assert_eq!(game.world.name, "rTitle");
    assert_eq!(game.opening.as_ref().unwrap().kind, OpeningKind::Title);
    let title_opening = game.opening.as_ref().unwrap();
    assert_eq!(title_opening.stage, 0);
    assert_eq!(title_opening.alarms[0], 50);
    assert!(!title_opening.player_present);
    assert!(
        !game.world.entities.iter().any(|e| e.object == "oFlare"),
        "titleStart 0 begins with the authored alarm entrance"
    );
    assert_eq!(
        game.opening.as_ref().unwrap().previous_darkness,
        game.opening.as_ref().unwrap().darkness
    );
    assert_eq!(
        game.opening.as_ref().unwrap().previous_fade_level,
        game.opening.as_ref().unwrap().fade_level
    );
    assert!(dummy_seen && walk_start && climbed);
    assert_eq!(bats, 4);
    assert_eq!(throws, 1);
    assert!(game.flags.contains("first_time"));

    for _ in 0..49 {
        game.step(&InputFrame::default());
    }
    assert_eq!(game.opening.as_ref().unwrap().stage, 0);
    assert_eq!(game.opening.as_ref().unwrap().alarms[0], 1);
    game.step(&InputFrame::default());
    assert_eq!(game.opening.as_ref().unwrap().stage, 1);
    assert_eq!(game.opening.as_ref().unwrap().alarms[1], 99);
}
#[test]
fn intro_skip_first_reveals_scene_then_second_edge_fades_to_title() {
    let mut game = Game::shell(12, RulesPreset::Classic);
    begin_intro(&mut game);
    game.step(&InputFrame {
        start_pressed: true,
        ..Default::default()
    });
    assert!(game.opening.as_ref().unwrap().fade_in);
    for _ in 0..20 {
        if game.world.entities.iter().any(|e| e.object == "oPDummy3") {
            break;
        }
        game.step(&InputFrame::default());
    }
    assert!(game.world.entities.iter().any(|e| e.object == "oPDummy3"));
    game.step(&InputFrame {
        start_pressed: true,
        ..Default::default()
    });
    assert!(game.opening.as_ref().unwrap().fade_out);
    for _ in 0..20 {
        if game.world.name == "rTitle" {
            break;
        }
        game.step(&InputFrame::default());
    }
    assert_eq!(game.world.name, "rTitle");
    assert_eq!(game.opening.as_ref().unwrap().kind, OpeningKind::Title);
}
