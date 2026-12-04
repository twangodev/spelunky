use super::*;

#[test]
fn source_climb_continuation_uses_active_ladder_family_points() {
    for object in ["oLadderOrange", "oLadderTop"] {
        for terrain in [true, false] {
            let mut world = World::new(4, 4, Area::Mines, 1);
            let index = 2 * world.width + 1;
            if terrain {
                world.set_tile(1, 2, object);
            } else {
                world.spawn(object, Vec2::new(16.0, 32.0));
            }
            let point = Vec2::new(24.0, 40.0);
            assert!(
                climbing_ladder_point(&world, point, true),
                "{object}/{terrain}"
            );

            if terrain {
                world.tiles[index].engine_active = false;
            } else {
                world.entities[0].engine_active = false;
            }
            assert!(
                !climbing_ladder_point(&world, point, true),
                "SourceClassicV2 collision_point must skip inactive {object}/{terrain}"
            );
            assert!(
                climbing_ladder_point(&world, point, false),
                "HistoricalV1 keeps its legacy predicate for {object}/{terrain}"
            );
        }
    }
}

#[test]
fn source_climb_down_input_drops_when_ladder_below_is_deactivated() {
    for (active, expected_state) in [(true, PlayerState::Climbing), (false, PlayerState::Falling)] {
        let mut game = Game::shell(1, RulesPreset::Classic);
        game.world = World::new(8, 8, Area::Mines, 1);
        game.world.set_tile(1, 3, "oLadderOrange");
        game.world.tiles[3 * game.world.width + 1].engine_active = active;
        game.player.pos = Vec2::new(24.0, 40.0);
        game.player.previous_pos = game.player.pos;
        game.player.state = PlayerState::Climbing;
        game.player.vel = Vec2::default();

        // Exercise the production controller directly so a surrounding
        // oLevel activation event cannot reactivate the deliberately
        // deactivated ladder before characterStepEvent runs.
        tick(
            &mut game,
            &InputFrame {
                down: true,
                ..Default::default()
            },
        );

        assert_eq!(
            game.player.state, expected_state,
            "SourceClassicV2 down continuation with active={active}"
        );
    }
}

#[test]
fn source_controller_side_probe_ignores_inactive_solid_tiles_and_entities() {
    for terrain in [true, false] {
        let mut game = Game::shell(1, RulesPreset::Classic);
        game.world = World::new(8, 8, Area::Mines, 1);
        if terrain {
            game.world.set_tile(2, 2, "oBlock");
            game.world.tiles[2 * game.world.width + 2].engine_active = false;
        } else {
            let id = game.world.spawn("oBlock", Vec2::new(32.0, 32.0));
            game.world.entity_mut(id).unwrap().engine_active = false;
        }
        // The right-edge collision_line is x=32, inside the inactive
        // block's mask. The controller must ignore it and keep momentum.
        game.player.pos = Vec2::new(27.0, 40.0);
        game.player.previous_pos = game.player.pos;
        game.player.state = PlayerState::Falling;
        game.player.vel = Vec2::new(3.0, 0.0);
        game.player.facing = 1;

        tick(
            &mut game,
            &InputFrame {
                right: true,
                ..Default::default()
            },
        );

        assert_eq!(
            game.player.pos.x, 29.0,
            "inactive solid terrain={terrain} must not stop the player"
        );
    }
}

#[test]
fn source_long_fall_rectangle_ignores_inactive_spring_traps() {
    for terrain in [true, false] {
        let mut game = Game::shell(1, RulesPreset::Classic);
        game.world = World::new(8, 8, Area::Mines, 1);
        if terrain {
            game.world.set_tile(2, 2, "oSpringTrap");
            game.world.tiles[2 * game.world.width + 2].engine_active = false;
        } else {
            let id = game.world.spawn("oSpringTrap", Vec2::new(32.0, 32.0));
            game.world.entity_mut(id).unwrap().engine_active = false;
        }
        game.player.pos = Vec2::new(40.0, 40.0);
        game.player.previous_pos = game.player.pos;
        game.player.state = PlayerState::Standing;
        game.player.data.insert("fall_timer".into(), 20.0);

        tick(&mut game, &InputFrame::default());

        assert_eq!(
            game.player.health, 3.0,
            "inactive spring trap terrain={terrain} must not suppress long-fall injury"
        );
        assert_eq!(game.player.stun, 60);
    }
}

#[test]
fn game_step_sinking_block_still_accepts_player_ledge_grab() {
    let mut game = Game::shell(1, RulesPreset::Classic);
    game.player.pos = Vec2::new(11.0, 73.0);
    game.player.state = PlayerState::Falling;
    game.world.spawn("oLava", Vec2::new(16.0, 96.0));
    let id = game.world.spawn("oPushBlock", Vec2::new(16.0, 80.0));
    // Adjacent grid-authored rows: ordinary gravity first drops the block
    // into the lava, then its own Step begins the fractional sinking.
    for _ in 0..5 {
        game.step(&InputFrame::default());
    }
    assert_eq!(game.player.pos, Vec2::new(11.0, 88.0));
    assert_eq!(game.player.state, PlayerState::Falling);
    assert!((game.world.entity(id).unwrap().pos.y - 83.2).abs() < 1e-10);
    // At the real controller's next ledge probe, (x+9,y-5)=(20,83)
    // lies in the canonical integer bbox but above the float sprite bbox.
    game.step(&InputFrame {
        right: true,
        ..Default::default()
    });
    assert_eq!(game.player.state, PlayerState::Hanging);
    assert_eq!(game.player.pos, Vec2::new(11.0, 88.0));
    assert_eq!(game.player.previous_pos, game.player.pos);
    assert!((game.world.entity(id).unwrap().pos.y - 83.25).abs() < 1e-10);
    assert_eq!(game.player.health, 4.0);
}

#[test]
fn literal_solid_point_does_not_inflate_query_by_one_thousandth() {
    for dynamic in [false, true] {
        let mut world = World::new(8, 8, Area::Mines, 1);
        if dynamic {
            world.spawn("oPushBlock", Vec2::new(16.0, 80.0));
        } else {
            world.set_tile(1, 5, "oBlock");
        }
        assert!(
            !solid_point(&world, Vec2::new(15.9995, 88.0)),
            "dynamic={dynamic}"
        );
        assert!(
            solid_point(&world, Vec2::new(16.0, 88.0)),
            "dynamic={dynamic}"
        );
        assert!(
            !solid_point(&world, Vec2::new(32.0, 88.0)),
            "dynamic={dynamic}"
        );
    }
}

#[test]
fn game_step_lava_sinking_block_uses_integer_point_bbox_and_smooth_position() {
    let mut game = Game::shell(1, RulesPreset::Classic);
    game.player.pos = Vec2::new(64.0, 40.0);
    game.world.spawn("oLava", Vec2::new(16.0, 80.0));
    // The first global gravity pass moves the integer-authored block down
    // one pixel; its source Step then sinks it by .05 on each real tick.
    let id = game.world.spawn("oPushBlock", Vec2::new(16.0, 79.0));
    for _ in 0..5 {
        game.step(&InputFrame::default());
    }
    let block = game.world.entity(id).unwrap();
    assert!((block.pos.y - 80.25).abs() < 1e-10, "{:?}", block.pos);
    assert!((block.sprite_bounds().y - 80.25).abs() < 1e-10);
    for (point, expected) in [
        (Vec2::new(24.0, 80.1), true),
        (Vec2::new(24.0, 96.1), false),
        (Vec2::new(15.9995, 88.0), false),
    ] {
        assert_eq!(
            solid_point(&game.world, point),
            expected,
            "player point {point:?}"
        );
        assert_eq!(
            game.world.solid_point_except(point, 0),
            expected,
            "world point {point:?}"
        );
    }
}

#[test]
fn natural_yeti_throw_keeps_source_standing_trait_for_long_fall_injury() {
    let mut game = Game::shell(7, RulesPreset::Classic);
    for x in 0..game.world.width {
        game.world.set_tile(x, 31, "oBlock");
    }
    let pos = game.player.pos;
    game.spawn("oYeti", Vec2::new(pos.x - 8.0, pos.y - 8.0));
    game.step(&InputFrame::default());
    assert!(game.player.is_stunned());
    assert_eq!(game.player.stun, 0);
    // The late enemy throw leaves the earlier FALLING trait intact for
    // the following prelude; only the next skipped controller forces it.
    assert_eq!(value(&game.player, "source_platform_grounded", 0.0), 0.0);
    game.step(&InputFrame::default());
    assert_eq!(value(&game.player, "source_platform_grounded", 0.0), 1.0);
    let mut injured = false;
    for _ in 0..120 {
        game.step(&InputFrame::default());
        if game.lifetime_stats.misc_deaths[3] != 0 {
            injured = true;
            break;
        }
    }
    assert!(
        injured,
        "the real throw's long descent must retain source ON_GROUND"
    );
    assert_eq!(game.state, RunState::Dead);
    assert_eq!(game.lifetime_stats.misc_deaths[3], 1);
    assert_eq!(value(&game.player, "wall_hurt", 0.0), 0.0);
    assert_eq!(game.player.stun, 60);
}

#[test]
fn natural_long_fall_creates_source_blood_then_poofs_with_immediate_rng() {
    for (floor, injury, blood_count) in [(20, 1, 0), (31, 10, 3)] {
        let mut game = Game::shell(7, RulesPreset::Classic);
        for x in 0..game.world.width {
            game.world.set_tile(x, floor, "oBlock");
        }
        let mut observed = false;
        for _ in 0..120 {
            let before = game.clone();
            game.step(&InputFrame::default());
            if !game
                .events
                .iter()
                .any(|e| matches!(e, GameEvent::Damage { amount } if *amount == injury))
            {
                continue;
            }
            observed = true;
            let fall_before = value(&before.player, "fall_timer", 0.0);
            assert!(
                fall_before > 16.0,
                "source long-fall injury requires a prior fallTimer > 16, got {fall_before}"
            );
            assert!(
                before.player.grounded,
                "the injury is recognized on the Player Step after source landing"
            );
            // The later source death checkpoint clamps lethal life to zero.
            assert_eq!(
                game.player.health,
                (before.player.health - f64::from(injury)).max(0.0)
            );
            assert_eq!(game.player.stun, 60);
            assert_eq!(game.player.invincible, 0);
            assert_eq!(value(&game.player, "fall_timer", -1.0), 0.0);
            assert_eq!(value(&game.player, "bounced", -1.0), 1.0);
            assert!(
                game.events
                    .iter()
                    .any(|e| matches!(e, GameEvent::Sound { name, .. } if name == "sndThud"))
            );
            assert!(
                !game
                    .events
                    .iter()
                    .any(|e| matches!(e, GameEvent::Sound { name, .. } if name == "sndHurt"))
            );
            let damage_index = game
                .events
                .iter()
                .position(
                    |event| matches!(event, GameEvent::Damage { amount } if *amount == injury),
                )
                .unwrap();
            let thud_index = game
                .events
                .iter()
                .position(
                    |event| matches!(event, GameEvent::Sound { name, .. } if name == "sndThud"),
                )
                .unwrap();
            assert!(
                damage_index < thud_index,
                "source subtracts health before sndThud"
            );
            let particles: Vec<_> = game
                .world
                .entities
                .iter()
                .filter(|e| matches!(e.object.as_str(), "oBlood" | "oPoof"))
                .collect();
            assert_eq!(particles.len(), blood_count + 2);
            assert!(
                particles[..blood_count]
                    .iter()
                    .all(|e| e.object == "oBlood")
            );
            assert!(particles[blood_count..].iter().all(|e| e.object == "oPoof"));
            assert_eq!(particles[blood_count].vel.x, -0.4);
            assert_eq!(particles[blood_count + 1].vel.x, 0.4);
            assert!(
                particles[blood_count..]
                    .iter()
                    .all(|e| { e.vel.y == 0.0 && e.image_speed() == 0.4 })
            );
            if injury == 1 {
                assert!(game.player.is_stunned());
                assert_eq!(
                    value(&game.player, "source_platform_grounded", 0.0),
                    1.0,
                    "the skipped controller preserves source STANDING during the injury"
                );
                assert_eq!(game.player.pos, before.player.pos);
                assert_eq!(
                    game.player.vel.y, 0.0,
                    "the source sets -3, applies bounced gravity, then resolves the supporting floor in this Step"
                );
                // Player (source object 319) runs before oPoof (691), so
                // each newly created Poof receives its same-tick Step.
                assert!((particles[0].pos.x - (before.player.pos.x - 4.4)).abs() < 1e-10);
                assert!((particles[1].pos.x - (before.player.pos.x + 4.4)).abs() < 1e-10);
                assert_eq!(particles[0].pos.y, before.player.pos.y + 6.0);
                assert_eq!(particles[1].pos.y, before.player.pos.y + 6.0);
            }
            // scrCreateBlood's Create draws happen immediately, before the
            // following Poofs or any later Player Step producers. Each
            // inherited Detritus Create draws x twice, y once, gravity once.
            let mut expected_rng = before.rng;
            for blood in &particles[..blood_count] {
                let vx = expected_rng.unit() * 4.0 - expected_rng.unit() * 4.0;
                let _vy = -1.0 - expected_rng.unit() * 2.0;
                let gravity = f64::from(1 + expected_rng.range(6)) * 0.1;
                assert_eq!(blood.vel.x, vx);
                assert_eq!(blood.value("gravity"), gravity);
                assert_eq!(blood.value("world_effect_initialized"), 1.0);
            }
            assert_eq!(game.rng.clone().next_u64(), expected_rng.next_u64());
            break;
        }
        assert!(
            observed,
            "authored floor {floor} must cause its natural fall injury"
        );
    }
}

#[test]
fn natural_landing_in_new_water_runs_fall_injury_before_bubble_create() {
    let mut game = Game::shell(7, RulesPreset::Classic);
    for x in 0..game.world.width {
        game.world.set_tile(x, 31, "oBlock");
    }
    for _ in 0..120 {
        if grounded_state(game.player.state)
            && game.player.vel.y == 0.0
            && value(&game.player, "fall_timer", 0.0) > 48.0
        {
            break;
        }
        game.step(&InputFrame::default());
    }
    assert_eq!(game.player.health, 4.0);
    assert!(value(&game.player, "fall_timer", 0.0) > 48.0);
    // Add an ordinary water instance at the natural landing, before the
    // next Player Step recognizes the landing injury. Player position,
    // velocity, fall timer, health, and swimming state are never injected.
    let pos = game.player.pos;
    game.spawn(
        "oWaterSwim",
        Vec2::new((pos.x / 16.0).floor() * 16.0, (pos.y / 16.0).floor() * 16.0),
    );
    let mut expected_rng = game.rng.clone();
    for _ in 0..3 {
        expected_rng.unit();
        expected_rng.unit();
        expected_rng.unit();
        expected_rng.range(6);
    }
    game.step(&InputFrame::default());
    assert_eq!(game.player.health, 0.0);
    assert_eq!(value(&game.player, "fall_timer", -1.0), 0.0);
    // Dry Player Steps keep bubbleTimer at its maximum. Water entry ticks
    // it down after the injury; it does not create an immediate bubble.
    assert_eq!(value(&game.player, "bubble_timer", -1.0), 19.0);
    let effects: Vec<_> = game
        .world
        .entities
        .iter()
        .filter(|e| {
            matches!(
                e.object.as_str(),
                "oSplash" | "oBlood" | "oPoof" | "oBubble"
            )
        })
        .map(|e| e.object.as_str())
        .collect();
    assert_eq!(
        effects,
        ["oSplash", "oBlood", "oBlood", "oBlood", "oPoof", "oPoof"]
    );
    assert_eq!(game.rng.clone().next_u64(), expected_rng.clone().next_u64());
    let bubble_velocity = -f64::from(1 + expected_rng.range(3)) * 0.1;
    for _ in 0..20 {
        game.step(&InputFrame::default());
    }
    assert_eq!(value(&game.player, "bubble_timer", -1.0), 20.0);
    let bubble = game
        .world
        .entities
        .iter()
        .find(|e| e.object == "oBubble")
        .unwrap();
    assert_eq!(bubble.vel.y, bubble_velocity);
    assert_eq!(game.rng.clone().next_u64(), expected_rng.next_u64());
}

#[test]
fn natural_long_fall_and_pit_deaths_record_the_source_counter_once() {
    for pit in [false, true] {
        let mut game = Game::shell(7, RulesPreset::Classic);
        if !pit {
            for x in 0..game.world.width {
                game.world.set_tile(x, 31, "oBlock");
            }
        }
        for _ in 0..160 {
            game.step(&InputFrame::default());
        }
        assert_eq!(game.state, RunState::Dead);
        assert_eq!(game.lifetime_stats.misc_deaths[if pit { 10 } else { 3 }], 1);
        assert_eq!(game.lifetime_stats.misc_deaths[if pit { 3 } else { 10 }], 0);

        // Authored editor rooms use the same controller but are excluded by
        // the source isRealLevel guard, including a fatal natural pit fall.
        let mut custom = Game::shell(7, RulesPreset::Classic);
        let mut level = crate::level::Level::default();
        level.set_tile(4, 3, '@').unwrap();
        custom.load_custom(&level, "counter-context", "");
        for _ in 0..160 {
            custom.step(&InputFrame::default());
        }
        assert_eq!(custom.state, RunState::Dead);
        assert_eq!(custom.lifetime_stats.misc_deaths[10], 0);
    }
}

#[test]
fn real_running_look_and_crawl_inputs_preserve_source_animation_phase() {
    use crate::characters::{Character, apply};
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        for (character, running, looking, crawling) in [
            (Character::Explorer, "sRunLeft", "sLookRunL", "sCrawlLeft"),
            (
                Character::Damsel,
                "sDamselRunL",
                "sDamselRunL",
                "sDamselCrawlL",
            ),
            (
                Character::TunnelMan,
                "sTunnelRunL",
                "sTunnelLookRunL",
                "sTunnelCrawlL",
            ),
        ] {
            let mut level = crate::level::Level::default();
            level.set_tile(4, 3, '@').unwrap();
            for x in 0..40 {
                level.set_tile(x, 5, '1').unwrap();
            }
            // Source settings.cfg permits disabling default Down-to-run.
            // This fixture exercises the crawl transition from full-speed
            // walking, so configure that supported option before any Step.
            // Existing serde APIs also keep the old-controller arm usable.
            let mut initial = serde_json::to_value(Game::shell(7, rules)).unwrap();
            initial["down_to_run"] = serde_json::Value::Bool(false);
            let mut game: Game = serde_json::from_value(initial).unwrap();
            game.load_custom(&level, "animation-phase", "");
            apply(&mut game, character);
            for _ in 0..8 {
                game.step(&InputFrame::default());
            }
            for _ in 0..8 {
                game.step(&InputFrame {
                    right: true,
                    ..Default::default()
                });
            }
            assert_eq!(game.player.sprite, running);
            let before = game.player.animation;
            assert!(
                before.floor() >= 1.0,
                "fixture must reach a visible later pose"
            );
            game.step(&InputFrame {
                right: true,
                up: true,
                ..Default::default()
            });
            assert_eq!(game.player.sprite, looking);
            let count = crate::catalog::sprite_frame_count(looking) as f64;
            let mut expected = before + 0.4;
            if expected.floor() >= count {
                expected -= count;
            }
            assert!(
                (game.player.animation - expected).abs() < 1e-9,
                "{rules:?}/{character:?}: look transition restarted animation"
            );

            // Incoming speed must reach the source's fast-Duck threshold;
            // disabled Down-to-run then chooses the crawl fallback.
            assert_eq!(game.player.state, PlayerState::Running);
            assert!(game.player.grounded);
            assert!((2.0..=3.0).contains(&game.player.vel.x));
            let before = game.player.animation;
            game.step(&InputFrame {
                right: true,
                down: true,
                ..Default::default()
            });
            assert_eq!(game.player.sprite, crawling);
            assert_eq!(game.player.state, PlayerState::Ducking);
            assert!(game.player.vel.x > 0.0 && game.player.vel.x < 3.0);
            let count = crate::catalog::sprite_frame_count(crawling) as f64;
            let mut expected = before + 0.8;
            if expected.floor() >= count {
                expected -= count;
            }
            assert!(
                (game.player.animation - expected).abs() < 1e-9,
                "{rules:?}/{character:?}: crawl transition restarted animation"
            );
        }
    }
}

#[test]
fn real_ankh_pickup_then_exit_lava_revives_without_interrupting_exit_animation() {
    use crate::characters::{self, Character};
    use crate::ending::EndingStage;
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        for character in [Character::Explorer, Character::Damsel, Character::TunnelMan] {
            let mut level = crate::level::Level::default();
            level.set_tile(6, 7, '@').unwrap();
            level.set_tile(7, 7, 'X').unwrap();
            for x in 0..40 {
                level.set_tile(x, 8, '1').unwrap();
            }
            let mut game = Game::shell(11, rules);
            game.load_custom(&level, "exit-ankh", "");
            characters::apply(&mut game, character);
            for _ in 0..8 {
                game.step(&InputFrame::default());
            }
            let entrance = game.player.pos;
            let ankh = game.world.spawn(
                "oAnkh",
                Vec2::new(game.player.pos.x, game.player.pos.y + 4.),
            );
            crate::items::init_entity(game.world.entity_mut(ankh).unwrap());
            let item = game.world.entity_mut(ankh).unwrap();
            item.data.insert("cost".into(), 0.);
            item.data.insert("forSale".into(), 0.);
            game.step(&InputFrame {
                down: true,
                attack: true,
                attack_pressed: true,
                ..Default::default()
            });
            assert!(game.player.has("Ankh"));
            for _ in 0..30 {
                game.step(&InputFrame {
                    right: true,
                    up: true,
                    ..Default::default()
                });
                if game.player.is_exiting() {
                    break;
                }
            }
            assert!(game.player.is_exiting());
            assert_eq!(game.state, RunState::Ending);
            let sprite = game.player.sprite.clone();
            let animation = game.player.animation;
            // Controlled arriving lava exercises the real hazard producer.
            // Pickup and door entry use inputs, without player field writes.
            let pos = game.player.pos;
            let lava = game.world.spawn("oLava", Vec2::new(pos.x - 8., pos.y - 8.));
            game.step(&InputFrame::default());
            assert!(game.events.contains(&GameEvent::Damage { amount: 99 }));
            assert_eq!(game.player.health, 4.0, "{rules:?}/{character:?}");
            assert!(!game.player.has("Ankh"));
            assert_eq!(value(&game.player, "active", 0.), 1.);
            assert_eq!(game.player.pos, entrance);
            assert_eq!(game.player.vel, Vec2::default());
            assert_eq!(game.player.sprite, sprite);
            assert_eq!(game.player.animation, animation + 0.5);
            assert_eq!(game.state, RunState::Ending);
            let age = game.world.entity(lava).unwrap().age;
            game.step(&InputFrame {
                right: true,
                jump: true,
                jump_pressed: true,
                ..Default::default()
            });
            assert_eq!(game.player.pos, entrance);
            assert_eq!(game.player.vel, Vec2::default());
            assert_eq!(game.player.state, PlayerState::Standing);
            assert_eq!(game.player.sprite, sprite);
            assert_eq!(game.player.animation, animation + 1.);
            assert!(game.world.entity(lava).unwrap().age > age);
            for _ in 0..32 {
                if game.ending.as_ref().unwrap().stage != EndingStage::Exit {
                    break;
                }
                game.step(&InputFrame::default());
            }
            assert_eq!(game.ending.as_ref().unwrap().stage, EndingStage::Transition);
            assert_eq!(game.player.health, 4.0);
        }
    }
}
#[test]
fn natural_cape_open_then_jetpack_pickup_stops_cape_drag_on_following_tick() {
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        let mut level = crate::level::Level::default();
        level.set_tile(4, 3, '@').unwrap();
        for x in 0..40 {
            level.set_tile(x, 20, '1').unwrap();
        }
        let mut g = Game::shell(7, rules);
        g.load_custom(&level, "cape-swap", "");
        let spawn = g.player.pos;
        let cape = g.spawn("oCapePickup", Vec2::new(spawn.x, spawn.y + 2.0));
        let jetpack = g.spawn("oJetpack", Vec2::new(spawn.x + 8.0, spawn.y + 4.0));
        assert_eq!(g.world.entity(cape).unwrap().value("cost"), 12000.0);
        assert_eq!(g.world.entity(jetpack).unwrap().value("cost"), 20000.0);
        // Source Create assigns shop costs. With no Shopkeeper, oItem
        // clears them in its later Step, after the player's pickup event.
        // Begin a real whip while that Item Step clears the costs. Source
        // Player Step1219 gives an airborne empty-hand attack priority over
        // Down+Attack pickup; the following attack reaches its pickup
        // else-if because the first whip is still in progress.
        g.step(&InputFrame {
            attack: true,
            attack_pressed: true,
            ..Default::default()
        });
        assert!(g.player.attack_timer > 0);
        // Release before the next ordinary press; keep the whip in progress.
        g.step(&InputFrame {
            attack_released: true,
            ..Default::default()
        });
        assert!(g.player.attack_timer > 0);
        assert_eq!(g.world.entity(cape).unwrap().value("cost"), 0.0);
        assert_eq!(g.world.entity(jetpack).unwrap().value("cost"), 0.0);
        g.step(&InputFrame {
            down: true,
            attack_pressed: true,
            jump: true,
            ..Default::default()
        });
        assert!(g.player.has("Cape"));
        assert!(
            !g.world
                .entities
                .iter()
                .any(|entity| entity.alive && entity.object == "oCape"),
            "pickup occurs after Player Step, so source creates Cape next tick"
        );
        g.step(&InputFrame {
            jump_released: true,
            ..Default::default()
        });
        let capes: Vec<_> = g
            .world
            .entities
            .iter()
            .filter(|entity| entity.alive && entity.object == "oCape")
            .collect();
        assert_eq!(capes.len(), 1, "next Player Step creates one Cape actor");
        assert_eq!(capes[0].image_speed(), 1.0);
        let falling_before_open = g.player.vel.y;
        assert!(falling_before_open > 0.0);
        g.step(&InputFrame {
            jump: true,
            jump_pressed: true,
            down: true,
            attack_pressed: true,
            ..Default::default()
        });
        assert!(g.player.has("Jetpack"));
        assert!(!g.player.has("Cape"));
        // The controller ran before item pickup: the source Cape was
        // still present for this tick's drag and its falling-time reset.
        let cape_drag = (falling_before_open + 1.0) * 0.5;
        assert_eq!(g.player.vel.y, cape_drag);
        assert_eq!(value(&g.player, "cape_open", 0.0), 1.0);
        g.step(&InputFrame::default());
        assert_eq!(value(&g.player, "cape_open", -1.0), 0.0);
        assert_eq!(g.player.vel.y, cape_drag + 1.0);
        assert!(value(&g.player, "fall_timer", 0.0) > 0.0);
        g.step(&InputFrame::default());
        assert_eq!(g.player.vel.y, cape_drag + 2.0);
    }
}
#[test]
fn source_cape_uses_its_own_step_pose_and_animation_clock() {
    let mut g = room(RulesPreset::Classic);
    g.player.equipment.insert("Cape".into());
    let right = InputFrame {
        right: true,
        ..Default::default()
    };
    for _ in 0..3 {
        g.step(&right);
    }

    let cape = g
        .world
        .entities
        .iter()
        .find(|entity| entity.alive && entity.object == "oCape")
        .expect("Player Step creates the independent Cape actor");
    assert_eq!(cape.sprite, "sCapeRight");
    assert_eq!(
        cape.pos,
        Vec2::new(g.player.pos.x - 4.0, g.player.pos.y - 2.0)
    );
    assert_eq!(cape.data.get("depth"), Some(&100.0));
    assert_eq!(crate::catalog::sprite_frame_count("sCapeRight"), 5);
    assert_eq!(cape.image_speed(), 1.0);
    assert_eq!(
        cape.animation, 1.0,
        "Cape advances one source frame per tick"
    );

    let draw_cape = g
        .presentation()
        .world
        .entities
        .iter()
        .find(|entity| entity.alive && entity.object == "oCape")
        .expect("Cape is in the Draw snapshot before automatic animation");
    assert_eq!(draw_cape.sprite, "sCapeRight");
    assert_eq!(draw_cape.animation, 0.0);
    assert_ne!(cape.animation, g.player.animation);

    let left = InputFrame {
        left: true,
        ..Default::default()
    };
    g.step(&left);
    let cape = g
        .world
        .entities
        .iter()
        .find(|entity| entity.alive && entity.object == "oCape")
        .unwrap();
    assert_eq!(cape.sprite, "sCapeLeft");
    assert_eq!(
        cape.pos,
        Vec2::new(g.player.pos.x + 4.0, g.player.pos.y - 2.0)
    );
    assert_eq!(cape.animation, 2.0, "sprite changes preserve image_index");
}
#[test]
fn source_precise_floor_probe_rejects_only_dark_fall_transparent_corner() {
    for (x, supported) in [(76.0, false), (77.0, true)] {
        let mut g = room(RulesPreset::Classic);
        g.world.spawn("oDarkFall", Vec2::new(80.0, 80.0));
        g.player.pos = Vec2::new(x, 72.0);
        g.step(&InputFrame::default());
        if supported {
            assert_eq!(g.player.pos.y, 72.0);
        } else {
            // The next image row is opaque: fall past the transparent
            // corner, then gain support from the real image pixels.
            assert_eq!(g.player.pos.y, 73.0);
            assert_eq!(g.player.state, PlayerState::Falling);
        }
    }
}
#[test]
fn kapala_healing_a_real_corpse_preserves_latched_death_and_suppresses_movement() {
    use crate::characters::{self, Character};
    for character in [Character::Explorer, Character::Damsel, Character::TunnelMan] {
        let mut g = room(RulesPreset::Classic);
        characters::apply(&mut g, character);
        g.player.health = 4.0;
        g.player.equipment.insert("Kapala".into());
        let bullet = g.world.spawn("oBullet", Vec2::new(80.0, 152.0));
        g.world.entity_mut(bullet).unwrap().vel.x = 8.0;
        g.step(&InputFrame::default());
        assert_eq!(g.state, RunState::Playing);
        assert!(g.player.health <= 0.0);
        // Automatic Bullet collision follows Player Step; its independent
        // death flag is latched during the next Player Step checkpoint.
        for _ in 0..40 {
            g.step(&InputFrame::default());
        }
        assert_eq!(g.state, RunState::Dead);
        g.data.insert("bloodLevel".into(), 8.0);
        // Let real Blood Create, movement and Alarm 2 establish collectible
        // state. No particle age/velocity/collectible field is injected.
        for _ in 0..9 {
            let pos = g.player.pos;
            crate::world_events::spawn_detritus(&mut g, "oBlood", pos);
        }
        for _ in 0..40 {
            g.step(&InputFrame::default());
            if g.player.health > 0.0 {
                break;
            }
        }
        assert_eq!(g.player.health, 1.0, "legitimate Kapala heal {character:?}");
        assert_eq!(g.state, RunState::Dead);
        let mut neutral = g.clone();
        for _ in 0..5 {
            g.step(&InputFrame {
                right: true,
                jump: true,
                jump_pressed: true,
                ..Default::default()
            });
            neutral.step(&InputFrame::default());
            assert_eq!(
                g.player.pos, neutral.player.pos,
                "input changed corpse motion {character:?}"
            );
            assert_eq!(g.player.vel, neutral.player.vel);
            assert_eq!(g.player.state, PlayerState::Dead);
            assert_eq!(g.player.health, 1.0);
        }
    }
}
fn fill_bath(g: &mut Game, start_x: usize) {
    for x in start_x..20 {
        for y in 6..10 {
            g.world.set_tile(x, y, "oWaterSwim");
        }
    }
}
#[test]
fn actual_water_entry_splashes_once_and_bubbles_on_source_twenty_one_tick_cycle() {
    let mut g = room(RulesPreset::Classic);
    fill_bath(&mut g, 0);
    g.step(&InputFrame::default());
    assert_eq!(value(&g.player, "swimming", 0.0), 1.0);
    assert_eq!(
        g.world
            .entities
            .iter()
            .filter(|e| e.object == "oSplash")
            .count(),
        1
    );
    let splash = g
        .world
        .entities
        .iter()
        .find(|e| e.object == "oSplash")
        .unwrap();
    assert_eq!(splash.text.get("type").map(String::as_str), Some(""));
    assert_eq!(splash.value("blinkToggle"), 0.0);
    assert_eq!(
        g.world
            .entities
            .iter()
            .filter(|e| e.object == "oBubble")
            .count(),
        1
    );
    assert_eq!(value(&g.player, "bubble_timer", -1.0), 20.0);
    assert!(
        g.events
            .iter()
            .any(|e| matches!(e, GameEvent::Sound { name, .. } if name == "sndSplash"))
    );
    for _ in 0..20 {
        g.step(&InputFrame::default());
        assert!(
            !g.events
                .iter()
                .any(|e| matches!(e, GameEvent::Sound { name, .. } if name == "sndSplash"))
        );
    }
    assert_eq!(value(&g.player, "bubble_timer", -1.0), 0.0);
    assert_eq!(
        g.world
            .entities
            .iter()
            .filter(|e| e.object == "oBubble")
            .count(),
        1
    );
    g.step(&InputFrame::default());
    assert_eq!(
        g.world
            .entities
            .iter()
            .filter(|e| e.object == "oBubble")
            .count(),
        2
    );
    assert_eq!(value(&g.player, "fall_timer", -1.0), 0.0);
}
#[test]
fn actual_projectile_knockback_into_water_runs_effects_before_stunned_return() {
    let mut g = room(RulesPreset::Classic);
    g.player.pos.x = 95.0;
    g.player.health = 20.0;
    fill_bath(&mut g, 6);
    let bullet = g.world.spawn("oBullet", Vec2::new(87.0, 152.0));
    g.world.entity_mut(bullet).unwrap().vel.x = 8.0;
    g.step(&InputFrame::default());
    assert!(g.player.is_stunned());
    assert_eq!(value(&g.player, "swimming", 0.0), 0.0);
    g.step(&InputFrame::default());
    assert!(g.player.pos.x >= 96.0);
    g.step(&InputFrame::default());
    assert!(g.player.is_stunned());
    assert_eq!(value(&g.player, "swimming", 0.0), 1.0);
    assert_eq!(
        g.world
            .entities
            .iter()
            .filter(|e| e.object == "oSplash")
            .count(),
        1
    );
    assert!(
        g.events
            .iter()
            .any(|e| matches!(e, GameEvent::Sound { name, .. } if name == "sndSplash"))
    );
    assert_eq!(value(&g.player, "fall_timer", -1.0), 0.0);
}
#[test]
fn lava_death_burns_after_leaving_lava_and_counter_eventually_expires() {
    let mut g = room(RulesPreset::Classic);
    g.world.set_tile(5, 9, "oLava");
    g.step(&InputFrame::default());
    assert_eq!(g.state, RunState::Dead);
    assert_eq!(value(&g.player, "swimming", 0.0), 0.0);
    assert_eq!(value(&g.player, "burning", 0.0), 100.0);
    assert!(
        !g.world
            .entities
            .iter()
            .any(|e| e.object == "oSplash" || e.object == "oBubble")
    );
    // Isolate the lingering source effect from lava reapplying burning100.
    g.world.set_tile(5, 9, "");
    let mut produced = false;
    for n in 1..=100 {
        g.step(&InputFrame::default());
        produced |= g.world.entities.iter().any(|e| e.object == "oBurn");
        assert_eq!(value(&g.player, "burning", -1.0), f64::from(100 - n));
    }
    assert!(produced);
    for burn in g.world.entities.iter().filter(|e| e.object == "oBurn") {
        assert_eq!(burn.text.get("type").map(String::as_str), Some(""));
        assert_eq!(burn.value("blinkToggle"), 0.0);
    }
    for _ in 0..30 {
        g.step(&InputFrame::default());
    }
    assert!(!g.world.entities.iter().any(|e| e.object == "oBurn"));
}
#[test]
fn real_contact_blink_alternates_every_authoritative_tick_and_stops_at_expiry() {
    use crate::characters::{self, Character};
    for character in [Character::Explorer, Character::Damsel, Character::TunnelMan] {
        let mut g = room(RulesPreset::Classic);
        characters::apply(&mut g, character);
        g.player.health = 20.0;
        let snake = g.world.spawn("oSnake", Vec2::new(80.0, 144.0));
        g.step(&InputFrame::default());
        assert_eq!(g.player.health, 19.0, "real contact {character:?}");
        assert_eq!(value(&g.player, "blink", -1.0), 30.0);
        assert_eq!(value(&g.player, "blink_toggle", 0.0), -1.0);
        g.world.entity_mut(snake).unwrap().alive = false;
        for n in 1..=30 {
            g.step(&InputFrame::default());
            assert_eq!(value(&g.player, "blink", -1.0), f64::from(30 - n));
            assert_eq!(
                value(&g.player, "blink_toggle", 0.0),
                if n % 2 == 1 { 1.0 } else { -1.0 }
            );
        }
        for _ in 0..5 {
            g.step(&InputFrame::default());
            assert_eq!(value(&g.player, "blink_toggle", 0.0), -1.0);
        }
    }
}
#[test]
fn invulnerability_without_blink_stays_visible_and_does_not_count_down_on_corpses() {
    let mut g = room(RulesPreset::Classic);
    g.player.invincible = 60;
    g.step(&InputFrame::default());
    assert_eq!(g.player.invincible, 59);
    assert_eq!(value(&g.player, "blink_toggle", 0.0), -1.0);
    let bullet = g.world.spawn("oBullet", Vec2::new(80.0, 152.0));
    g.world.entity_mut(bullet).unwrap().vel.x = 8.0;
    g.step(&InputFrame::default());
    assert_eq!(g.state, RunState::Playing);
    assert!(g.player.health <= 0.0);
    g.step(&InputFrame::default());
    assert_eq!(g.state, RunState::Dead);
    let remaining = g.player.invincible;
    for _ in 0..10 {
        g.step(&InputFrame::default());
    }
    assert_eq!(g.player.invincible, remaining);
    assert_eq!(value(&g.player, "blink_toggle", 0.0), -1.0);
}
#[test]
fn repeated_actual_web_jumps_consume_source_twelve_life_until_eleven_jumps() {
    let mut g = room(RulesPreset::Classic);
    let web = g.world.spawn("oWeb", Vec2::new(80.0, 144.0));
    for n in 1..=11 {
        assert!(
            g.world.entity(web).is_some(),
            "web vanished before jump {n}"
        );
        g.step(&InputFrame {
            jump: true,
            jump_pressed: true,
            ..Default::default()
        });
        if n == 11 {
            assert!(g.world.entity(web).is_none());
        } else {
            assert_eq!(
                g.world.entity(web).unwrap().value("life"),
                f64::from(12 - n)
            );
            for _ in 0..60 {
                g.step(&InputFrame {
                    jump_released: true,
                    ..Default::default()
                });
                if g.player.grounded && grounded_state(g.player.state) && g.player.vel.y == 0.0 {
                    break;
                }
            }
            assert!(g.player.grounded);
        }
    }
}
#[test]
fn web_jump_uses_instance_mask_at_far_corner_instead_of_origin_radius() {
    let mut g = room(RulesPreset::Classic);
    g.player.pos.x = 95.0;
    let web = g.world.spawn("oWeb", Vec2::new(80.0, 144.0));
    assert!(
        g.world
            .entity(web)
            .unwrap()
            .sprite_bounds()
            .contains(g.player.pos)
    );
    assert!(g.world.entity(web).unwrap().pos.distance(g.player.pos) > 12.0);
    g.step(&InputFrame {
        jump: true,
        jump_pressed: true,
        ..Default::default()
    });
    assert_eq!(g.world.entity(web).unwrap().value("life"), 11.0);
    assert!(g.player.vel.y < 0.0);
}
#[test]
fn sustained_wall_push_uses_selected_pose_and_clears_on_release_or_jump() {
    use crate::characters::{self, Character};
    for (character, sprite) in [
        (Character::Explorer, "sPushLeft"),
        (Character::Damsel, "sDamselPushL"),
        (Character::TunnelMan, "sTunnelPushL"),
    ] {
        let mut g = room(RulesPreset::Classic);
        characters::apply(&mut g, character);
        g.world.set_tile(6, 9, "oBlock");
        g.player.pos.x = 91.0;
        for _ in 0..25 {
            g.step(&InputFrame {
                right: true,
                ..Default::default()
            });
        }
        assert_eq!(g.player.sprite, sprite);
        assert!(value(&g.player, "push_timer", 0.0) > 20.0);
        g.step(&InputFrame::default());
        assert_eq!(value(&g.player, "push_timer", -1.0), 0.0);
        assert_ne!(g.player.sprite, sprite);
        for _ in 0..130 {
            g.step(&InputFrame {
                right: true,
                ..Default::default()
            });
        }
        assert_eq!(value(&g.player, "push_timer", -1.0), 100.0);
        g.step(&InputFrame {
            jump: true,
            jump_pressed: true,
            ..Default::default()
        });
        assert_eq!(value(&g.player, "push_timer", -1.0), 0.0);
        assert!(g.player.vel.y < 0.0);
        g.step(&InputFrame {
            jump: true,
            ..Default::default()
        });
        assert_ne!(g.player.sprite, sprite);
    }
}
#[test]
fn moveable_solid_push_reaches_pose_after_two_ticks_on_either_side() {
    use crate::characters::{self, Character};
    for (character, sprite) in [
        (Character::Explorer, "sPushLeft"),
        (Character::Damsel, "sDamselPushL"),
        (Character::TunnelMan, "sTunnelPushL"),
    ] {
        for right in [false, true] {
            let mut g = room(RulesPreset::Classic);
            characters::apply(&mut g, character);
            g.player.pos.x = if right { 91.0 } else { 117.0 };
            g.world.spawn("oPushBlock", Vec2::new(96.0, 144.0));
            for _ in 0..2 {
                g.step(&InputFrame {
                    left: !right,
                    right,
                    ..Default::default()
                });
            }
            assert_eq!(value(&g.player, "push_timer", -1.0), 22.0);
            assert_eq!(g.player.sprite, sprite);
        }
    }
}
#[test]
fn projectile_stun_eventually_recovers_on_authored_support_without_new_hits() {
    use crate::characters::{self, Character};
    for character in [Character::Explorer, Character::Damsel, Character::TunnelMan] {
        for support in ["oBlock", "oIce", "oTreeBranchTile", "oPushBlock"] {
            for environment in ["", "oWaterSwim", "oWeb", "oLadder"] {
                let mut g = room(RulesPreset::Classic);
                characters::apply(&mut g, character);
                g.player.health = 20.0;
                for x in 0..20 {
                    g.world.set_tile(x, 10, "");
                    g.world.set_tile(x, 11, "oBlock");
                    if support == "oPushBlock" {
                        g.world.spawn(support, Vec2::new(x as f64 * 16.0, 160.0));
                    } else {
                        g.world.set_tile(x, 10, support);
                    }
                    if !environment.is_empty() {
                        g.world.set_tile(x, 9, environment);
                    }
                }
                let bullet = g.world.spawn("oBullet", Vec2::new(80.0, 152.0));
                g.world.entity_mut(bullet).unwrap().vel.x = 8.0;
                g.step(&InputFrame::default());
                assert!(
                    g.player.stun > 0,
                    "impact did not stun: {character:?}/{support}/{environment}"
                );
                for _ in 0..300 {
                    g.step(&InputFrame::default());
                    if g.player.stun == 0 {
                        break;
                    }
                }
                assert_eq!(
                    g.player.stun, 0,
                    "stuck: {character:?}/{support}/{environment} pos={:?} vel={:?} sprite={} state={:?}",
                    g.player.pos, g.player.vel, g.player.sprite, g.player.state
                );
                assert_eq!(
                    g.state,
                    RunState::Playing,
                    "died: {character:?}/{support}/{environment}"
                );
                g.step(&InputFrame {
                    jump: true,
                    jump_pressed: true,
                    ..Default::default()
                });
                assert!(
                    g.player.vel.y < 0.0,
                    "cannot jump after recovery: {character:?}/{support}/{environment} state={:?}",
                    g.player.state
                );
                assert_ne!(g.player.state, PlayerState::Stunned);
            }
        }
    }
}
#[test]
fn stationary_stun_expiry_accepts_jump_and_item_cycle_on_recovery_tick() {
    // Classic decrements stunTimer and clears `stunned` at Player Step
    // 257-264 before characterStepEvent at 331-335 samples the current
    // keys. The later item action at Step996 reads that fresh kItemPressed
    // value, so a Jump and inventory-cycle edge on this exact tick both
    // take effect.
    let mut g = room(RulesPreset::Classic);
    g.player.stun = 1;
    crate::player::enter_stunned(&mut g);
    g.player.set_sprite("sStunL");
    assert!(g.player.is_stunned());
    assert_eq!(g.player.stun, 1);

    g.step(&InputFrame {
        jump: true,
        jump_pressed: true,
        cycle_pressed: true,
        ..Default::default()
    });

    assert_eq!(g.player.stun, 0, "the stationary timer expires now");
    assert!(
        !g.player.is_stunned(),
        "the source flag clears before input"
    );
    assert!(g.player.vel.y < 0.0, "Jump is sampled on the recovery tick");
    let held = g.player.held.expect("item cycle runs on the recovery tick");
    assert_eq!(g.world.entity(held).unwrap().object, "oBomb");
    assert_eq!(g.player.bombs, 3.0);
}
#[test]
fn yeti_throw_expires_wall_injury_during_long_fall() {
    let mut g = Game::shell(1, RulesPreset::Classic);
    g.world = World::new(128, 100, Area::Ice, 9);
    for x in 0..128 {
        g.world.set_tile(x, 80, "oIce");
    }
    g.world.set_tile(8, 9, "oIce");
    g.player.pos = Vec2::new(136.0, 136.0);
    g.player.state = PlayerState::Standing;
    g.player.grounded = true;
    g.player.health = 20.0;
    g.world.spawn("oYeti", Vec2::new(128.0, 128.0));
    g.step(&InputFrame::default());
    assert_eq!(g.player.stun, 0, "Classic throws do not add a stun timer");
    assert!(
        g.player.is_stunned(),
        "fixture must enter the real Yeti grab event"
    );
    assert_eq!(value(&g.player, "wall_hurt", 0.0), 1.0);
    for _ in 0..40 {
        g.step(&InputFrame::default());
    }
    assert!(value(&g.player, "fall_timer", 0.0) > 16.0);
    assert_eq!(value(&g.player, "wall_hurt", -1.0), 0.0);
    assert_eq!(g.player.health, 20.0);
}
#[test]
fn zero_timer_throws_remain_stunned_in_flight_then_recover_for_all_characters() {
    use crate::characters::{self, Character};
    for character in [Character::Explorer, Character::Damsel, Character::TunnelMan] {
        for actor in ["oYeti", "oHawkman", "oShopkeeper"] {
            let mut g = room(RulesPreset::Classic);
            characters::apply(&mut g, character);
            g.player.health = 20.0;
            g.player.pos = Vec2::new(264.0, 136.0);
            g.world.set_tile(16, 9, "oIce");
            let id = g.world.spawn(actor, Vec2::new(256.0, 128.0));
            let enemy = g.world.entity_mut(id).unwrap();
            crate::enemies::init_entity(enemy);
            if actor == "oShopkeeper" {
                enemy.state = 2;
                enemy.data.insert("has_gun".into(), 0.0);
            }
            g.step(&InputFrame::default());
            assert_eq!(g.player.stun, 0);
            assert!(g.player.is_stunned(), "real throw {character:?}/{actor}");
            // Isolate recovery from subsequent attacks by the same enemy.
            g.world.entity_mut(id).unwrap().alive = false;
            g.step(&InputFrame {
                attack: true,
                attack_pressed: true,
                jump: true,
                jump_pressed: true,
                ..Default::default()
            });
            assert!(
                g.player.is_stunned(),
                "must still tumble {character:?}/{actor}"
            );
            assert_eq!(g.player.attack_timer, 0);
            for _ in 0..120 {
                if !g.player.is_stunned() {
                    break;
                }
                g.step(&InputFrame::default());
            }
            assert!(
                !g.player.is_stunned(),
                "eventual recovery {character:?}/{actor}"
            );
            assert!(
                g.player.health > 0.0,
                "survive {character:?}/{actor} pos={:?} state={:?}",
                g.player.pos,
                g.player.state
            );
            for _ in 0..30 {
                if g.player.grounded && grounded_state(g.player.state) && g.player.vel.y == 0.0 {
                    break;
                }
                g.step(&InputFrame::default());
            }
            assert!(
                g.player.grounded,
                "land after recovery {character:?}/{actor}"
            );
            g.step(&InputFrame {
                jump: true,
                jump_pressed: true,
                ..Default::default()
            });
            assert!(
                g.player.vel.y < 0.0,
                "jump after throw {character:?}/{actor} state={:?} vel={:?} stun={}",
                g.player.state,
                g.player.vel,
                g.player.stun
            );
        }
    }
}
#[test]
fn projectile_stun_interrupts_attack_and_held_bow_then_restores_controls() {
    use crate::characters::{self, Character};
    for character in [Character::Explorer, Character::Damsel, Character::TunnelMan] {
        for bow in [false, true] {
            let mut g = room(RulesPreset::Classic);
            characters::apply(&mut g, character);
            g.player.health = 20.0;
            if bow {
                let id = g.world.spawn("oBow", g.player.pos);
                g.player.held = Some(id);
                g.world.entity_mut(id).unwrap().held = true;
            }
            g.step(&InputFrame {
                attack: true,
                attack_pressed: true,
                ..Default::default()
            });
            let bullet = g.world.spawn("oBullet", Vec2::new(80.0, 152.0));
            g.world.entity_mut(bullet).unwrap().vel.x = 8.0;
            g.step(&InputFrame {
                attack: true,
                ..Default::default()
            });
            assert_eq!(g.player.stun, 20);
            let pre_ids: Vec<_> = g
                .world
                .entities
                .iter()
                .filter(|e| {
                    e.alive && e.engine_active && crate::catalog::is_a(&e.object, "oWhipPre")
                })
                .map(|e| e.id)
                .collect();
            assert_eq!(pre_ids.len(), usize::from(!bow), "{character:?}/bow={bow}");
            g.step(&InputFrame::default());
            assert!(g.player.held.is_none());
            assert_eq!(g.player.attack_timer, 0);
            // The late hurt branch destroys only oWhip descendants.
            // Pre parts survive this Step; the following non-whipping
            // branch destroys oWhipPre descendants (or their Alarm0 does).
            assert!(
                !g.world.entities.iter().any(|e| e.alive
                    && e.engine_active
                    && crate::catalog::is_a(&e.object, "oWhip"))
            );
            let surviving_pre_ids: Vec<_> = g
                .world
                .entities
                .iter()
                .filter(|e| {
                    e.alive && e.engine_active && crate::catalog::is_a(&e.object, "oWhipPre")
                })
                .map(|e| e.id)
                .collect();
            assert_eq!(surviving_pre_ids, pre_ids, "{character:?}/bow={bow}");
            g.step(&InputFrame::default());
            assert!(!g.world.entities.iter().any(|e| e.alive
                && e.engine_active
                && (crate::catalog::is_a(&e.object, "oWhip")
                    || crate::catalog::is_a(&e.object, "oWhipPre"))));
            for _ in 0..120 {
                if g.player.stun == 0 {
                    break;
                }
                g.step(&InputFrame::default());
            }
            assert_eq!(g.player.stun, 0);
            assert_eq!(value(&g.player, "bounced", -1.0), 0.0);
            g.step(&InputFrame {
                jump: true,
                jump_pressed: true,
                ..Default::default()
            });
            assert!(g.player.vel.y < 0.0, "{character:?}/bow={bow}");
        }
    }
}
#[test]
fn natural_ledge_grab_projectile_hit_recovers_on_both_sides_for_each_character() {
    use crate::characters::{self, Character};
    for character in [Character::Explorer, Character::Damsel, Character::TunnelMan] {
        for facing in [-1, 1] {
            let mut g = room(RulesPreset::Classic);
            characters::apply(&mut g, character);
            g.player.health = 20.0;
            for x in 10..14 {
                for y in 5..10 {
                    g.world.set_tile(x, y, "oBlock");
                }
            }
            g.world
                .set_tile(if facing > 0 { 8 } else { 15 }, 5, "oBlock");
            g.player.pos = Vec2::new(if facing > 0 { 136.0 } else { 248.0 }, 72.0);
            g.player.state = PlayerState::Falling;
            g.player.grounded = false;
            g.step(&InputFrame::default());
            g.step(&InputFrame::default());
            let mut held = false;
            for _ in 0..60 {
                let press = !held && !g.player.grounded;
                held |= press;
                g.step(&InputFrame {
                    left: facing < 0,
                    right: facing > 0,
                    jump: held,
                    jump_pressed: press,
                    ..Default::default()
                });
                if g.player.state == PlayerState::Hanging {
                    break;
                }
            }
            assert_eq!(
                g.player.state,
                PlayerState::Hanging,
                "natural grab {character:?}/{facing}"
            );
            let bullet = g.world.spawn(
                "oBullet",
                Vec2::new(g.player.pos.x - f64::from(facing) * 8.0, g.player.pos.y),
            );
            g.world.entity_mut(bullet).unwrap().vel.x = f64::from(facing) * 8.0;
            g.step(&InputFrame::default());
            assert_eq!(g.player.stun, 20, "real impact {character:?}/{facing}");
            for _ in 0..180 {
                if !g.player.is_stunned() {
                    break;
                }
                g.step(&InputFrame::default());
            }
            assert!(!g.player.is_stunned(), "recovery {character:?}/{facing}");
            g.step(&InputFrame {
                jump: true,
                jump_pressed: true,
                ..Default::default()
            });
            assert!(g.player.vel.y < 0.0, "jump {character:?}/{facing}");
        }
    }
}
#[test]
fn actual_ladder_climb_projectile_stun_releases_climb_and_recovers() {
    use crate::characters::{self, Character};
    for character in [Character::Explorer, Character::Damsel, Character::TunnelMan] {
        let mut g = room(RulesPreset::Classic);
        characters::apply(&mut g, character);
        g.player.health = 20.0;
        for y in 5..10 {
            g.world.set_tile(5, y, "oLadderOrange");
        }
        g.step(&InputFrame {
            up: true,
            ..Default::default()
        });
        assert_eq!(g.player.state, PlayerState::Climbing);
        let bullet = g.world.spawn("oBullet", Vec2::new(80.0, 152.0));
        g.world.entity_mut(bullet).unwrap().vel.x = 8.0;
        g.step(&InputFrame {
            up: true,
            ..Default::default()
        });
        assert_eq!(g.player.stun, 20);
        for _ in 0..120 {
            if !g.player.is_stunned() {
                break;
            }
            g.step(&InputFrame::default());
        }
        assert!(!g.player.is_stunned());
        assert_ne!(g.player.state, PlayerState::Climbing);
        for _ in 0..30 {
            if g.player.grounded && grounded_state(g.player.state) && g.player.vel.y == 0.0 {
                break;
            }
            g.step(&InputFrame::default());
        }
        g.step(&InputFrame {
            jump: true,
            jump_pressed: true,
            ..Default::default()
        });
        assert!(
            g.player.vel.y < 0.0,
            "{character:?} pos={:?} state={:?} data={:?}",
            g.player.pos,
            g.player.state,
            g.player.data
        );
    }
}
fn room(rules: RulesPreset) -> Game {
    let mut g = Game::shell(1, rules);
    g.world = World::new(20, 20, Area::Mines, 1);
    for x in 0..20 {
        g.world.set_tile(x, 10, "oBlock");
    }
    g.player.pos = Vec2::new(88.0, 152.0);
    g.player.previous_pos = g.player.pos;
    g.player.state = PlayerState::Standing;
    g.player.grounded = true;
    g
}
fn step(g: &mut Game, i: InputFrame) {
    g.tick += 1;
    g.level_tick += 1;
    crate::dispatcher::register_instances(g);
    tick(g, &i);
}
#[test]
fn classic_fraction_schedule_is_not_an_accumulator() {
    assert_eq!(
        (1..=6).map(|t| displacement(0.3, t)).collect::<Vec<_>>(),
        [0, 0, 1, 0, 0, 1]
    );
    assert_eq!(
        (1..=4).map(|t| displacement(-1.6, t)).collect::<Vec<_>>(),
        [-1, -2, -1, -2]
    );
    assert_eq!(
        (1..=4).map(|t| displacement(0.4, t)).collect::<Vec<_>>(),
        [0, 1, 0, 1]
    );
}
#[test]
fn classic_waits_two_ticks_before_running_acceleration() {
    let mut g = room(RulesPreset::Classic);
    let i = InputFrame {
        right: true,
        ..Default::default()
    };
    step(&mut g, i);
    step(&mut g, i);
    assert_eq!(g.player.vel.x, 0.0);
    step(&mut g, i);
    assert!((g.player.vel.x - 1.8).abs() < 1e-12);
    for _ in 0..10 {
        step(&mut g, i);
    }
    assert_eq!(g.player.vel.x, 3.0);
}
#[test]
fn direction_release_uses_original_half_pixel_acceleration() {
    let mut g = room(RulesPreset::Classic);
    step(
        &mut g,
        InputFrame {
            right: true,
            ..Default::default()
        },
    );
    step(&mut g, InputFrame::default());
    assert!((g.player.vel.x - 0.3).abs() < 1e-12);
}
#[test]
fn jump_is_minus_four_then_held_gravity_increases_in_tenths() {
    let mut g = room(RulesPreset::Classic);
    step(
        &mut g,
        InputFrame {
            jump: true,
            jump_pressed: true,
            ..Default::default()
        },
    );
    assert_eq!(g.player.vel.y, -4.0);
    assert_eq!(g.player.pos.y, 148.0);
    step(
        &mut g,
        InputFrame {
            jump: true,
            ..Default::default()
        },
    );
    assert!((g.player.vel.y + 3.9).abs() < 1e-12);
    step(
        &mut g,
        InputFrame {
            jump_released: true,
            ..Default::default()
        },
    );
    let before = g.player.vel.y;
    step(&mut g, InputFrame::default());
    assert!((g.player.vel.y - before - 1.0).abs() < 1e-12);
}
#[test]
fn new_room_airborne_spawn_keeps_full_gravity_until_first_jump() {
    let mut level = crate::level::Level::default();
    level.set_tile(4, 3, '@').unwrap();
    let mut game = Game::shell(1, RulesPreset::Classic);
    game.load_custom(&level, "airborne-create-gravity", "");
    let spawn = game.player.pos;
    assert!(!game.player.grounded);
    assert_eq!(game.player.jump_time, JUMP_TICKS);

    game.step(&InputFrame::default());
    assert_eq!(game.player.pos.y, spawn.y + 1.0);
    assert_eq!(game.player.vel.y, 1.0);
    assert_eq!(value(&game.player, "gravity_intensity", -1.0), 1.0);

    game.step(&InputFrame::default());
    assert_eq!(game.player.pos.y, spawn.y + 3.0);
    assert_eq!(game.player.vel.y, 2.0);
    assert_eq!(value(&game.player, "gravity_intensity", -1.0), 1.0);
}
#[test]
fn sprint_reaches_original_six_pixel_limit() {
    let mut g = room(RulesPreset::Classic);
    for _ in 0..10 {
        step(
            &mut g,
            InputFrame {
                right: true,
                run: true,
                ..Default::default()
            },
        );
    }
    assert_eq!(g.player.vel.x, 6.0);
}
#[test]
fn assisted_coyote_is_opt_in_and_expires() {
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        let mut g = room(rules);
        step(&mut g, InputFrame::default());
        for x in 0..20 {
            g.world.set_tile(x, 10, "");
        }
        step(
            &mut g,
            InputFrame {
                jump: true,
                jump_pressed: true,
                ..Default::default()
            },
        );
        assert_eq!(g.player.vel.y < 0.0, rules == RulesPreset::Assisted);
    }
    let mut g = room(RulesPreset::Assisted);
    step(&mut g, InputFrame::default());
    for x in 0..20 {
        g.world.set_tile(x, 10, "");
    }
    for _ in 0..3 {
        step(&mut g, InputFrame::default());
    }
    step(
        &mut g,
        InputFrame {
            jump: true,
            jump_pressed: true,
            ..Default::default()
        },
    );
    assert!(g.player.vel.y > 0.0);
}
#[test]
fn assisted_buffers_before_landing_but_classic_does_not() {
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        let mut g = room(rules);
        g.player.pos.y = 151.0;
        g.player.vel.y = 1.0;
        g.player.state = PlayerState::Falling;
        step(
            &mut g,
            InputFrame {
                jump: true,
                jump_pressed: true,
                ..Default::default()
            },
        );
        step(
            &mut g,
            InputFrame {
                jump: true,
                ..Default::default()
            },
        );
        assert_eq!(g.player.vel.y < 0.0, rules == RulesPreset::Assisted);
    }
}
#[test]
fn collision_never_tunnels_through_one_tile_wall() {
    let mut g = room(RulesPreset::Classic);
    g.world.set_tile(7, 9, "oBlock");
    g.player.pos = Vec2::new(100.0, 140.0);
    g.player.state = PlayerState::Falling;
    g.player.vel.x = 16.0;
    step(&mut g, InputFrame::default());
    assert!(g.player.pos.x <= 107.0);
    assert!(!g.world.collides(bounds_at(&g.player, g.player.pos)));
}
#[test]
fn spring_shoes_multiply_jump_acceleration() {
    let mut g = room(RulesPreset::Classic);
    g.player.equipment.insert("Spring Shoes".into());
    step(
        &mut g,
        InputFrame {
            jump: true,
            jump_pressed: true,
            ..Default::default()
        },
    );
    assert_eq!(g.player.vel.y, -6.0);
}
#[test]
fn ladder_grab_snaps_and_climb_uses_point_six_acceleration() {
    let mut g = room(RulesPreset::Classic);
    g.world.set_tile(5, 9, "oLadderOrange");
    g.world.set_tile(5, 8, "oLadderOrange");
    g.player.pos.x = 89.0;
    crate::dispatcher::register_instances(&mut g);
    step(
        &mut g,
        InputFrame {
            up: true,
            ..Default::default()
        },
    );
    assert_eq!(g.player.state, PlayerState::Climbing);
    assert_eq!(g.player.pos.x, 88.0);
    step(
        &mut g,
        InputFrame {
            up: true,
            ..Default::default()
        },
    );
    assert!((g.player.vel.y + 0.36).abs() < 1e-12);
}
#[test]
fn fall_injury_uses_descending_ticks_and_bypasses_hit_flash() {
    for (ticks, damage) in [
        (16.0, 0),
        (17.0, 1),
        (32.0, 1),
        (33.0, 2),
        (48.0, 2),
        (49.0, 10),
    ] {
        let mut g = room(RulesPreset::Classic);
        g.player.health = 20.0;
        g.player.invincible = 30;
        set(&mut g.player, "fall_timer", ticks);
        step(&mut g, InputFrame::default());
        assert_eq!(
            g.player.health,
            20.0 - f64::from(damage),
            "descending ticks={ticks}"
        );
        if damage > 0 {
            assert_eq!(g.player.stun, 60);
        }
    }
}
#[test]
fn open_room_bottom_does_not_act_as_an_invisible_floor() {
    let mut g = room(RulesPreset::Classic);
    g.player.pos = Vec2::new(80.0, 319.0);
    g.player.state = PlayerState::Falling;
    g.player.vel.y = 10.0;
    step(&mut g, InputFrame::default());
    assert!(g.player.pos.y > 320.0);
}
#[test]
fn mattock_prevents_jump_for_twenty_active_ticks_in_both_presets() {
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        let mut g = room(rules);
        set(&mut g.player, "cantJump", 20.0);
        for _ in 0..20 {
            step(
                &mut g,
                InputFrame {
                    jump: true,
                    jump_pressed: true,
                    ..Default::default()
                },
            );
            assert_eq!(g.player.pos.y, 152.0);
            assert_eq!(g.player.vel.y, 0.0);
        }
        step(
            &mut g,
            InputFrame {
                jump: true,
                jump_pressed: true,
                ..Default::default()
            },
        );
        assert_eq!(g.player.vel.y, -4.0);
    }
}
#[test]
fn flat_ground_preserves_running_distance_through_slope_path() {
    let mut g = room(RulesPreset::Classic);
    g.player.vel.x = 3.0;
    for _ in 0..4 {
        crate::dispatcher::register_instances(&mut g);
        let solid_order = crate::dispatcher::descendant_instances(&g, "oSolid");
        slope_move(
            &mut g.world,
            &mut g.player,
            1,
            false,
            false,
            &solid_order,
            &mut g.events,
        );
    }
    assert_eq!(g.player.pos, Vec2::new(100.0, 152.0));
}
#[test]
fn low_step_is_climbed_with_slope_distance_damping() {
    let mut g = room(RulesPreset::Classic);
    g.player.pos.x = 94.0;
    g.player.vel.x = 4.0;
    let id = g.world.spawn("oPushBlock", Vec2::new(101.0, 156.0));
    g.world.entity_mut(id).unwrap().solid = true;
    crate::dispatcher::register_instances(&mut g);
    let solid_order = crate::dispatcher::descendant_instances(&g, "oSolid");
    slope_move(
        &mut g.world,
        &mut g.player,
        1,
        false,
        false,
        &solid_order,
        &mut g.events,
    );
    assert_eq!(g.player.pos, Vec2::new(97.0, 148.0));
    assert!(!solid(&g.world, &g.player, g.player.pos));
}
#[test]
fn full_height_block_remains_a_wall_under_slope_movement() {
    let mut g = room(RulesPreset::Classic);
    g.player.pos.x = 94.0;
    g.player.vel.x = 4.0;
    g.world.set_tile(6, 9, "oBlock");
    g.player.pos.x = 90.0;
    crate::dispatcher::register_instances(&mut g);
    let solid_order = crate::dispatcher::descendant_instances(&g, "oSolid");
    slope_move(
        &mut g.world,
        &mut g.player,
        1,
        false,
        false,
        &solid_order,
        &mut g.events,
    );
    assert!(g.player.pos.x <= 91.0);
    assert_eq!(g.player.pos.y, 152.0);
}
#[test]
fn ball_tether_only_limits_movement_when_bounding_gap_reaches_twenty_four() {
    let mut g = room(RulesPreset::Classic);
    g.player.pos = Vec2::new(88.0, 80.0);
    g.player.sprite = "sStandLeft".into();
    g.player.state = PlayerState::Falling;
    g.player.vel.x = -3.0;
    let ball = g.world.spawn("oBall", Vec2::new(120.0, 80.0));
    step(&mut g, InputFrame::default());
    assert!(g.player.vel.x < 0.0);
    g.player.pos = Vec2::new(88.0, 80.0);
    g.player.vel.x = -3.0;
    g.world.entity_mut(ball).unwrap().pos.x = 124.0;
    step(&mut g, InputFrame::default());
    assert_eq!(g.player.vel.x, 0.0);
}
#[test]
fn suspended_ball_tether_swings_toward_ball_and_resets_fall_ticks() {
    let mut g = room(RulesPreset::Classic);
    g.player.pos = Vec2::new(88.0, 100.0);
    g.player.state = PlayerState::Falling;
    g.player.vel.y = 3.0;
    set(&mut g.player, "fall_timer", 12.0);
    g.world.spawn("oBall", Vec2::new(80.0, 40.0));
    step(&mut g, InputFrame::default());
    assert_eq!(g.player.vel.y, 0.0);
    assert_eq!(g.player.vel.x, -1.0);
    assert_eq!(value(&g.player, "fall_ticks", -1.0), 0.0);
}
#[test]
fn branch_tile_is_a_one_way_platform_but_ice_bottom_is_decoration() {
    let mut g = room(RulesPreset::Classic);
    g.world.set_tile(5, 8, "oTreeBranchTile");
    g.player.pos.y = 119.0;
    g.player.state = PlayerState::Falling;
    g.player.vel.y = 3.0;
    step(&mut g, InputFrame::default());
    assert_eq!(g.player.pos.y, 120.0);
    g.world.set_tile(5, 8, "oIceBottom");
    step(&mut g, InputFrame::default());
    assert!(g.player.pos.y > 120.0);
}
#[test]
fn selected_characters_use_original_jump_and_stun_art() {
    for (flag, jump_sprite, stun_sprite) in [
        ("character_damsel", "sDamselDieLR", "sDamselStunL"),
        ("character_tunnelman", "sTunnelJumpL", "sTunnelStunL"),
    ] {
        let mut g = room(RulesPreset::Classic);
        g.flags.insert(flag.into());
        g.step(&InputFrame {
            jump: true,
            jump_pressed: true,
            ..Default::default()
        });
        g.step(&InputFrame {
            jump: true,
            ..Default::default()
        });
        assert_eq!(g.player.sprite, jump_sprite);
        assert!(crate::catalog::sprite_def(&g.player.sprite).is_some());
        g.player.stun = 10;
        g.player.vel.x = 0.0;
        g.step(&InputFrame::default());
        assert_eq!(g.player.sprite, stun_sprite);
    }
}
#[test]
fn empty_handed_tunnel_attack_blocks_jump_until_attack_sprite_ends() {
    let mut g = room(RulesPreset::Assisted);
    g.flags.insert("character_tunnelman".into());
    g.player.sprite = "sTunnelAttackL".into();
    g.player.attack_timer = 3;
    step(
        &mut g,
        InputFrame {
            jump: true,
            jump_pressed: true,
            ..Default::default()
        },
    );
    assert_eq!(g.player.vel.y, 0.0);
    assert_eq!(g.player.buffered_jump_ticks, 0);
    assert_eq!(value(&g.player, "cantJump", 0.0), -1.0);
    g.player.sprite = "sTunnelLeft".into();
    g.player.attack_timer = 0;
    step(
        &mut g,
        InputFrame {
            jump: true,
            jump_pressed: true,
            ..Default::default()
        },
    );
    assert_eq!(g.player.vel.y, -4.0);
}
#[test]
fn actual_ledge_grab_can_jump_around_corner_and_land_above_both_sides() {
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        for character in [
            crate::characters::Character::Explorer,
            crate::characters::Character::Damsel,
            crate::characters::Character::TunnelMan,
        ] {
            for facing in [-1, 1] {
                let mut g = room(rules);
                crate::characters::apply(&mut g, character);
                // Reach the ledge after ordinary grounded play, which sets
                // Classic's walking speed limit before the airborne grab.
                g.step(&InputFrame::default());
                for y in 5..10 {
                    g.world.set_tile(10, y, "oBlock");
                }
                g.player.pos = Vec2::new(if facing > 0 { 155.0 } else { 181.0 }, 86.0);
                g.player.previous_pos = g.player.pos;
                g.player.facing = facing;
                g.player.state = PlayerState::Falling;
                g.player.grounded = false;
                g.player.vel.y = 1.0;
                let toward = InputFrame {
                    left: facing < 0,
                    right: facing > 0,
                    ..Default::default()
                };
                g.step(&toward);
                assert_eq!(
                    g.player.state,
                    PlayerState::Hanging,
                    "{rules:?}/{character:?}/{facing}"
                );
                assert_eq!(g.player.pos.y, 88.0);
                g.step(&InputFrame {
                    jump: true,
                    jump_pressed: true,
                    ..toward
                });
                assert_eq!(
                    g.player.vel.y, -5.0,
                    "ledge jump must include detached-support impulse"
                );
                assert_eq!(value(&g.player, "hang_count", 0.0), 4.0);
                let mut landed_above = false;
                for _ in 0..14 {
                    g.step(&InputFrame {
                        jump: true,
                        ..toward
                    });
                    landed_above |= g.player.grounded
                        && g.player.pos.y == 72.0
                        && g.player.pos.x >= 155.0
                        && g.player.pos.x <= 181.0;
                }
                assert!(
                    landed_above,
                    "failed ledge climb {rules:?}/{character:?}/{facing}: {:?} {:?}",
                    g.player.pos, g.player.state
                );
            }
        }
    }
}
#[test]
fn restored_falling_head_mask_can_escape_ceiling_overlap_without_false_landing() {
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        for facing in [-1, 1] {
            let mut g = room(rules);
            for x in 0..20 {
                g.world.set_tile(x, 10, "");
            }
            g.world.set_tile(6, 9, "oBlock");
            g.player.pos = Vec2::new(if facing > 0 { 94.0 } else { 113.0 }, 166.0);
            g.player.state = PlayerState::Falling;
            g.player.vel = Vec2::new(0.0, 2.0);
            g.player.facing = facing;
            set(&mut g.player, "collision_top", -8.0);
            g.step(&InputFrame::default());
            assert_eq!(g.player.pos.y, 169.0);
            assert!(!g.player.grounded);
            assert!(g.player.vel.y > 0.0);
            assert!(!solid(&g.world, &g.player, g.player.pos));
        }
    }
}
#[test]
fn movement_head_band_can_skim_ledge_corner_in_both_directions() {
    for facing in [-1, 1] {
        let mut g = room(RulesPreset::Classic);
        g.world.set_tile(6, 5, "oBlock");
        g.player.pos = Vec2::new(if facing > 0 { 91.0 } else { 117.0 }, 100.0);
        g.player.state = PlayerState::Jumping;
        g.player.vel.y = -1.0;
        g.player.facing = facing;
        set(
            &mut g.player,
            if facing > 0 {
                "right_steps"
            } else {
                "left_steps"
            },
            2.0,
        );
        let before = g.player.pos;
        g.step(&InputFrame {
            right: facing > 0,
            left: facing < 0,
            jump: true,
            ..Default::default()
        });
        assert!((g.player.pos.x - before.x) * f64::from(facing) > 0.0);
    }
}
#[test]
fn landing_clears_jetpack_release_latch_before_a_fresh_jump() {
    let mut g = room(RulesPreset::Classic);
    g.player.state = PlayerState::Falling;
    g.player.equipment.insert("Jetpack".into());
    set(&mut g.player, "jumped", 1.0);
    set(&mut g.player, "jetpack_fuel", 10.0);
    g.step(&InputFrame {
        jump: true,
        jump_pressed: true,
        ..Default::default()
    });
    assert_eq!(value(&g.player, "jumped", -1.0), 0.0);
    g.step(&InputFrame {
        jump: true,
        ..Default::default()
    });
    assert_eq!(value(&g.player, "jetpack_fuel", -1.0), 10.0);
    assert!((g.player.vel.y + 3.9).abs() < 1e-12);
}
#[test]
fn source_dynamic_solid_ledges_grab_like_authored_tile_ledges() {
    for facing in [-1, 1] {
        let mut g = room(RulesPreset::Classic);
        g.world.set_tile(6, 7, "oBlock");
        g.world.spawn("oPushBlock", Vec2::new(96.0, 96.0));
        g.player.pos = Vec2::new(if facing > 0 { 91.0 } else { 117.0 }, 101.0);
        g.player.facing = facing;
        g.player.state = PlayerState::Falling;
        g.player.vel.y = 1.0;
        g.step(&InputFrame {
            left: facing < 0,
            right: facing > 0,
            ..Default::default()
        });
        assert_eq!(g.player.state, PlayerState::Hanging);
        assert_eq!(g.player.pos.y, 104.0);
        assert_eq!(
            g.player.previous_pos, g.player.pos,
            "snapped grab must reset interpolation"
        );
    }
}
#[test]
fn grabbing_and_jumping_away_uses_three_tick_lockout_not_down_jump_lockout() {
    for down in [false, true] {
        let mut g = room(RulesPreset::Classic);
        g.world.set_tile(6, 6, "oBlock");
        g.player.pos = Vec2::new(91.0, 101.0);
        g.player.state = PlayerState::Falling;
        g.player.vel.y = 1.0;
        g.step(&InputFrame {
            right: true,
            ..Default::default()
        });
        assert_eq!(g.player.state, PlayerState::Hanging);
        g.step(&InputFrame {
            left: !down,
            down,
            jump: true,
            jump_pressed: true,
            ..Default::default()
        });
        assert_eq!(
            value(&g.player, "hang_count", 0.0),
            if down { 5.0 } else { 3.0 }
        );
        assert_eq!(g.player.vel.y, -1.0);
    }
}
#[test]
fn moveable_block_accelerates_immediately_at_push_rate_and_stops_at_wall() {
    let mut g = room(RulesPreset::Classic);
    g.player.pos.x = 91.0;
    let block = g.world.spawn("oPushBlock", Vec2::new(96.0, 144.0));
    g.world.set_tile(8, 9, "oBlock");
    let input = InputFrame {
        right: true,
        ..Default::default()
    };
    g.step(&input);
    assert!((g.player.vel.x - 0.6).abs() < 1e-12);
    assert_eq!(g.world.entity(block).unwrap().pos.x, 97.0);
    for _ in 0..40 {
        g.step(&input);
    }
    assert_eq!(g.world.entity(block).unwrap().pos.x, 112.0);
    assert!(g.player.pos.x <= 107.0);
}
#[test]
fn destroyed_dynamic_solid_does_not_block_a_same_tick_push() {
    let mut g = room(RulesPreset::Classic);
    let block = g.world.spawn("oPushBlock", Vec2::new(100.0, 100.0));
    let destroyed = g.world.spawn("oPushBlock", Vec2::new(116.0, 100.0));
    g.world.entity_mut(destroyed).unwrap().alive = false;
    g.player.pos = Vec2::new(95.0, 100.0);

    crate::dispatcher::register_instances(&mut g);
    let solid_order = crate::dispatcher::descendant_instances(&g, "oSolid");
    assert!(solid_order.contains(&crate::dispatcher::Instance::Entity(destroyed)));
    let mut events = Vec::new();
    move_by(
        &mut g.world,
        &mut g.player,
        1,
        false,
        Vec2::new(1.0, 0.0),
        &solid_order,
        &mut events,
    );

    assert_eq!(g.world.entity(block).unwrap().pos.x, 101.0);
    assert_eq!(g.player.pos.x, 96.0);
}
#[test]
fn player_can_push_an_ice_block_while_airborne_and_facing_away() {
    let mut g = room(RulesPreset::Classic);
    g.world.set_tile(6, 7, "oBlock");
    g.world.set_tile(7, 7, "oBlock");
    let block = g.world.spawn("oIceBlock", Vec2::new(96.0, 96.0));
    g.player.pos = Vec2::new(91.0, 104.0);
    g.player.state = PlayerState::Jumping;
    g.player.vel = Vec2::new(6.0, -1.0);
    g.step(&InputFrame {
        left: true,
        jump: true,
        ..Default::default()
    });
    assert_eq!(g.player.facing, -1);
    assert!(g.world.entity(block).unwrap().pos.x > 96.0);
}
#[test]
fn underwater_jump_uses_current_head_edge_mask_instead_of_fixed_center_point() {
    let mut g = room(RulesPreset::Classic);
    g.world.set_tile(5, 5, "oWaterSwim");
    g.player.pos = Vec2::new(88.0, 88.0);
    g.player.state = PlayerState::Falling;
    g.player.vel.y = 1.0;
    set(&mut g.player, "collision_top", -6.0);
    g.step(&InputFrame {
        jump: true,
        jump_pressed: true,
        ..Default::default()
    });
    assert!(g.player.vel.y < 0.0);
    assert!(g.player.pos.y < 88.0);
}
#[test]
fn thrown_wall_injury_bypasses_hit_flash_and_is_consumed_once() {
    let mut g = room(RulesPreset::Classic);
    g.world.set_tile(6, 9, "oBlock");
    g.player.pos = Vec2::new(91.0, 152.0);
    g.player.vel = Vec2::new(6.0, -1.0);
    g.player.stun = 20;
    g.player.invincible = 60;
    g.player.sprite = "sDieLR".into();
    set(&mut g.player, "wall_hurt", 1.0);
    g.step(&InputFrame::default());
    assert_eq!(g.player.health, 3.0);
    assert_eq!(value(&g.player, "wall_hurt", -1.0), 0.0);
    assert!(g.events.contains(&GameEvent::Damage { amount: 1 }));
    g.step(&InputFrame::default());
    assert_eq!(g.player.health, 3.0);
}
#[test]
fn attack_animation_does_not_leave_falling_collision_mask_shrunk_next_tick() {
    let mut g = room(RulesPreset::Classic);
    g.player.pos = Vec2::new(80.0, 80.0);
    g.player.state = PlayerState::Falling;
    g.player.vel.y = 1.0;
    g.player.attack_timer = 5;
    set(&mut g.player, "collision_top", -6.0);
    g.step(&InputFrame::default());
    assert_eq!(value(&g.player, "collision_top", 0.0), -8.0);
}
#[test]
fn natural_grid_spawn_walk_fall_grab_release_repress_sequence_climbs_ledge() {
    for facing in [-1, 1] {
        let mut g = room(RulesPreset::Classic);
        for x in 10..14 {
            for y in 5..10 {
                g.world.set_tile(x, y, "oBlock");
            }
        }
        g.world
            .set_tile(if facing > 0 { 8 } else { 15 }, 5, "oBlock");
        g.player.pos = Vec2::new(if facing > 0 { 136.0 } else { 248.0 }, 72.0);
        g.player.state = PlayerState::Falling;
        g.player.grounded = false;
        let toward = InputFrame {
            left: facing < 0,
            right: facing > 0,
            ..Default::default()
        };
        g.step(&InputFrame::default());
        g.step(&InputFrame::default());
        assert!(g.player.grounded);
        let mut held = false;
        let mut grabbed = false;
        for _ in 0..60 {
            let press = !held && !g.player.grounded;
            if press {
                held = true;
            }
            g.step(&InputFrame {
                jump: held,
                jump_pressed: press,
                ..toward
            });
            if g.player.state == PlayerState::Hanging {
                grabbed = true;
                break;
            }
        }
        assert!(grabbed, "natural walk/fall did not reach ledge {facing}");
        assert_eq!(g.player.pos.y, 88.0);
        g.step(&InputFrame {
            jump_released: true,
            ..toward
        });
        assert_eq!(g.player.state, PlayerState::Hanging);
        g.step(&InputFrame {
            jump: true,
            jump_pressed: true,
            ..toward
        });
        assert_eq!(g.player.vel.y, -5.0);
        let mut landed = false;
        for _ in 0..20 {
            g.step(&InputFrame {
                jump: true,
                ..toward
            });
            landed |= g.player.grounded
                && g.player.pos.y == 72.0
                && g.player.pos.x > 155.0
                && g.player.pos.x < 229.0;
        }
        assert!(landed, "natural sequence did not land atop ledge {facing}");
    }
}

#[test]
fn actual_step_successful_push_pixels_gate_sound_at_block_origin_both_directions() {
    for direction in [-1.0, 1.0] {
        let mut g = Game::legacy_shell(1, RulesPreset::Classic);
        g.world = World::new(20, 20, Area::Mines, 1);
        for x in 0..20 {
            g.world.set_tile(x, 10, "oBlock");
        }
        g.player.pos = Vec2::new(88.0, 152.0);
        g.player.previous_pos = g.player.pos;
        g.player.state = PlayerState::Standing;
        g.player.grounded = true;
        g.player.pos.x = if direction > 0.0 { 91.0 } else { 117.0 };
        g.player.previous_pos = g.player.pos;
        let id = g.world.spawn("oPushBlock", Vec2::new(96.0, 144.0));
        g.world
            .set_tile(if direction > 0.0 { 8 } else { 4 }, 9, "oBlock");
        let input = InputFrame {
            left: direction < 0.0,
            right: direction > 0.0,
            ..Default::default()
        };
        let mut total_pixels = 0;
        let mut blocked_steps = 0;
        for _ in 0..80 {
            let before = g.world.entity(id).unwrap().pos;
            g.step(&input);
            let after = g.world.entity(id).unwrap().pos;
            let pixels = ((after.x - before.x) * direction) as usize;
            let sounds: Vec<_> = g
                .events
                .iter()
                .filter_map(|event| match event {
                    GameEvent::SoundIfIdle { name, pos } if name == "sndPush" => Some(*pos),
                    _ => None,
                })
                .collect();
            let expected: Vec<_> = (1..=pixels)
                .map(|pixel| Vec2::new(before.x + direction * pixel as f64, before.y))
                .collect();
            assert_eq!(sounds, expected);
            assert!(!g.events.iter().any(|event| {
                matches!(event, GameEvent::Sound { name, .. } if name == "sndPush")
            }));
            total_pixels += pixels;
            if total_pixels == 16 && pixels == 0 {
                blocked_steps += 1;
            }
        }
        assert_eq!(total_pixels, 16);
        assert!(
            blocked_steps > 10,
            "holding toward the wall never emits another push"
        );
    }
}
