use super::rooms::SOURCE_CUSTOM_ROOM_LAYOUT_FLAGS;
use super::*;

fn custom_room_with_wanted_exit(wanted: &str, linked: bool) -> Game {
    let mut game = Game::shell(1, RulesPreset::Classic);
    match wanted {
        "murderer" => {
            game.flags.insert("murderer".into());
        }
        "thief" => {
            game.data.insert("thiefLevel".into(), 1.0);
        }
        _ => unreachable!(),
    }

    let mut level = level::Level::default();
    level.set_tile(10, 8, 'X').unwrap();
    level.set_tile(30, 8, 'X').unwrap();
    if linked {
        game.load_custom(&level::Level::default(), "first", "");
        game.continue_custom(&level, "second", "first");
    } else {
        game.load_custom(&level, "wanted-exits", "");
    }
    game
}

#[test]
fn linked_custom_room_clears_only_scrlevelgen_layout_flags_before_path_setup() {
    let mut fixture = None;
    for seed in 0..256 {
        let mut first = Game::shell(seed, RulesPreset::Classic);
        first.flags.extend(
            ["murderer", "lake", "genBlackMarket", "made_black_market"]
                .into_iter()
                .map(str::to_owned),
        );
        first.load_custom(&level::Level::default(), "first", "");
        // Use an actually selected prior-room flag so this exercises the
        // linked carryover that scrLevelGen resets on every invocation.
        if !first.flags.contains("snake_pit") {
            continue;
        }

        let mut expected = first.clone();
        for flag in SOURCE_CUSTOM_ROOM_LAYOUT_FLAGS {
            expected.flags.remove(flag);
        }
        expected.continue_custom(&level::Level::default(), "second", "first");
        // Avoid a seed where the next room independently rolls a new
        // special layout, so the comparison isolates the stale flag.
        if SOURCE_CUSTOM_ROOM_LAYOUT_FLAGS
            .iter()
            .any(|flag| expected.flags.contains(*flag))
        {
            continue;
        }
        fixture = Some((first, expected.world.source_room_path));
        break;
    }
    let (mut linked, expected_path) = fixture.expect("find linked source-path fixture");
    for flag in SOURCE_CUSTOM_ROOM_LAYOUT_FLAGS {
        linked.flags.insert(flag.into());
    }

    linked.continue_custom(&level::Level::default(), "second", "first");

    assert_eq!(linked.world.source_room_path, expected_path);
    assert!(
        SOURCE_CUSTOM_ROOM_LAYOUT_FLAGS
            .iter()
            .all(|flag| !linked.flags.contains(*flag))
    );
    for persistent in ["murderer", "lake", "genBlackMarket", "made_black_market"] {
        assert!(linked.flags.contains(persistent), "lost {persistent}");
    }
}

#[test]
fn wanted_exit_keepers_exist_before_first_custom_room_draw_and_do_not_duplicate() {
    for wanted in ["murderer", "thief"] {
        for linked in [false, true] {
            let mut game = custom_room_with_wanted_exit(wanted, linked);
            let mut guards: Vec<_> = game
                .world
                .entities
                .iter()
                .filter(|entity| entity.alive && entity.object == "oShopkeeper")
                .collect();
            guards.sort_by_key(|entity| entity.creation_serial);
            assert_eq!(
                guards.iter().map(|entity| entity.pos).collect::<Vec<_>>(),
                [Vec2::new(176.0, 144.0), Vec2::new(496.0, 144.0)],
                "{wanted}, linked={linked}"
            );
            assert!(
                guards.iter().all(|guard| {
                    guard.state == 4 && guard.value("enemy_context_created") == 1.0
                })
            );

            game.step(&InputFrame::default());
            assert_eq!(
                game.world
                    .entities
                    .iter()
                    .filter(|entity| entity.alive && entity.object == "oShopkeeper")
                    .count(),
                2,
                "first dispatcher tick must not repeat room Create"
            );
        }
    }
}

#[test]
fn wanted_campaign_exit_keepers_exist_after_next_level_before_first_step() {
    for wanted in ["murderer", "thief"] {
        let mut game = Game::shell(8, RulesPreset::Classic);
        if wanted == "murderer" {
            game.flags.insert("murderer".into());
        } else {
            game.data.insert("thiefLevel".into(), 1.0);
        }
        game.data.insert("next_level".into(), 2.0);

        game.next_level();

        let mut exit_positions: Vec<_> = game
            .world
            .entities
            .iter()
            .filter(|entity| {
                entity.alive
                    && crate::catalog::is_a(&entity.object, "oExit")
                    && entity
                        .text
                        .get("type")
                        .map_or(entity.object != "oXMarket", |kind| kind == "Exit")
            })
            .map(|entity| entity.pos)
            .collect();
        exit_positions.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
        assert!(!exit_positions.is_empty(), "generated room has an exit");

        let mut guards: Vec<_> = game
            .world
            .entities
            .iter()
            .filter(|entity| entity.alive && entity.object == "oShopkeeper")
            .collect();
        guards.sort_by(|a, b| {
            a.pos
                .x
                .total_cmp(&b.pos.x)
                .then(a.pos.y.total_cmp(&b.pos.y))
        });
        assert_eq!(
            guards.iter().map(|guard| guard.pos).collect::<Vec<_>>(),
            exit_positions,
            "{wanted} guard placement before the first simulation step"
        );
        assert!(
            guards
                .iter()
                .all(|guard| { guard.state == 4 && guard.value("enemy_context_created") == 1.0 })
        );

        game.step(&InputFrame::default());
        assert_eq!(
            game.world
                .entities
                .iter()
                .filter(|entity| entity.alive && entity.object == "oShopkeeper")
                .count(),
            exit_positions.len(),
            "first dispatcher tick must not repeat room Create"
        );
    }
}

#[test]
fn historical_custom_entry_keeps_legacy_first_step_progression_timing() {
    let mut game = Game::legacy_shell(1, RulesPreset::Classic);
    game.flags.insert("murderer".into());
    let mut level = level::Level::default();
    level.set_tile(10, 8, 'X').unwrap();

    game.load_custom(&level, "historical", "");

    assert!(!game.data.contains_key("progression_initialized"));
    game.step(&InputFrame::default());
    assert!(game.data.contains_key("progression_initialized"));
}
