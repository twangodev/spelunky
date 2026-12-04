use super::authored::{
    ShortcutUnlocks, initialize_authored_entity_create, initialize_authored_tile_create, rooms,
};
use super::challenges::{basketball, record, spawn_horizontal_poofs, step_moon as moon};
use super::portals::activate_portal;
use super::scores::scores_step;
use super::*;
use crate::*;
use std::collections::{BTreeSet, HashMap, VecDeque};

#[test]
fn source_hub_poofs_run_the_drawn_sprite_create_before_velocity_overrides() {
    let mut game = Game::shell(7, RulesPreset::Classic);
    spawn_horizontal_poofs(&mut game, Vec2::new(160.0, 40.0));
    let poofs: Vec<_> = game
        .world
        .entities
        .iter()
        .filter(|entity| entity.alive && entity.object == "oPoof")
        .collect();
    assert_eq!(poofs.len(), 2);
    assert_eq!(poofs[0].text.get("type").map(String::as_str), Some(""));
    assert_eq!(poofs[0].value("blinkToggle"), 0.0);
    assert_eq!(poofs[0].image_speed(), 0.4);
    assert_eq!(poofs[0].vel, Vec2::new(-1.0, 0.0));
    assert_eq!(poofs[1].vel, Vec2::new(1.0, 0.0));

    let mut historical = Game::legacy_shell(7, RulesPreset::Classic);
    spawn_horizontal_poofs(&mut historical, Vec2::new(160.0, 40.0));
    let legacy_poof = historical
        .world
        .entities
        .iter()
        .find(|entity| entity.object == "oPoof")
        .unwrap();
    assert!(!legacy_poof.text.contains_key("type"));
    assert!(!legacy_poof.data.contains_key("blinkToggle"));
}

fn challenge(kind: HubKind) -> Game {
    challenge_with_seed(kind, 7)
}
fn challenge_with_seed(kind: HubKind, seed: u32) -> Game {
    let mut g = Game::shell(seed, RulesPreset::Classic);
    g.world = world(kind, &g.flags);
    g.player.pos = g.world.entrance;
    initialize(&mut g, kind);
    g
}
fn loaded(kind: HubKind) -> Game {
    let mut g = Game::shell(7, RulesPreset::Classic);
    g.load_hub(kind);
    g
}

#[test]
fn authored_hubs_preserve_room_graphic_tiles() {
    let expected = [
        (
            "rTitle",
            "bgTitle",
            [64.0, 0.0, 16.0, 16.0],
            Vec2::new(32.0, 128.0),
        ),
        (
            "rHighscores",
            "bgTitle",
            [16.0, 0.0, 16.0, 16.0],
            Vec2::new(32.0, 48.0),
        ),
        (
            "rHighscores",
            "bgTitle",
            [32.0, 0.0, 16.0, 16.0],
            Vec2::new(64.0, 80.0),
        ),
        (
            "rHighscores",
            "bgTitle",
            [48.0, 0.0, 16.0, 16.0],
            Vec2::new(32.0, 112.0),
        ),
        (
            "rHighscores",
            "bgTitle",
            [64.0, 0.0, 16.0, 16.0],
            Vec2::new(64.0, 144.0),
        ),
        (
            "rSun",
            "bgSky",
            [0.0, 0.0, 32.0, 32.0],
            Vec2::new(144.0, 48.0),
        ),
        (
            "rMoon",
            "bgSky",
            [32.0, 0.0, 32.0, 32.0],
            Vec2::new(48.0, 48.0),
        ),
        (
            "rStars",
            "bgSky",
            [64.0, 0.0, 32.0, 32.0],
            Vec2::new(144.0, 64.0),
        ),
    ];
    for room in ["rTitle", "rHighscores", "rSun", "rMoon", "rStars"] {
        let world = authored_world(room);
        let room_expected: Vec<_> = expected.iter().filter(|entry| entry.0 == room).collect();
        assert_eq!(
            world.generated_graphic_tiles.len(),
            room_expected.len(),
            "{room}"
        );
        for (actual, (_, background, source, position)) in
            world.generated_graphic_tiles.iter().zip(room_expected)
        {
            assert_eq!(actual.graphic.background, *background, "{room}");
            assert_eq!(actual.graphic.source, *source, "{room}");
            assert_eq!(actual.graphic.position, *position, "{room}");
            assert_eq!(actual.graphic.depth, 1_000_000.0, "{room}");
            assert_eq!(actual.graphic.scale, Vec2::new(1.0, 1.0), "{room}");
            assert_eq!(actual.graphic.color, 0x00ff_ffff, "{room}");
            assert_eq!(actual.graphic.alpha, 1.0, "{room}");
            assert!(actual.graphic.visible, "{room}");
        }
    }
}

#[test]
fn source_sun_room_runs_authored_create_rng_before_the_first_step() {
    let seed = 19;
    let mut expected = Game::try_shell(seed, RulesPreset::Classic).unwrap();
    expected.world = world(HubKind::Sun, &expected.flags);
    for instance in &rooms().rooms["rSun"].instances {
        let center = Vec2::new(instance.x + 8.0, instance.y + 8.0);
        let origin = Vec2::new(instance.x, instance.y);
        match instance.object.as_str() {
            "oArrowRepeaterL" | "oArrowRepeaterR" | "oSmashTrap" => {
                let x = (instance.x / 16.0) as usize;
                let y = (instance.y / 16.0) as usize;
                let terrain = expected
                    .world
                    .tile(x as i32, y as i32)
                    .is_some_and(|tile| tile.object == instance.object);
                let receiver = if terrain {
                    crate::dispatcher::Instance::Terrain(y * expected.world.width + x)
                } else {
                    let id = expected
                        .world
                        .entities
                        .iter()
                        .find(|entity| {
                            entity.alive && entity.object == instance.object && entity.pos == origin
                        })
                        .expect("authored trap instance")
                        .id;
                    crate::dispatcher::Instance::Entity(id)
                };
                crate::traps::create(&mut expected, receiver);
            }
            "oBrick" | "oDark" => {
                let id = expected
                    .world
                    .entities
                    .iter()
                    .find(|entity| {
                        entity.alive && entity.object == "oTerrainMetadata" && entity.pos == center
                    })
                    .unwrap_or_else(|| panic!("{} metadata", instance.object))
                    .id;
                initialize_authored_tile_create(&mut expected, &instance.object, id);
            }
            "oLava" => {
                let id = expected
                    .world
                    .entities
                    .iter()
                    .find(|entity| entity.alive && entity.object == "oLava" && entity.pos == origin)
                    .expect("authored Lava instance")
                    .id;
                crate::world_events::create_instance(&mut expected, id);
            }
            "oBricks" => {
                assert!(crate::generation::initialize_authored_setup_walls(
                    &mut expected.world,
                    &mut expected.rng,
                    expected.generation_revision,
                    true,
                    false,
                    false,
                ));
            }
            "oSunRoom" => {
                expected.data.insert(
                    "hub_alarm0".into(),
                    f64::from(200 + expected.rng.range(101)),
                );
            }
            _ => {}
        }
    }

    let mut actual = Game::try_shell(seed, RulesPreset::Classic).unwrap();
    actual.load_hub(HubKind::Sun);

    for instance in &rooms().rooms["rSun"].instances {
        let center = Vec2::new(instance.x + 8.0, instance.y + 8.0);
        let origin = Vec2::new(instance.x, instance.y);
        match instance.object.as_str() {
            "oArrowRepeaterL" | "oArrowRepeaterR" => {
                let x = (instance.x / 16.0) as usize;
                let y = (instance.y / 16.0) as usize;
                let key = if actual
                    .world
                    .tile(x as i32, y as i32)
                    .is_some_and(|tile| tile.object == instance.object)
                {
                    format!("hazard:{}:fired", y * actual.world.width + x)
                } else {
                    let id = actual
                        .world
                        .entities
                        .iter()
                        .find(|entity| {
                            entity.alive && entity.object == instance.object && entity.pos == origin
                        })
                        .expect("authored repeater")
                        .id;
                    format!("hazard_entity:{id}:fired")
                };
                assert_eq!(actual.data.get(&key), expected.data.get(&key));
            }
            "oSmashTrap" => {
                let actual_trap = actual
                    .world
                    .entities
                    .iter()
                    .find(|entity| {
                        entity.alive && entity.object == instance.object && entity.pos == origin
                    })
                    .expect("authored Smash Trap");
                let expected_trap = expected
                    .world
                    .entities
                    .iter()
                    .find(|entity| {
                        entity.alive && entity.object == instance.object && entity.pos == origin
                    })
                    .expect("expected Smash Trap");
                assert_eq!(
                    actual_trap.data.get("direction"),
                    expected_trap.data.get("direction")
                );
            }
            "oBrick" | "oDark" => {
                let actual_terrain = actual
                    .world
                    .entities
                    .iter()
                    .find(|entity| {
                        entity.alive && entity.object == "oTerrainMetadata" && entity.pos == center
                    })
                    .unwrap_or_else(|| panic!("{} metadata", instance.object));
                let expected_terrain = expected
                    .world
                    .entities
                    .iter()
                    .find(|entity| {
                        entity.alive && entity.object == "oTerrainMetadata" && entity.pos == center
                    })
                    .expect("expected terrain metadata");
                assert_eq!(
                    actual_terrain.data.get("n"),
                    expected_terrain.data.get("n"),
                    "{} at ({}, {})",
                    instance.object,
                    instance.x,
                    instance.y
                );
            }
            "oLava" => {
                let actual_lava = actual
                    .world
                    .entities
                    .iter()
                    .find(|entity| entity.alive && entity.object == "oLava" && entity.pos == origin)
                    .expect("authored Lava");
                let expected_lava = expected
                    .world
                    .entities
                    .iter()
                    .find(|entity| entity.alive && entity.object == "oLava" && entity.pos == origin)
                    .expect("expected Lava");
                assert_eq!(
                    actual_lava.data.get("spurt_time"),
                    expected_lava.data.get("spurt_time"),
                    "Lava at ({}, {})",
                    instance.x,
                    instance.y
                );
                assert_eq!(actual_lava.value("randNum"), 201.0);
                assert_eq!(
                    actual_lava.text.get("type").map(String::as_str),
                    Some("Lava")
                );
                assert_eq!(actual_lava.image_speed(), 0.4);
            }
            _ => {}
        }
    }
    assert_eq!(
        actual.data.get("hub_alarm0"),
        expected.data.get("hub_alarm0")
    );
    assert_eq!(actual.rng.state_bits(), expected.rng.state_bits());

    let directions: Vec<_> = actual
        .world
        .entities
        .iter()
        .filter(|entity| entity.alive && entity.object == "oSmashTrap")
        .map(|entity| (entity.id, entity.value("direction")))
        .collect();
    let lava_times: Vec<_> = actual
        .world
        .entities
        .iter()
        .filter(|entity| entity.alive && entity.object == "oLava")
        .map(|entity| (entity.id, entity.value("spurt_time")))
        .collect();
    actual.step(&InputFrame::default());
    for (id, direction) in directions {
        assert_eq!(
            actual.world.entity(id).unwrap().value("direction"),
            direction
        );
    }
    for (id, time) in lava_times {
        assert_eq!(actual.world.entity(id).unwrap().value("spurt_time"), time);
    }
}

#[test]
fn source_title_controller_bricks_run_before_setup_walls() {
    let seed = 29;
    for flags in [
        BTreeSet::new(),
        BTreeSet::from(["first_time".into()]),
        BTreeSet::from(["shortcut_5".into()]),
        BTreeSet::from(["first_time".into(), "shortcut_5".into()]),
    ] {
        let mut expected = Game::try_shell(seed, RulesPreset::Classic).unwrap();
        expected.flags = flags.clone();
        expected.world = world(HubKind::Title, &flags);

        let mut entities_by_instance: HashMap<(String, u64, u64), VecDeque<u64>> = HashMap::new();
        for entity in expected
            .world
            .entities
            .iter()
            .filter(|entity| entity.alive && entity.object != "oTerrainMetadata")
        {
            entities_by_instance
                .entry((
                    entity.object.clone(),
                    entity.pos.x.to_bits(),
                    entity.pos.y.to_bits(),
                ))
                .or_default()
                .push_back(entity.id);
        }
        let mut metadata_by_origin: HashMap<(u64, u64), VecDeque<u64>> = HashMap::new();
        for entity in expected
            .world
            .entities
            .iter()
            .filter(|entity| entity.alive && entity.object == "oTerrainMetadata")
        {
            metadata_by_origin
                .entry((
                    (entity.pos.x - 8.0).to_bits(),
                    (entity.pos.y - 8.0).to_bits(),
                ))
                .or_default()
                .push_back(entity.id);
        }

        for instance in &rooms().rooms["rTitle"].instances {
            if instance.object == "oPlayer1" {
                continue;
            }
            let entity_key = (
                instance.object.clone(),
                instance.x.to_bits(),
                instance.y.to_bits(),
            );
            if let Some(id) = entities_by_instance
                .get_mut(&entity_key)
                .and_then(VecDeque::pop_front)
            {
                initialize_authored_entity_create(&mut expected, id);
                if instance.object == "oTitle" {
                    let ladder_unlocked = ShortcutUnlocks::from_flags(&flags).ladder;
                    let mut origins: Vec<(f64, f64)> = Vec::new();
                    if !ladder_unlocked {
                        origins.extend([(320.0, 96.0), (336.0, 96.0)]);
                    }
                    if flags.contains("first_time") {
                        origins.extend([(320.0, 160.0), (336.0, 160.0), (336.0, 176.0)]);
                    }
                    for (x, y) in origins {
                        let id = metadata_by_origin
                            .get_mut(&(x.to_bits(), y.to_bits()))
                            .and_then(VecDeque::pop_front)
                            .expect("controller-created title brick metadata");
                        initialize_authored_tile_create(&mut expected, "oBrick", id);
                    }
                }
                if instance.object == "oBricks" {
                    assert!(crate::generation::initialize_authored_setup_walls(
                        &mut expected.world,
                        &mut expected.rng,
                        expected.generation_revision,
                        true,
                        false,
                        false,
                    ));
                }
                continue;
            }

            let metadata_key = (instance.x.to_bits(), instance.y.to_bits());
            if let Some(id) = metadata_by_origin
                .get_mut(&metadata_key)
                .and_then(VecDeque::pop_front)
            {
                initialize_authored_tile_create(&mut expected, &instance.object, id);
                continue;
            }

            let x = (instance.x / 16.0) as usize;
            let y = (instance.y / 16.0) as usize;
            if x < expected.world.width
                && y < expected.world.height
                && expected
                    .world
                    .tile(x as i32, y as i32)
                    .is_some_and(|tile| tile.object == instance.object)
            {
                let index = y * expected.world.width + x;
                crate::traps::create(&mut expected, crate::dispatcher::Instance::Terrain(index));
            }
        }

        let mut actual = Game::try_shell(seed, RulesPreset::Classic).unwrap();
        actual.flags = flags.clone();
        actual.load_hub(HubKind::Title);
        assert_eq!(
            actual.rng.state_bits(),
            expected.rng.state_bits(),
            "{flags:?}"
        );

        let mut dynamic_bricks = Vec::new();
        if !ShortcutUnlocks::from_flags(&flags).ladder {
            dynamic_bricks.extend([(320.0, 96.0), (336.0, 96.0)]);
        }
        if flags.contains("first_time") {
            dynamic_bricks.extend([(320.0, 160.0), (336.0, 160.0), (336.0, 176.0)]);
        }
        for (x, y) in dynamic_bricks {
            let origin = Vec2::new(x + 8.0, y + 8.0);
            let actual_metadata = actual
                .world
                .entities
                .iter()
                .find(|entity| {
                    entity.alive && entity.object == "oTerrainMetadata" && entity.pos == origin
                })
                .expect("actual title brick metadata");
            let expected_metadata = expected
                .world
                .entities
                .iter()
                .find(|entity| {
                    entity.alive && entity.object == "oTerrainMetadata" && entity.pos == origin
                })
                .expect("expected title brick metadata");
            assert_eq!(
                actual_metadata.data.get("n"),
                expected_metadata.data.get("n"),
                "brick at ({x}, {y}), flags {flags:?}"
            );
            assert_eq!(
                actual_metadata.text.get("terrain_sprite"),
                expected_metadata.text.get("terrain_sprite"),
                "brick sprite at ({x}, {y}), flags {flags:?}"
            );
            assert_eq!(
                actual_metadata.data.get("gold_chunks"),
                expected_metadata.data.get("gold_chunks"),
                "brick gold at ({x}, {y}), flags {flags:?}"
            );
        }
    }
}

#[test]
fn authored_challenge_items_keep_inherited_source_create_depth() {
    for (kind, object) in [(HubKind::Moon, "oBow"), (HubKind::Stars, "oShotgun")] {
        for (has_spectacles, expected_depth) in [(false, 101.0), (true, 51.0)] {
            let mut game = Game::shell(7, RulesPreset::Classic);
            if has_spectacles {
                game.player.equipment.insert("Spectacles".into());
            }
            game.load_hub(kind);

            let item = game
                .world
                .entities
                .iter()
                .find(|entity| entity.object == object)
                .unwrap_or_else(|| panic!("{kind:?} has no authored {object}"));
            assert_eq!(item.data.get("depth"), Some(&expected_depth));
        }

        let mut historical = Game::shell(7, RulesPreset::Classic);
        historical.generation_revision = GenerationRevision::HistoricalV1;
        historical.load_hub(kind);
        let item = historical
            .world
            .entities
            .iter()
            .find(|entity| entity.object == object)
            .unwrap_or_else(|| panic!("{kind:?} has no authored {object}"));
        assert!(!item.data.contains_key("depth"));
    }
}

fn portal_grounding_fixture(floor_end: usize) -> Game {
    let mut g = Game::shell(31, RulesPreset::Classic);
    g.world = World::new(40, 20, Area::Mines, 1);
    g.flags.insert("hub".into());
    g.flags.insert("hub_title".into());
    for x in 0..floor_end {
        g.world.set_tile(x, 12, "oTemple");
    }
    g.world.spawn("oXStart", Vec2::new(384., 176.));
    g
}
fn finish_portal(g: &mut Game) {
    for _ in 0..40 {
        if g.state != RunState::Ending {
            return;
        }
        g.step(&InputFrame::default());
    }
    panic!("source portal animation did not finish");
}
#[test]
fn challenge_record_snapshot_uses_strict_improvement_after_score_cap() {
    for (score, best, expected) in [
        (0., 0., 0.),
        (12., 12., 0.),
        (13., 12., 1.),
        (100., 99., 0.),
    ] {
        let mut g = loaded(HubKind::Moon);
        g.data.insert("best_mini2".into(), best);
        record(&mut g, "mini2", score);
        assert_eq!(g.data["challenge_highscore"], expected);
        assert_eq!(g.data["mini2"], score.min(99.));
    }
}
#[test]
fn challenge_highscore_updates_follow_the_source_keep_score_gate() {
    let mut scored = loaded(HubKind::Moon);
    scored.data.insert("best_mini2".into(), 10.0);
    record(&mut scored, "mini2", 11.0);
    assert_eq!(scored.data["challenge_highscore"], 1.0);
    assert!(scored.flags.contains("source_highscore_update_pending"));

    let mut unscored = loaded(HubKind::Moon);
    unscored.flags.insert("scores_disabled".into());
    unscored.data.insert("best_mini2".into(), 10.0);
    record(&mut unscored, "mini2", 11.0);
    assert_eq!(unscored.data["challenge_highscore"], 0.0);
    assert!(!unscored.flags.contains("source_highscore_update_pending"));
    assert!(unscored.flags.contains("hub_challenge_finished"));
}
#[test]
fn authored_scores_block_inputs_clear_only_after_nineteen_contact_ticks() {
    let mut g = Game::shell(13, RulesPreset::Classic);
    g.flags.extend(record_unlocks(200000, Some(600.), 120, 8));
    for flag in [
        "shortcut_5",
        "shortcut_9",
        "shortcut_13",
        "new_money",
        "character_damsel",
        "first_time",
    ] {
        g.flags.insert(flag.into());
    }
    g.load_hub(HubKind::Scores);
    g.data.insert("best_money".into(), 200000.);
    g.data.insert("best_mini2".into(), 42.);
    let block = g
        .world
        .entities
        .iter()
        .find(|e| e.object == "oPushBlock")
        .unwrap()
        .id;
    let button = g
        .world
        .entities
        .iter()
        .find(|e| e.object == "oButtonHighscore")
        .unwrap()
        .id;
    let mut contacts = 0;
    let mut clicks = 0;
    let mut thumps = 0;
    let mut warning_position_seen = false;
    for _ in 0..500 {
        g.step(&InputFrame {
            right: true,
            ..Default::default()
        });
        clicks += g
            .events
            .iter()
            .filter(|event| matches!(event,GameEvent::Sound{name,..} if name=="sndClick"))
            .count();
        thumps += g
            .events
            .iter()
            .filter(|event| matches!(event,GameEvent::Sound{name,..} if name=="sndThump"))
            .count();
        let pressed = g.world.entity(button).unwrap().value("pushed") != 0.;
        warning_position_seen |= g.world.entity(block).unwrap().pos.x > 160. && !pressed;
        if pressed {
            contacts += 1;
            assert!(!g.world.entities.iter().any(|e| e.alive
                && matches!(
                    e.object.as_str(),
                    "oTrophy" | "oXSun" | "oXMoon" | "oXStars" | "oXChange"
                )));
            assert_eq!(g.world.entity(button).unwrap().sprite, "sButtonPushed");
            if contacts < 19 {
                assert!(!g.flags.contains("highscores_clear_requested"));
                assert_eq!(g.data["best_money"], 200000.);
                assert!(g.flags.contains("unlock_damsel"));
            }
        } else {
            contacts = 0;
        }
        if g.flags.contains("highscores_clear_requested") {
            break;
        }
    }
    assert!(
        warning_position_seen,
        "block must cross source warning threshold before button"
    );
    assert!(
        g.flags.contains("highscores_clear_requested"),
        "natural block route stalled player={:?} block={:?} bounds={:?} solid={} button={:?} counter={}",
        g.player.pos,
        g.world.entity(block).unwrap().pos,
        g.world.entity(block).unwrap().sprite_bounds(),
        g.world.entity(block).unwrap().solid,
        g.world.entity(button).unwrap().pos,
        g.world.entity(button).unwrap().value("counter")
    );
    assert_eq!(contacts, 19);
    assert_eq!((clicks, thumps), (1, 1));
    assert_eq!(g.data["shake"], 60.);
    assert_eq!(g.data["scores_shake_toggle"], 0.);
    assert_eq!(g.camera, Vec2::default());
    assert_eq!(g.data["best_money"], 0.);
    assert_eq!(g.data["best_mini2"], 0.);
    assert_eq!(g.data["tunnel1_remaining"], 100001.);
    assert_eq!(g.data["tunnel2_remaining"], 200001.);
    assert!(g.flags.contains("character_damsel"));
    assert!(g.flags.contains("first_time"));
    assert!(g.flags.contains("new_money"));
    assert!(
        g.world
            .entities
            .iter()
            .any(|e| e.alive && e.object == "oNew")
    );
    assert!(!g.flags.contains("shortcut_5"));
    g.step(&InputFrame::default());
    assert_eq!(g.data["shake"], 59.);
    assert_eq!(g.camera, Vec2::default());
    g.step(&InputFrame::default());
    assert_eq!(g.data["shake"], 58.);
    assert!((1.0..=8.0).contains(&g.camera.y));
    g.step(&InputFrame::default());
    assert_eq!(g.data["shake"], 57.);
    assert_eq!(g.camera, Vec2::default());
    for _ in 0..40 {
        g.step(&InputFrame::default());
        assert!(
            !g.events
                .iter()
                .any(|event| matches!(event,GameEvent::Sound{name,..} if name=="sndThump"))
        );
    }
    assert_eq!(g.data["shake"], 17.);
}
#[test]
fn scores_button_ignores_inactive_solid_collision_targets() {
    for inactive_entity in [false, true] {
        let mut g = Game::shell(13, RulesPreset::Classic);
        g.world = World::new(20, 20, Area::Mines, 0);
        let button = g.world.spawn("oButtonHighscore", Vec2::new(80.0, 80.0));
        if inactive_entity {
            let target = g.world.spawn("oBlock", Vec2::new(80.0, 80.0));
            g.world.entity_mut(target).unwrap().engine_active = false;
        } else {
            g.world.set_tile(5, 5, "oBlock");
            g.world.tiles[5 * g.world.width + 5].engine_active = false;
        }

        scores_step(&mut g);

        assert_eq!(
            g.world.entity(button).unwrap().value("pushed"),
            0.0,
            "source collision_rectangle must ignore inactive target; entity={inactive_entity}"
        );
    }
}

#[test]
fn scores_new_markers_match_source_flags_and_title_clears_them() {
    let mut g = Game::shell(14, RulesPreset::Classic);
    for flag in ["new_money", "new_kills", "new_saves", "new_time"] {
        g.flags.insert(flag.into());
    }
    g.load_hub(HubKind::Scores);
    let positions: Vec<_> = g
        .world
        .entities
        .iter()
        .filter(|e| e.object == "oNew")
        .map(|e| e.pos)
        .collect();
    assert_eq!(
        positions,
        vec![
            Vec2::new(272., 48.),
            Vec2::new(272., 64.),
            Vec2::new(272., 80.),
            Vec2::new(272., 96.)
        ]
    );
    assert!(
        g.world
            .entities
            .iter()
            .filter(|e| e.object == "oNew")
            .all(|e| e.value("visible") == 1.)
    );
    g.load_hub(HubKind::Title);
    assert!(!g.flags.iter().any(|f| f.starts_with("new_")));
    g.load_hub(HubKind::Scores);
    assert!(!g.world.entities.iter().any(|e| e.object == "oNew"));
}

#[test]
fn campaign_door_is_reachable_from_source_title_spawn() {
    let mut g = loaded(HubKind::Title);
    for _ in 0..200 {
        if (384.0..400.0).contains(&g.player.pos.x) {
            break;
        }
        g.step(&InputFrame {
            left: true,
            ..InputFrame::default()
        });
    }
    assert!(
        (384.0..400.0).contains(&g.player.pos.x),
        "title movement stopped at {:?}",
        g.player.pos
    );
    g.step(&InputFrame {
        up: true,
        ..InputFrame::default()
    });
    assert!(g.player.is_exiting());
    assert!(!g.flags.contains("hub_destination:campaign"));
    finish_portal(&mut g);
    assert!(
        g.flags.contains("hub_destination:campaign"),
        "pos {:?} state {:?}",
        g.player.pos,
        g.player.state
    );
}
#[test]
fn natural_title_doors_keep_live_world_and_defer_destination_for_every_character() {
    for character in [
        crate::characters::Character::Explorer,
        crate::characters::Character::Damsel,
        crate::characters::Character::TunnelMan,
    ] {
        for (target, destination) in [(394., "campaign"), (440., "scores")] {
            let mut g = Game::shell(9, RulesPreset::Classic);
            crate::characters::apply(&mut g, character);
            g.load_hub(HubKind::Title);
            for _ in 0..200 {
                if g.player.pos.x <= target {
                    break;
                }
                g.step(&InputFrame {
                    left: true,
                    ..Default::default()
                });
            }
            assert!(
                (g.player.pos.x - target).abs() <= 3.,
                "natural route {character:?} {:?}",
                g.player.pos
            );
            g.step(&InputFrame {
                up: true,
                ..Default::default()
            });
            assert!(g.player.is_exiting());
            assert_eq!(g.state, RunState::Ending);
            assert!(!g.flags.iter().any(|f| f.starts_with("hub_destination:")));
            let exit_x = g.player.pos.x;
            let entered = g.level_tick;
            let flare = g
                .world
                .entities
                .iter()
                .find(|e| e.object == "oFlare")
                .unwrap()
                .id;
            let age = g.world.entity(flare).unwrap().age;
            g.step(&InputFrame {
                right: true,
                jump: true,
                jump_pressed: true,
                attack: true,
                attack_pressed: true,
                ..Default::default()
            });
            assert!(g.player.is_exiting());
            assert_eq!(g.player.pos.x, exit_x);
            assert_eq!(g.player.attack_timer, 0);
            assert_eq!(g.world.name, "rTitle");
            assert!(g.world.entity(flare).unwrap().age > age);
            finish_portal(&mut g);
            assert!((2..=32).contains(&(g.level_tick - entered)));
            assert!(g.flags.contains(&format!("hub_destination:{destination}")));
            assert_eq!(g.state, RunState::Transition);
            assert_eq!(g.world.name, "rTitle");
            assert!(g.ending.is_none());
        }
    }
}

#[test]
fn game_step_resolves_portal_receiver_in_active_family_order() {
    let mut g = Game::shell(9, RulesPreset::Classic);
    g.world = World::new(40, 20, Area::Mines, 1);
    g.flags.insert("hub".into());
    g.flags.insert("hub_title".into());
    for x in 0..g.world.width {
        g.world.set_tile(x, 12, "oTemple");
    }

    // The origin point is inside only the generic door at x=384, while
    // the Player's full mask also overlaps Scores at x=396. Create Scores
    // first so source family order chooses it for instance_place.
    g.world.spawn("oXScores", Vec2::new(396.0, 176.0));
    g.world.spawn("oXStart", Vec2::new(384.0, 176.0));
    g.player.pos = Vec2::new(392.0, 184.0);
    g.player.previous_pos = g.player.pos;
    g.player.grounded = true;
    g.player.state = PlayerState::Standing;

    g.step(&InputFrame {
        up: true,
        ..Default::default()
    });

    assert!(g.player.is_exiting());
    assert_eq!(
        g.ending.as_ref().and_then(|ending| ending.portal),
        Some(HubPortal::Scores),
        "instance_place uses the active source-family receiver order"
    );
}

#[test]
fn game_step_opens_chest_at_pre_snap_position_before_title_portal_transition() {
    let mut g = Game::shell(9, RulesPreset::Classic);
    g.world = World::new(40, 20, Area::Mines, 1);
    g.flags.insert("hub".into());
    g.flags.insert("hub_title".into());
    for x in 0..g.world.width {
        g.world.set_tile(x, 12, "oTemple");
    }

    // Player Step opens chests before it starts an oXStart exit. This chest
    // contains the player's origin before the source door snap, but not
    // after the snap from x=389 to x=392.
    let chest = g.world.spawn("oChest", Vec2::new(384.0, 177.0));
    g.world.spawn("oXStart", Vec2::new(384.0, 176.0));
    g.player.pos = Vec2::new(389.0, 184.0);
    g.player.previous_pos = g.player.pos;
    g.player.grounded = true;
    g.player.state = PlayerState::Standing;
    assert!(
        g.world
            .entity(chest)
            .unwrap()
            .mask_contains(g.player.pos, crate::CollisionPrecision::BoundingBox)
    );

    g.step(&InputFrame {
        up: true,
        attack_pressed: true,
        ..Default::default()
    });

    assert!(g.player.is_exiting());
    assert_eq!(g.player.pos.x, 392.0);
    assert_eq!(g.world.entity(chest).unwrap().sprite, "sChestOpen");
    assert!(g.world.entities.iter().any(|entity| {
        entity.alive && matches!(entity.object.as_str(), "oEmerald" | "oSapphire" | "oRuby")
    }));
}

#[test]
fn game_step_title_portal_accepts_classic_ground_state_after_walkoff() {
    let mut g = portal_grounding_fixture(24);
    g.player.pos = Vec2::new(372., 184.);
    g.player.previous_pos = g.player.pos;
    g.player.state = PlayerState::Standing;
    g.player.grounded = true;

    let mut entered_at_walkoff = false;
    for _ in 0..40 {
        let mut probe = g.clone();
        probe.step(&InputFrame {
            right: true,
            ..Default::default()
        });
        if !probe.player.grounded && crate::player::source_platform_grounded(&probe) {
            g.step(&InputFrame {
                right: true,
                up: true,
                ..Default::default()
            });
            assert!(!g.player.grounded);
            assert!(crate::player::source_platform_grounded(&g));
            assert!((384. ..400.).contains(&g.player.pos.x));
            assert_eq!(g.state, RunState::Ending);
            assert!(g.player.is_exiting());
            entered_at_walkoff = true;
            break;
        }
        g = probe;
    }
    assert!(
        entered_at_walkoff,
        "fixture must walk off inside the portal"
    );
}

#[test]
fn game_step_title_portal_waits_for_classic_landing_state() {
    let mut g = portal_grounding_fixture(40);
    g.player.pos = Vec2::new(392., 183.);
    g.player.previous_pos = g.player.pos;
    g.player.vel = Vec2::new(0., 1.);
    g.player.state = PlayerState::Falling;

    g.step(&InputFrame {
        up: true,
        ..Default::default()
    });

    assert!(
        g.player.grounded,
        "the post-move support probe sees the floor"
    );
    assert!(!crate::player::source_platform_grounded(&g));
    assert_eq!(g.player.state, PlayerState::Falling);
    assert_eq!(g.state, RunState::Playing);
    assert!(!g.player.is_exiting());
}

#[test]
fn game_step_routes_xend_portal_into_campaign_ending_room() {
    let mut g = Game::shell(9, RulesPreset::Classic);
    g.world = World::new(40, 20, Area::Mines, 1);
    g.flags.insert("hub".into());
    g.flags.insert("hub_title".into());
    for x in 0..g.world.width {
        g.world.set_tile(x, 12, "oTemple");
    }
    g.world.spawn("oXEnd", Vec2::new(384.0, 176.0));
    g.player.pos = Vec2::new(392.0, 184.0);
    g.player.previous_pos = g.player.pos;
    g.player.grounded = true;
    g.player.state = PlayerState::Standing;

    g.step(&InputFrame {
        up: true,
        ..Default::default()
    });

    assert!(g.player.is_exiting());
    assert_eq!(
        g.ending.as_ref().unwrap().kind,
        crate::ending::EndingKind::HubPortal
    );
    assert_eq!(g.ending.as_ref().unwrap().portal, Some(HubPortal::End));
    for _ in 0..40 {
        if g.world.name == "rEnd" {
            break;
        }
        g.step(&InputFrame::default());
    }
    assert_eq!(g.world.name, "rEnd");
    assert_eq!(
        g.ending.as_ref().unwrap().stage,
        crate::ending::EndingStage::Chamber
    );
}

#[test]
fn inactive_authored_title_portal_does_not_activate_on_game_step() {
    let mut g = Game::shell(9, RulesPreset::Classic);
    g.load_hub(HubKind::Title);
    for _ in 0..200 {
        if g.player.pos.x <= 440.0 {
            break;
        }
        g.step(&InputFrame {
            left: true,
            ..Default::default()
        });
    }
    assert!((g.player.pos.x - 440.0).abs() <= 3.0);

    let scores = g
        .world
        .entities
        .iter()
        .find(|entity| entity.object == "oXScores")
        .unwrap()
        .id;
    g.world.entity_mut(scores).unwrap().engine_active = false;
    g.step(&InputFrame {
        up: true,
        ..Default::default()
    });

    assert_eq!(g.state, RunState::Playing);
    assert!(!g.player.is_exiting());
    assert!(!g.flags.contains("hub_destination:scores"));
}

#[test]
fn unlocked_title_ladder_can_be_climbed_in_integrated_steps() {
    let mut g = Game::shell(7, RulesPreset::Classic);
    g.flags.insert("shortcut_5".into());
    g.load_hub(HubKind::Title);
    g.player.pos = Vec2::new(360.0, 184.0);
    g.player.previous_pos = g.player.pos;
    for _ in 0..100 {
        g.step(&InputFrame {
            up: true,
            ..InputFrame::default()
        });
    }
    assert_eq!(g.state, RunState::Playing);
    assert_eq!(g.player.state, PlayerState::Climbing);
    assert!(
        g.player.pos.y < 112.0,
        "climb stopped at {:?}",
        g.player.pos
    );
}
#[test]
fn hub_brick_creation_preserves_covered_gold_and_seeded_replay() {
    let a = loaded(HubKind::Title);
    let b = loaded(HubKind::Title);
    assert_eq!(a.state_hash(), b.state_hash());
    assert!(
        a.world
            .entities
            .iter()
            .any(|e| e.object == "oTerrainMetadata" && e.value("gold_chunks") == 3.0)
    );
    for e in a
        .world
        .entities
        .iter()
        .filter(|e| e.object == "oTerrainMetadata")
    {
        if e.text
            .get("terrain_sprite")
            .is_some_and(|s| matches!(s.as_str(), "sCaveUp" | "sCaveUp2" | "sBrickDown"))
        {
            assert_eq!(e.value("gold_chunks"), 0.0);
        }
        assert!(!e.text.contains_key("treasure"));
    }
}
#[test]
fn integrated_hub_inventory_controls_are_disabled_but_campaign_bombs_work() {
    for kind in [
        HubKind::Title,
        HubKind::Scores,
        HubKind::Sun,
        HubKind::Moon,
        HubKind::Stars,
    ] {
        let mut g = loaded(kind);
        let inventory = (g.player.bombs, g.player.ropes);
        g.step(&InputFrame {
            cycle_pressed: true,
            bomb_pressed: true,
            rope_pressed: true,
            ..InputFrame::default()
        });
        assert_eq!((g.player.bombs, g.player.ropes), inventory, "{kind:?}");
        assert!(g.player.held.is_none(), "{kind:?}: inventory cycle");
        assert!(
            !g.world
                .entities
                .iter()
                .any(|e| matches!(e.object.as_str(), "oBomb" | "oRopeThrow")),
            "{kind:?}: dedicated inventory action"
        );
    }
    let mut g = Game::shell(7, RulesPreset::Classic);
    for x in 0..g.world.width {
        g.world.set_tile(x, 3, "oBlock");
    }
    g.step(&InputFrame {
        bomb_pressed: true,
        ..InputFrame::default()
    });
    assert_eq!(g.player.bombs, 3.0);
    assert!(
        g.world
            .entities
            .iter()
            .any(|e| e.object == "oBomb" && e.value("armed") != 0.0)
    );
}
#[test]
fn authored_spawns_survive_and_settle_in_integrated_steps() {
    for (kind, spawn) in [
        (HubKind::Title, Vec2::new(600.0, 184.0)),
        (HubKind::Scores, Vec2::new(40.0, 184.0)),
        (HubKind::Sun, Vec2::new(56.0, 168.0)),
        (HubKind::Moon, Vec2::new(40.0, 88.0)),
        (HubKind::Stars, Vec2::new(40.0, 200.0)),
    ] {
        let mut g = loaded(kind);
        assert_eq!(g.player.pos, spawn);
        for _ in 0..10 {
            g.step(&InputFrame::default());
        }
        assert_eq!(
            g.state,
            RunState::Playing,
            "{kind:?} pos {:?}",
            g.player.pos
        );
        assert!(g.player.health > 0.0, "{kind:?}");
        assert!(g.player.grounded, "{kind:?} pos {:?}", g.player.pos);
        assert_eq!(g.player.pos, spawn, "{kind:?}");
    }
}
#[test]
fn dead_challenge_can_return_to_playable_title_and_scores() {
    for destination in [HubKind::Title, HubKind::Scores] {
        let mut g = loaded(HubKind::Stars);
        g.player.health = 0.0;
        g.step(&InputFrame::default());
        assert_eq!(g.state, RunState::Dead);
        g.player.equipment.insert("Jetpack".into());
        g.player.money = 5000;
        g.flags.insert("murderer".into());
        g.load_hub(destination);
        for _ in 0..10 {
            g.step(&InputFrame::default());
        }
        assert_eq!(g.state, RunState::Playing);
        assert_eq!(g.player.health, 4.0);
        assert!(g.player.equipment.is_empty());
        assert_eq!(g.player.money, 0);
        assert!(!g.flags.contains("murderer"));
    }
}
#[test]
fn changing_doors_restore_source_standing_state_and_drop_held_items() {
    for (kind, flag, door, facing, health) in [
        (HubKind::Scores, "unlock_damsel", "oXChange", -1, 4.0),
        (HubKind::Title, "unlock_tunnel_man", "oXChange2", 1, 2.0),
    ] {
        let mut g = Game::shell(7, RulesPreset::Classic);
        g.flags.insert(flag.into());
        g.load_hub(kind);
        let pos = g
            .world
            .entities
            .iter()
            .find(|e| e.object == door)
            .unwrap()
            .pos;
        g.player.pos = Vec2::new(pos.x + 8.0, pos.y + 8.0);
        g.player.previous_pos = g.player.pos;
        g.player.state = PlayerState::Standing;
        g.player.vel.x = 1.0;
        let id = g.world.spawn("oRock", g.player.pos);
        g.world.entity_mut(id).unwrap().held = true;
        g.player.held = Some(id);
        g.step(&InputFrame {
            up: true,
            ..InputFrame::default()
        });
        assert!(g.player.is_exiting());
        assert!(!g.flags.contains("character_damsel") && !g.flags.contains("character_tunnelman"));
        finish_portal(&mut g);
        assert_eq!(g.player.health, health, "{kind:?}");
        assert_eq!(g.player.pos.x, pos.x + 8.0);
        assert_eq!(g.player.facing, facing);
        assert_eq!(g.player.state, PlayerState::Standing);
        assert_eq!(g.player.vel, Vec2::default());
        assert!(g.player.held.is_none());
        assert!(!g.world.entity(id).unwrap().held);
    }
}
#[test]
fn game_step_sun_portal_keeps_clean_solids_for_brick_destruction() {
    let mut g = Game::shell(23, RulesPreset::Classic);
    g.flags
        .extend(["unlock_sun".into(), "character_tunnelman".into()]);
    g.load_hub(HubKind::Scores);
    let portal = g
        .world
        .entities
        .iter()
        .find(|entity| entity.alive && entity.object == "oXSun")
        .expect("unlocked Sun portal")
        .pos;
    // Give the actual Game::step portal check authored-style support under
    // the controlled player position, then activate the real portal.
    for x in 1..=3 {
        g.world.set_tile(x, 4, "oBlock");
    }
    g.player.pos = Vec2::new(portal.x + 8.0, portal.y + 8.0);
    g.player.previous_pos = g.player.pos;
    g.player.state = PlayerState::Standing;
    g.player.grounded = true;
    g.step(&InputFrame {
        up: true,
        ..InputFrame::default()
    });
    assert!(g.player.is_exiting(), "Game::step starts the portal exit");
    assert_eq!(g.ending.as_ref().unwrap().portal, Some(HubPortal::Sun));
    finish_portal(&mut g);
    assert!(g.flags.contains("hub_destination:sun"));
    assert_eq!(g.data.get("cleanSolids"), Some(&1.0));

    // The host's portal handoff creates the authored challenge room while
    // preserving globals written by the departing Animation End.
    g.load_hub(HubKind::Sun);
    assert_eq!(g.world.name, "rSun");
    assert_eq!(g.data.get("cleanSolids"), Some(&1.0));
    assert!(g.flags.contains("character_tunnelman"));

    // Match the established source mattock Animation End fixture while
    // keeping the portal-created Sun room and its clean global active.
    for x in 4..=7 {
        g.world.set_tile(x, 10, "oBlock");
    }
    g.world.set_tile(6, 9, "oBrick");
    let rubble_before = g
        .world
        .entities
        .iter()
        .filter(|entity| entity.alive && entity.object.starts_with("oRubble"))
        .count();
    g.player.pos = Vec2::new(80.0, 152.0);
    g.player.previous_pos = g.player.pos;
    g.player.state = PlayerState::Standing;
    g.player.grounded = true;
    g.player.facing = 1;
    g.player.attack_timer = 12;
    g.player.set_sprite("sTunnelAttackL");
    let hit_id = g.world.spawn("oMattockHit", Vec2::new(96.0, 152.0));
    let hit = g.world.entity_mut(hit_id).unwrap();
    hit.set_sprite("sMattockHitR");
    hit.animation = (crate::catalog::sprite_frame_count(&hit.sprite) - 1) as f64 + 0.5;
    g.step(&InputFrame::default());
    assert_eq!(g.world.tile(6, 9).unwrap().object, "");
    assert_eq!(
        g.world
            .entities
            .iter()
            .filter(|entity| entity.alive && entity.object.starts_with("oRubble"))
            .count(),
        rubble_before,
        "the mattock destroys a brick without emitting rubble"
    );

    // Exercise the source brick-destruction callback on the authored
    // challenge-room brick at (80, 176), using a real Game::step blast.
    for x in 4..=7 {
        g.world.set_tile(x, 10, "");
    }
    assert_eq!(g.world.tile(5, 11).unwrap().object, "oBrick");
    g.player.cheat_invulnerable = true;
    let rubble_before = g
        .world
        .entities
        .iter()
        .filter(|entity| entity.alive && entity.object.starts_with("oRubble"))
        .count();
    g.world.spawn("oExplosion", Vec2::new(88.0, 184.0));
    g.step(&InputFrame::default());
    assert_eq!(g.world.tile(5, 11).unwrap().object, "");
    assert_eq!(
        g.world
            .entities
            .iter()
            .filter(|entity| entity.alive && entity.object.starts_with("oRubble"))
            .count(),
        rubble_before,
        "the source exit cleanup flag suppresses brick rubble"
    );
}
#[test]
fn moon_contact_damage_does_not_invent_a_stun() {
    let mut g = loaded(HubKind::Moon);
    for _ in 0..70 {
        g.step(&InputFrame::default());
    }
    assert_eq!(g.player.health, 8.0);
    let target = g
        .world
        .entities
        .iter()
        .find(|e| e.alive && e.object == "oBatTarget")
        .unwrap()
        .id;
    for e in &mut g.world.entities {
        if e.object == "oBatTarget" && e.id != target {
            e.alive = false;
        }
    }
    let e = g.world.entity_mut(target).unwrap();
    e.pos = Vec2::new(176.0, 116.0);
    e.previous_pos = e.pos;
    g.player.pos = Vec2::new(184.0, 128.0);
    g.player.previous_pos = g.player.pos;
    g.player.vel = Vec2::default();
    g.player.invincible = 0;
    g.step(&InputFrame::default());
    assert_eq!(g.player.health, 7.0);
    assert_eq!(g.player.stun, 0);
    assert_eq!(g.player.invincible, 30);
    assert_eq!(g.player.data["blink"], 30.);
    assert_eq!(g.data["baskets"], 0.0);
}
#[test]
fn moon_arrow_collision_refreshes_targets_before_later_arrow_in_real_step() {
    let mut g = loaded(HubKind::Moon);
    for _ in 0..70 {
        g.step(&InputFrame::default());
    }
    let id = g
        .world
        .entities
        .iter()
        .find(|e| e.object == "oBatTarget")
        .unwrap()
        .id;
    let e = g.world.entity_mut(id).unwrap();
    e.pos = Vec2::new(160.0, 100.0);
    e.previous_pos = e.pos;
    e.data.insert("dir".into(), 1.0);
    let arrow = g.world.spawn("oArrow", Vec2::new(144.0, 106.0));
    g.world.entity_mut(arrow).unwrap().vel = Vec2::new(20.0, 0.0);
    // The first hit creates its replacement at (160,-64). Classic
    // refreshes the BatTarget count before processing the next Arrow, so
    // this already-present projectile hits that replacement this tick.
    let later_arrow = g.world.spawn("oArrow", Vec2::new(162.0, -60.0));
    g.step(&InputFrame::default());
    assert!(g.world.entity(id).is_none());
    assert!(g.world.entity(arrow).is_none());
    assert!(g.world.entity(later_arrow).is_none());
    assert_eq!(g.data["baskets"], 2.0);
    assert!(
        g.world
            .entities
            .iter()
            .any(|e| e.object == "oBatTarget" && e.pos == Vec2::new(160.0, -64.0))
    );
    assert_eq!(
        g.world
            .entities
            .iter()
            .filter(|e| e.object == "oBlood")
            .count(),
        6
    );
}
#[test]
fn moon_death_stops_timer_without_timeout_door_replacement() {
    let mut g = loaded(HubKind::Moon);
    for _ in 0..70 {
        g.step(&InputFrame::default());
    }
    g.data.insert("baskets".into(), 23.0);
    g.player.health = 0.0;
    g.step(&InputFrame::default());
    assert_eq!(g.state, RunState::Dead);
    assert_eq!(g.data["mini2"], 23.0);
    assert_eq!(g.data["timer"], -1.0);
    assert!(g.world.entities.iter().any(|e| e.object == "oEntrance"));
    assert!(!g.world.entities.iter().any(|e| e.object == "oXScores"));
    assert_eq!(
        g.world
            .entities
            .iter()
            .filter(|e| e.object == "oBatTarget")
            .count(),
        3
    );
}
#[test]
fn integrated_sun_protection_and_stars_kill_recording_match_source() {
    let mut sun = loaded(HubKind::Sun);
    sun.data.insert("points".into(), 42.0);
    sun.world
        .entities
        .iter_mut()
        .find(|e| e.object == "oDamsel")
        .unwrap()
        .health = 0;
    sun.step(&InputFrame::default());
    // The room controller follows Player Step in source object order.
    // Losing the damsel zeros health now; Player observes death next Step.
    assert_eq!(sun.player.health, 0.0);
    assert_eq!(sun.state, RunState::Playing);
    sun.step(&InputFrame::default());
    assert_eq!(sun.state, RunState::Dead);
    assert_eq!(sun.data["mini1"], 42.0);
    let mut stars = loaded(HubKind::Stars);
    for _ in 0..100 {
        stars.step(&InputFrame::default());
    }
    let shop = stars
        .world
        .entities
        .iter()
        .find(|e| e.object == "oShopkeeper2")
        .unwrap()
        .id;
    assert_eq!(stars.world.entity(shop).unwrap().health, 20);
    stars.world.entity_mut(shop).unwrap().health = 0;
    stars.step(&InputFrame::default());
    assert_eq!(stars.data["stars_kills"], 1.0);
    assert_eq!(stars.data.get("kills").copied().unwrap_or(0.0), 0.0);
    assert!(!stars.flags.contains("murderer"));
}

#[test]
fn stars_death_score_is_snapshotted_before_later_keeper_step() {
    let mut stars = loaded(HubKind::Stars);
    for _ in 0..100 {
        stars.step(&InputFrame::default());
    }
    let shop = stars
        .world
        .entities
        .iter()
        .find(|entity| entity.alive && entity.object == "oShopkeeper2")
        .unwrap()
        .id;

    // Player's resource (319) runs before Shopkeeper2 (702). Classic
    // snapshots the Stars score in Player Step, then the keeper's Step
    // credits its same-frame death to the still-live room counter.
    stars.player.health = 0.0;
    stars.world.entity_mut(shop).unwrap().health = 0;
    stars.step(&InputFrame::default());

    assert_eq!(stars.data["stars_kills"], 1.0);
    assert_eq!(stars.data["mini3"], 0.0);
    assert_eq!(stars.data["challenge_highscore"], 0.0);
    assert!(stars.flags.contains("hub_challenge_finished"));
    assert!(stars.flags.contains("source_highscore_update_pending"));
}

#[test]
fn moon_timeout_return_restores_source_scores_door_position() {
    let mut g = loaded(HubKind::Moon);
    g.data.insert("timer".into(), 1.0);
    g.data.insert("hub_alarm11".into(), 1.0);
    g.data.insert("baskets".into(), 42.0);
    g.step(&InputFrame::default());
    assert_eq!(g.data["mini2"], 42.0);
    assert_eq!(g.state, RunState::Playing);
    g.step(&InputFrame {
        up: true,
        ..InputFrame::default()
    });
    finish_portal(&mut g);
    assert!(g.flags.contains("hub_destination:scores"));
    assert!(g.flags.contains("scores_start:2"));
    g.flags.insert("unlock_moon".into());
    g.load_hub(HubKind::Scores);
    assert_eq!(g.player.pos, Vec2::new(72.0, 88.0));
    assert_eq!(g.player.pos, g.player.previous_pos);
    assert_eq!(g.data["arrows"], 0.0);
    for _ in 0..5 {
        g.step(&InputFrame::default());
    }
    assert!(g.player.grounded);
    assert_eq!(g.state, RunState::Playing);
}
#[test]
fn title_shortcut_geometry_matches_all_donation_stages() {
    for (stage, flag) in [
        (0, None),
        (1, Some("shortcut_5")),
        (2, Some("shortcut_9")),
        (3, Some("shortcut_13")),
    ] {
        let mut flags = BTreeSet::new();
        if let Some(flag) = flag {
            flags.insert(flag.into());
        }
        let w = world(HubKind::Title, &flags);
        let ladder = w
            .tile(22, 6)
            .is_some_and(|tile| tile.object == "oLadderOrange");
        assert_eq!(ladder, stage >= 1, "stage {stage}: ladder");
        assert_eq!(
            w.tile(20, 6).is_some_and(|tile| tile.object == "oBrick"),
            stage == 0,
            "stage {stage}: blocking brick 320,96"
        );
        assert_eq!(
            w.tile(21, 6).is_some_and(|tile| tile.object == "oBrick"),
            stage == 0,
            "stage {stage}: blocking brick 336,96"
        );
        assert!(
            w.entities.iter().any(|e| e.object == "oXShortcut5"),
            "source-authored first shortcut remains"
        );
        assert_eq!(
            w.entities.iter().any(|e| e.object == "oXShortcut9"),
            stage >= 2,
            "stage {stage}: level9 door"
        );
        assert_eq!(
            w.entities.iter().any(|e| e.object == "oLevel9Sign"),
            stage >= 2,
            "stage {stage}: level9 sign"
        );
        assert_eq!(
            w.entities.iter().any(|e| e.object == "oXShortcut13"),
            stage >= 3,
            "stage {stage}: level13 door"
        );
        assert_eq!(
            w.entities.iter().any(|e| e.object == "oLevel13Sign"),
            stage >= 3,
            "stage {stage}: level13 sign"
        );
    }
}
#[test]
fn later_shortcut_portals_require_their_completed_stage() {
    for (object, destination, flag) in [
        ("oXShortcut9", "shortcut9", "shortcut_9"),
        ("oXShortcut13", "shortcut13", "shortcut_13"),
    ] {
        for unlocked in [false, true] {
            let mut g = challenge(HubKind::Title);
            let id = g.world.spawn(object, Vec2::new(600.0, 64.0));
            let bounds = g.world.entity(id).unwrap().bounds();
            g.player.pos = Vec2::new(bounds.x + bounds.w / 2.0, bounds.y + bounds.h / 2.0);
            g.player.grounded = true;
            g.player.state = PlayerState::Standing;
            if unlocked {
                g.flags.insert(flag.into());
            }
            g.step(&InputFrame {
                up: true,
                ..InputFrame::default()
            });
            finish_portal(&mut g);
            assert_eq!(
                g.flags.contains(&format!("hub_destination:{destination}")),
                unlocked,
                "{object} unlocked={unlocked}"
            );
        }
    }
}

#[test]
fn authored_level_five_shortcut_works_without_a_tunnel_unlock() {
    // Seed zero makes the source Lake lottery win. Reset after hub Create
    // callbacks so this portal regression exercises that exact draw.
    let mut g = challenge_with_seed(HubKind::Title, 0);
    assert!(!ShortcutUnlocks::from_flags(&g.flags).ladder);
    assert!(g.world.entities.iter().any(|e| e.object == "oXShortcut5"));

    // The source room's fixed level-five door is at (80,128), above the
    // authored floor. Exercise the same hub input controller used by the
    // Game::step dispatcher without bypassing portal eligibility.
    g.player.pos = Vec2::new(88.0, 136.0);
    g.player.previous_pos = g.player.pos;
    g.player.grounded = true;
    g.player.state = PlayerState::Standing;
    g.step(&InputFrame {
        up: true,
        ..InputFrame::default()
    });
    assert!(g.player.is_exiting());
    finish_portal(&mut g);
    assert!(g.flags.contains("hub_destination:shortcut5"));
    g.rng = crate::Rng::new_canonical(0);
    g.start_from_hub(false, 5);
    assert_eq!(g.world.level, 5);
    assert_eq!(g.world.name, "Jungle");
    assert!(g.flags.contains("used_shortcut"));
    assert_eq!(g.state, RunState::Playing);
}
#[test]
fn record_thresholds_and_valid_win_time() {
    assert!(
        record_unlocks(199999, Some(601.0), 119, 7)
            .iter()
            .all(|f| !f.starts_with("unlock_"))
    );
    let flags = record_unlocks(200000, Some(600.0), 120, 8);
    for key in [
        "unlock_sun",
        "unlock_moon",
        "unlock_stars",
        "unlock_damsel",
        "unlock_tunnel_man",
    ] {
        assert!(flags.contains(key));
    }
    assert!(!record_unlocks(0, Some(0.0), 0, 0).contains("unlock_moon"));
    assert!(
        !record_unlocks(0, Some(960.0), 0, 0)
            .iter()
            .any(|f| f.starts_with("trophy_time_"))
    );
    assert!(record_unlocks(50000, Some(959.0), 80, 4).contains("trophy_money_1"));
}
#[test]
fn source_portal_requests_destination_without_advancing_campaign() {
    let mut g = challenge(HubKind::Title);
    let door = g
        .world
        .entities
        .iter()
        .find(|e| e.object == "oXStart")
        .unwrap()
        .bounds();
    g.player.pos = Vec2::new(door.x + door.w / 2.0, door.y + door.h / 2.0);
    g.player.grounded = true;
    g.player.state = PlayerState::Standing;
    g.step(&InputFrame {
        up: true,
        ..InputFrame::default()
    });
    finish_portal(&mut g);
    assert!(g.flags.contains("hub_destination:campaign"));
    assert_eq!(g.world.level, 0);
}
#[test]
fn sun_intro_damsel_loss_records_when_player_enters_death() {
    let mut g = loaded(HubKind::Sun);
    g.data.insert("points".into(), 42.0);
    g.world
        .entities
        .iter_mut()
        .find(|e| e.object == "oDamsel")
        .unwrap()
        .health = 0;

    g.step(&InputFrame::default());
    assert_eq!(g.player.health, 0.0);
    assert_eq!(g.state, RunState::Playing);
    assert!(!g.data.contains_key("mini1"));
    assert!(!g.flags.contains("hub_challenge_finished"));

    g.step(&InputFrame::default());
    assert_eq!(g.state, RunState::Dead);
    assert_eq!(g.data["mini1"], 42.0);
    assert!(g.flags.contains("hub_challenge_finished"));
}

#[test]
fn sun_intro_damsel_loss_does_not_finish_before_ankh_revival() {
    let mut g = loaded(HubKind::Sun);
    g.data.insert("points".into(), 42.0);
    g.player.equipment.insert("Ankh".into());
    g.world
        .entities
        .iter_mut()
        .find(|e| e.object == "oDamsel")
        .unwrap()
        .health = 0;

    // The room Step zeros life after Player Step, so no score is committed
    // until the next Player Step handles the fatal life value.
    g.step(&InputFrame::default());
    assert_eq!(g.player.health, 0.0);
    assert_eq!(g.state, RunState::Playing);
    assert!(!g.data.contains_key("mini1"));
    assert!(!g.flags.contains("hub_challenge_finished"));

    // Ankh revives in Player Step, then the still-running intro room Step
    // zeros life again. This must not have recorded a completed challenge.
    g.step(&InputFrame::default());
    assert_eq!(g.player.health, 0.0);
    assert!(!g.player.has("Ankh"));
    assert_eq!(g.state, RunState::Playing);
    assert!(!g.data.contains_key("mini1"));
    assert!(!g.flags.contains("hub_challenge_finished"));

    g.step(&InputFrame::default());
    assert_eq!(g.state, RunState::Dead);
    assert_eq!(g.data["mini1"], 42.0);
    assert!(g.flags.contains("hub_challenge_finished"));
}
#[test]
fn sun_damsel_loss_after_intro_still_uses_the_game_over_draw_status() {
    let mut g = loaded(HubKind::Sun);
    for _ in 0..70 {
        g.step(&InputFrame::default());
    }
    assert_eq!(g.data["hub_draw_status"], 3.0);
    for e in &mut g.world.entities {
        if e.object == "oDamsel" {
            e.health = 0;
        }
    }

    g.step(&InputFrame::default());

    assert_eq!(g.player.health, 0.0);
    assert_eq!(g.state, RunState::Playing);
    assert!(!g.flags.contains("hub_challenge_finished"));
    assert!(!g.data.contains_key("mini1"));

    g.step(&InputFrame::default());

    assert_eq!(g.state, RunState::Dead);
    assert!(g.flags.contains("hub_challenge_finished"));
}

#[test]
fn sun_damsel_loss_is_ignored_after_the_game_over_status_changes() {
    let mut g = loaded(HubKind::Sun);
    g.game_over.draw_status = 3;
    g.world
        .entities
        .iter_mut()
        .find(|entity| entity.object == "oDamsel")
        .unwrap()
        .health = 0;

    g.step(&InputFrame::default());

    assert!(g.player.health > 0.0);
    assert_eq!(g.state, RunState::Playing);
}
#[test]
fn sun_setup_walls_initializes_authored_vines_even_with_low_graphics() {
    for low_graphics in [false, true] {
        for revision in [
            GenerationRevision::HistoricalV1,
            GenerationRevision::SourceClassicV2,
        ] {
            let mut game = Game::shell(7, RulesPreset::Classic);
            game.generation_revision = revision;
            if low_graphics {
                game.flags.insert("low_graphics".into());
            }
            game.load_hub(HubKind::Sun);
            assert_eq!(
                game.world
                    .tiles
                    .iter()
                    .filter(|t| t.object == "oVine")
                    .count(),
                12
            );
            for x in [7, 12] {
                for (y, expected) in [(2, "sVineSource"), (7, "sVineBottom")] {
                    let sprite = game.world.entities.iter().find_map(|e| {
                        (e.alive
                            && e.object == "oTerrainMetadata"
                            && e.pos == Vec2::new(x as f64 * 16.0 + 8.0, y as f64 * 16.0 + 8.0))
                        .then(|| e.text.get("terrain_sprite").map(String::as_str))
                        .flatten()
                    });
                    assert_eq!(
                        sprite,
                        (revision == GenerationRevision::SourceClassicV2).then_some(expected)
                    );
                }
            }
        }
    }
}

#[test]
fn sun_setup_walls_spur_lava_emits_particles_through_game_steps() {
    let mut game = Game::shell(7, RulesPreset::Classic);
    game.load_hub(HubKind::Sun);

    let lava = game
        .world
        .entities
        .iter()
        .filter(|entity| entity.alive && entity.object == "oLava")
        .collect::<Vec<_>>();
    let top_lava = lava
        .iter()
        .filter(|entity| entity.sprite == "sLavaTop")
        .count();
    assert!(top_lava > 0, "scrSetupWalls exposes the upper lava row");
    let spurter = lava
        .iter()
        .find(|entity| entity.value("spurt") == 1.0)
        .expect("one exposed lava tile takes the source one-in-four spurt roll");
    let spurt_time = spurter.value("spurt_time");
    assert!(spurt_time >= 100.0 && spurt_time <= 300.0);

    let particles_before = game
        .world
        .entities
        .iter()
        .filter(|entity| matches!(entity.object.as_str(), "oMagma" | "oFlame"))
        .count();
    for _ in 0..=(spurt_time as usize + 1) {
        game.step(&InputFrame::default());
    }
    let particles_after = game
        .world
        .entities
        .iter()
        .filter(|entity| matches!(entity.object.as_str(), "oMagma" | "oFlame"))
        .count();
    assert!(particles_after > particles_before);
}

#[test]
fn authored_rooms_have_source_dimensions_and_spawns() {
    let flags = BTreeSet::new();
    let title = world(HubKind::Title, &flags);
    assert_eq!((title.width, title.height), (40, 15));
    assert_eq!(title.entrance, Vec2::new(600.0, 184.0));
    let sun = world(HubKind::Sun, &flags);
    assert_eq!((sun.width, sun.height), (20, 16));
    assert_eq!(sun.entrance, Vec2::new(56.0, 168.0));
    assert!(sun.entities.iter().any(|e| e.object == "oDamsel"));
    assert!(
        sun.entities
            .iter()
            .any(|e| e.object == "oTerrainMetadata" && e.value("invincible") == 1.0)
    );
}
#[test]
fn gold_gates_are_independent() {
    let mut flags = BTreeSet::new();
    flags.insert("unlock_moon".into());
    let w = world(HubKind::Scores, &flags);
    assert!(w.entities.iter().any(|e| e.object == "oXMoon"));
    assert!(!w.entities.iter().any(|e| e.object == "oXSun"));
}
#[test]
fn sun_first_point_at_tick100() {
    let mut g = loaded(HubKind::Sun);
    for _ in 0..100 {
        g.step(&InputFrame::default());
    }
    assert_eq!(g.data["points"], 1.0);
    assert_eq!(g.player.health, 8.0);
}
#[test]
fn source_challenge_countdown_follows_same_frame_alarm_chaining() {
    for kind in [HubKind::Sun, HubKind::Moon, HubKind::Stars] {
        let mut g = loaded(kind);
        for (ticks, expected) in [(29, 0.0), (1, 1.0), (28, 1.0), (1, 2.0), (8, 2.0), (1, 3.0)] {
            for _ in 0..ticks {
                g.step(&InputFrame::default());
            }
            assert_eq!(
                g.data["hub_draw_status"], expected,
                "{kind:?} after {} room ticks",
                g.level_tick
            );
        }
    }
}
fn tick_hub(g: &mut Game) {
    tick(g, &InputFrame::default())
}
#[test]
fn moon_targets_and_timeout_follow_source_alarms() {
    let mut g = challenge(HubKind::Moon);
    for t in 1..=70 {
        g.level_tick = t;
        tick_hub(&mut g);
    }
    assert_eq!(
        g.world
            .entities
            .iter()
            .filter(|e| e.alive && e.object == "oBatTarget")
            .count(),
        3
    );
    g.data.insert("hub_alarm11".into(), 1.0);
    g.data.insert("timer".into(), 1.0);
    g.data.insert("baskets".into(), 105.0);
    g.step(&InputFrame::default());
    assert_eq!(g.data["mini2"], 99.0);
    assert_eq!(g.data["timer"], -1.0);
    assert!(
        g.world
            .entities
            .iter()
            .any(|e| e.alive && e.object == "oXScores")
    );
}

#[test]
fn target_wobble_uses_classic_degree_sine_in_each_source_path() {
    fn target(game: &mut Game, object: &str, x: f64) -> u64 {
        let id = game.world.spawn(object, Vec2::new(x, 100.0));
        let entity = game.world.entity_mut(id).unwrap();
        for (name, value) in [
            ("xMid", x),
            ("xDiff", 90.0),
            ("UP", 0.0),
            ("DOWN", 1.0),
            ("dir", 1.0),
            ("difficulty", 1.0),
            ("hard", 0.0),
            ("moveOff", 32.0),
            ("dying", 0.0),
            ("life", 20.0),
        ] {
            entity.data.insert(name.into(), value);
        }
        id
    }

    let mut bat_game = challenge(HubKind::Moon);
    bat_game.data.insert("timer".into(), 20.0);
    let bat = target(&mut bat_game, "oBatTarget", 200.0);
    bat_target_step(&mut bat_game, bat);
    let bat = bat_game.world.entity(bat).unwrap();
    assert!((bat.pos.x - 168.0).abs() < 1.0e-9);
    assert!((bat.value("xDiff") - 90.01).abs() < 1.0e-9);

    let mut moon_game = challenge(HubKind::Moon);
    moon_game.data.insert("timer".into(), 20.0);
    moon_game.level_tick = 71;
    let bat = target(&mut moon_game, "oBatTarget", 200.0);
    moon(&mut moon_game);
    let bat = moon_game.world.entity(bat).unwrap();
    assert!((bat.pos.x - 168.0).abs() < 1.0e-9);
    assert!((bat.value("xDiff") - 90.01).abs() < 1.0e-9);

    let mut target_game = challenge(HubKind::Moon);
    target_game.data.insert("timer".into(), 30.0);
    let id = target(&mut target_game, "oTarget", 240.0);
    target_step(&mut target_game, id);
    let target = target_game.world.entity(id).unwrap();
    assert!((target.pos.x - 176.0).abs() < 1.0e-9);
    assert!((target.value("xDiff") - 90.01).abs() < 1.0e-9);
}

#[test]
fn basketball_scores_dunk_shot_and_wall_bounce() {
    for (held, wall, score) in [(true, false, 1.0), (false, false, 2.0), (false, true, 3.0)] {
        let mut g = challenge(HubKind::Moon);
        let rim = g.world.spawn("oRim", Vec2::new(100.0, 100.0));
        let pos = {
            let r = g.world.entity(rim).unwrap().bounds();
            Vec2::new(r.x + r.w / 2.0, r.y + r.h / 2.0)
        };
        let id = g.world.spawn("oBasketball", pos);
        let b = g.world.entity_mut(id).unwrap();
        b.held = held;
        b.vel.y = 1.0;
        b.data.insert("wallBounce".into(), f64::from(wall));
        g.player.state = PlayerState::Falling;
        basketball(&mut g);
        assert_eq!(g.data["baskets"], score);
        basketball(&mut g);
        assert_eq!(g.data["baskets"], score);
    }
}
#[test]
fn actual_tutorial_return_door_preserves_unlocks_and_clears_run() {
    let mut g = Game::tutorial(11, RulesPreset::Classic);
    g.flags.insert("shortcut_5".into());
    g.flags.insert("wanted".into());
    g.flags.insert("darkLevel".into());
    g.flags.insert("snakePit".into());
    g.player.money = 12345;
    g.data.insert("kali_punish".into(), 1.);
    g.data.insert("kali_gift".into(), 1.);
    g.data.insert("currLevel".into(), 16.);
    g.data.insert("shake_toggle".into(), 1.);
    g.data.insert("message_timer".into(), 100.);
    g.data.insert("mini1".into(), 21.);
    g.data.insert("mini2".into(), 22.);
    g.data.insert("mini3".into(), 23.);
    g.data.insert("arrows".into(), 9.);
    g.player.bombs = 33.0;
    g.player.equipment.insert("Jetpack".into());
    for _ in 0..5 {
        g.step(&InputFrame::default());
    }
    assert!(g.player.grounded);
    assert_eq!(g.player.pos, Vec2::new(24., 72.));
    g.step(&InputFrame {
        up: true,
        ..Default::default()
    });
    finish_portal(&mut g);
    assert!(g.flags.contains("hub_destination:title"));
    assert!(g.flags.contains("title_start:3"));
    g.load_hub(HubKind::Title);
    assert_eq!(g.player.pos, Vec2::new(344., 184.));
    assert_eq!(
        (g.player.health, g.player.bombs, g.player.ropes),
        (4.0, 4.0, 4.0)
    );
    assert_eq!(g.player.money, 0);
    assert!(g.player.equipment.is_empty());
    assert_eq!(g.data["currLevel"], 1.);
    assert_eq!(g.data["shake_toggle"], 0.);
    assert_eq!(g.data["shakeToggle"], 0.);
    assert_eq!(g.data["message_timer"], 0.);
    assert_eq!(
        [g.data["mini1"], g.data["mini2"], g.data["mini3"]],
        [0., 0., 0.]
    );
    assert_eq!(g.data["arrows"], 0.);
    assert!(!g.flags.contains("darkLevel"));
    assert!(!g.flags.contains("snakePit"));
    assert!(!g.flags.contains("wanted"));
    assert!(g.flags.contains("shortcut_5"));
    assert_eq!(g.data["kali_punish"], 0.);
    assert_eq!(g.data["kali_gift"], 0.);
    g.step(&InputFrame::default());
    assert!(
        !g.world
            .entities
            .iter()
            .any(|e| e.alive && e.object == "oBall")
    );
}

#[test]
fn living_hub_entries_apply_room_specific_source_resets() {
    let mut g = Game::shell(3, RulesPreset::Classic);
    for flag in ["lake", "cemetary", "cemetery"] {
        g.flags.insert(flag.into());
    }
    g.load_hub(HubKind::Title);
    for flag in ["lake", "cemetary", "cemetery"] {
        assert!(!g.flags.contains(flag));
    }
    for flag in ["dark", "darkLevel", "snake_pit", "snakePit"] {
        g.flags.insert(flag.into());
    }
    g.data.insert("currLevel".into(), 16.0);
    g.data.insert("message_timer".into(), 100.0);
    g.player.equipment.insert("Jordans".into());
    g.player.equipment.insert("Compass".into());
    g.load_hub(HubKind::Scores);
    for flag in ["dark", "darkLevel", "snake_pit", "snakePit"] {
        assert!(!g.flags.contains(flag));
    }
    assert!(!g.player.has("Jordans"));
    assert_eq!(g.data["currLevel"], 1.0);
    assert_eq!(g.data["message_timer"], 0.0);
    assert!(
        g.player.has("Compass"),
        "room reset must not wipe unrelated equipment"
    );
}
#[test]
fn healed_dead_corpse_cannot_use_portals_and_hub_return_resets_inventory() {
    let mut g = loaded(HubKind::Title);
    let portal = g
        .world
        .entities
        .iter()
        .find(|e| crate::catalog::is_a(&e.object, "oXStart"))
        .unwrap()
        .pos;
    g.player.pos = Vec2::new(portal.x + 8., portal.y + 8.);
    g.player.grounded = true;
    g.player.health = 1.0;
    g.player.state = PlayerState::Dead;
    g.state = RunState::Dead;
    g.player.money = 10000;
    g.player.equipment.insert("Kapala".into());
    activate_portal(&mut g);
    assert!(!g.flags.iter().any(|f| f.starts_with("hub_destination:")));
    g.load_hub(HubKind::Scores);
    assert_eq!(g.player.health, 4.0);
    assert_eq!(g.player.money, 0);
    assert!(g.player.equipment.is_empty());
}

#[test]
fn held_up_binding_activates_title_portal_after_landing() {
    let mut g = loaded(HubKind::Title);
    let door = g
        .world
        .entities
        .iter()
        .find(|e| e.object == "oXStart")
        .unwrap()
        .pos;
    let start = Vec2::new(door.x, door.y - 32.0);
    g.player.pos = start;
    g.player.previous_pos = start;
    g.player.vel = Vec2::default();
    g.player.state = PlayerState::Falling;
    g.player.grounded = false;

    // Up is bound to the source door action. Its press edge occurs while
    // airborne, then the held level must remain effective on landing.
    g.step(&InputFrame {
        up: true,
        up_pressed: true,
        ..Default::default()
    });
    assert_eq!(g.state, RunState::Playing);
    assert!(!crate::player::source_platform_grounded(&g));

    let mut landed = false;
    for _ in 0..30 {
        g.step(&InputFrame {
            up: true,
            ..Default::default()
        });
        landed |= crate::player::source_platform_grounded(&g);
        if g.state == RunState::Ending {
            break;
        }
    }

    assert!(landed, "player should land while Exit remains held");
    assert!(
        g.world.entities.iter().any(|e| {
            e.object == "oXStart"
                && e.mask_contains(g.player.pos, crate::CollisionPrecision::BoundingBox)
        }),
        "player should be standing in the authored start portal: {:?}",
        g.player.pos
    );
    let ending = g
        .ending
        .as_ref()
        .expect("held Exit should activate the portal after landing");
    assert_eq!(ending.kind, crate::ending::EndingKind::HubPortal);
    assert_eq!(ending.portal, Some(HubPortal::Start));
}

#[test]
fn acknowledged_level_death_clears_source_run_globals_before_scores_room() {
    let mut g = Game::shell(41, RulesPreset::Classic);
    g.data.insert("marketChance".into(), 73.0);
    g.data.insert("goldChance".into(), 29.0);
    g.data.insert("probDarkLevel".into(), 3.0);
    g.data.insert("currLevel".into(), 12.0);
    g.data.insert("levelType".into(), 3.0);
    g.data.insert("time".into(), 120_000.0);
    g.data.insert("kills".into(), 7.0);
    g.flags.extend([
        "made_market_entrance".into(),
        "made_gold_entrance".into(),
        "ghost_exists".into(),
        "murderer".into(),
    ]);
    g.player.money = 1_000;
    g.player.equipment.insert("Jetpack".into());
    g.world.spawn("oExplosion", g.player.pos);

    g.step(&InputFrame::default());
    assert_eq!(g.state, RunState::Dead);
    g.step(&InputFrame {
        attack_pressed: true,
        ..Default::default()
    });
    assert_eq!(g.state, RunState::Dead, "first edge skips the reveal");
    g.step(&InputFrame {
        attack_pressed: true,
        ..Default::default()
    });
    assert_eq!(g.state, RunState::Transition);
    assert_eq!(g.lifetime_stats.level_deaths[0], 1);

    // The host completes the acknowledged room transition here, as source
    // room_goto(rHighscores) does after scrClearGlobals in Player Step.
    g.load_hub(HubKind::Scores);

    assert_eq!(g.data["marketChance"], 160.0);
    assert_eq!(g.data["goldChance"], 160.0);
    assert_eq!(g.data["probDarkLevel"], 12.0);
    assert_eq!(g.data["currLevel"], 1.0);
    assert_eq!(g.data["levelType"], 0.0);
    assert_eq!(g.data["time"], 0.0);
    assert_eq!(g.data["kills"], 0.0);
    for flag in [
        "made_market_entrance",
        "made_gold_entrance",
        "ghost_exists",
        "murderer",
    ] {
        assert!(!g.flags.contains(flag), "run flag {flag} survived death");
    }
    assert!(g.flags.contains("no_dark_level"));
    assert_eq!(g.player.health, 4.0);
    assert_eq!((g.player.bombs, g.player.ropes), (4.0, 4.0));
    assert_eq!(g.player.money, 0);
    assert!(g.player.equipment.is_empty());
    assert_eq!(g.lifetime_stats.level_deaths[0], 1);
}
#[test]
fn fresh_title_has_source_hint_and_barriers_then_walks_to_first_start_tutorial() {
    let mut g = Game::shell(3, RulesPreset::Classic);
    assert!(
        !g.flags.contains("first_time"),
        "raw core shell has no profile policy"
    );
    g.flags.insert("first_time".into());
    g.load_hub(HubKind::Title);
    let hands: Vec<_> = g
        .world
        .entities
        .iter()
        .filter(|e| e.object == "oHintHand")
        .collect();
    assert_eq!(hands.len(), 1);
    assert_eq!(hands[0].pos, Vec2::new(384., 144.));
    for (x, y) in [(20, 10), (21, 10), (21, 11)] {
        assert_eq!(g.world.tile(x, y).unwrap().object, "oBrick");
    }
    // Reach the authored start door by actual controller steps from the
    // source completed-intro position rather than teleporting into it.
    for _ in 0..150 {
        if g.player.pos.x <= 394. {
            break;
        }
        g.step(&InputFrame {
            left: true,
            ..Default::default()
        });
    }
    assert!(
        (384. ..400.).contains(&g.player.pos.x),
        "player must reach start door"
    );
    g.step(&InputFrame {
        up: true,
        ..Default::default()
    });
    finish_portal(&mut g);
    assert!(g.flags.contains("hub_destination:tutorial"));
    assert!(g.flags.contains("onboarding_consumed"));
    assert!(!g.flags.contains("first_time"));
    assert_eq!(
        (g.world.level, g.player.bombs, g.player.ropes),
        (0, 0.0, 2.0)
    );
    g.load_hub(HubKind::Title);
    assert!(!g.world.entities.iter().any(|e| e.object == "oHintHand"));
    assert_eq!(g.world.tile(21, 11).unwrap().object, "");
}

#[test]
fn manual_authored_tutorial_does_not_consume_first_time() {
    let mut g = Game::shell(4, RulesPreset::Classic);
    g.flags.insert("first_time".into());
    g.load_hub(HubKind::Title);
    let portal = g
        .world
        .entities
        .iter()
        .find(|e| e.object == "oXTutorial")
        .unwrap()
        .pos;
    // The fresh-profile barrier covers this door in the authored title.
    // Isolate the portal policy without weakening the geometry assertion
    // in the natural first-start test above.
    g.world.set_tile(21, 11, "");
    g.player.pos = Vec2::new(portal.x + 8., portal.y + 8.);
    g.player.previous_pos = g.player.pos;
    g.player.vel = Vec2::default();
    g.player.grounded = true;
    g.player.state = PlayerState::Standing;
    g.step(&InputFrame {
        up: true,
        ..Default::default()
    });
    finish_portal(&mut g);
    assert!(g.flags.contains("hub_destination:tutorial"));
    assert!(g.flags.contains("first_time"));
    assert!(!g.flags.contains("onboarding_consumed"));
    assert_eq!((g.player.bombs, g.player.ropes), (0.0, 2.0));
}
#[test]
fn explicit_unskipped_intro_has_barriers_but_no_early_hint_hand() {
    let flags = BTreeSet::from(["first_time".into(), "title_start:0".into()]);
    let title = world(HubKind::Title, &flags);
    assert!(!title.entities.iter().any(|e| e.object == "oHintHand"));
    assert_eq!(title.tile(21, 11).unwrap().object, "oBrick");
}
