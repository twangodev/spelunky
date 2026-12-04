use super::exits::{ExitAction, exit_query, redeem_held_idol};
use super::revival::{moai_revival_anchor, revive};
use super::*;
use crate::model::{Area, GameEvent, PlayerState, RulesPreset, World};

#[test]
fn udjat_blink_is_cleared_by_game_step_only_when_no_market_exists() {
    let mut no_market = Game::shell(31, RulesPreset::Classic);
    no_market.flags.insert("udjat_blink".into());
    initialize_level(&mut no_market);
    assert!(
        no_market.flags.contains("udjat_blink"),
        "oGame Create does not clear the global blink state"
    );
    game_step(&mut no_market, &InputFrame::default());
    assert!(
        !no_market.flags.contains("udjat_blink"),
        "the first source Game Step clears it when no oXMarket exists"
    );

    let mut market = Game::shell(32, RulesPreset::Classic);
    market.flags.insert("udjat_blink".into());
    market.world.spawn("oXMarket", Vec2::new(100.0, 100.0));
    initialize_level(&mut market);
    assert!(market.flags.contains("udjat_blink"));
    game_step(&mut market, &InputFrame::default());
    assert!(
        market.flags.contains("udjat_blink"),
        "the source oGame Step preserves the blink while a Market entrance exists"
    );
}

fn wanted_exit_room(exits: &[usize], wanted: &str) -> Game {
    let mut level = crate::level::Level::default();
    level.set_tile(3, 8, '@').unwrap();
    for x in 0..40 {
        level.set_tile(x, 9, '1').unwrap();
    }
    for &x in exits {
        level.set_tile(x, 8, 'X').unwrap();
    }
    let mut game = Game::shell(1, RulesPreset::Classic);
    if wanted == "murderer" {
        game.flags.insert("murderer".into());
    } else if wanted == "thief" {
        game.data.insert("thiefLevel".into(), 1.);
    }
    game.load_custom(&level, "wanted-exits.lvl", "");
    game
}

fn guards_by_birth(game: &Game) -> Vec<&crate::Entity> {
    let mut guards: Vec<_> = game
        .world
        .entities
        .iter()
        .filter(|e| e.alive && e.object == "oShopkeeper")
        .collect();
    guards.sort_by_key(|e| e.creation_serial);
    guards
}

#[test]
fn wanted_exit_actual_step_guards_every_authored_exit_once_in_birth_order() {
    for wanted in ["murderer", "thief"] {
        let mut game = wanted_exit_room(&[10, 30], wanted);
        assert_eq!(
            guards_by_birth(&game)
                .iter()
                .map(|e| e.pos)
                .collect::<Vec<_>>(),
            [Vec2::new(176., 144.), Vec2::new(496., 144.)],
            "oGame Create finishes the guard pass before the first Step ({wanted})"
        );
        // Storage order must not replace the fresh source family's order.
        game.world.entities.reverse();
        game.step(&InputFrame::default());
        let guards = guards_by_birth(&game);
        assert_eq!(
            guards.iter().map(|e| e.pos).collect::<Vec<_>>(),
            [Vec2::new(176., 144.), Vec2::new(496., 144.)],
            "{wanted}"
        );
        for guard in &guards {
            assert_eq!(guard.value("enemy_context_created"), 1.);
            assert_eq!(guard.value("angry"), 0.);
            assert_eq!(guard.value("angered"), 0.);
        }
        let ids: Vec<_> = guards.iter().map(|e| e.id).collect();
        game.step(&InputFrame::default());
        assert_eq!(
            guards_by_birth(&game)
                .iter()
                .map(|e| e.id)
                .collect::<Vec<_>>(),
            ids,
            "room initialization must not repeat"
        );
    }
}

#[test]
fn first_dispatcher_room_create_precedes_level_deactivation_for_offscreen_wanted_exit() {
    let mut game = Game::shell(8, RulesPreset::Classic);
    game.flags.insert("murderer".into());
    game.world = World::new(80, 40, Area::Mines, 2);
    game.world.name = "rLevel".into();
    game.world.entrance = Vec2::new(40.0, 144.0);
    game.world.exit = Vec2::new(1000.0, 144.0);
    game.player.pos = game.world.entrance;
    game.player.previous_pos = game.player.pos;
    game.player.state = PlayerState::Standing;
    game.player.grounded = true;
    game.camera = Vec2::default();
    game.previous_camera = game.camera;
    for x in 0..game.world.width {
        game.world.set_tile(x, 10, "oBrick");
    }

    let exit = game.spawn("oExit", game.world.exit);
    game.world
        .entity_mut(exit)
        .unwrap()
        .text
        .insert("type".into(), "Exit".into());
    game.spawn("oLevel", Vec2::default());
    assert!(!game.data.contains_key("progression_initialized"));

    // This is the first source simulation tick after room creation. The
    // oGame Create setup must create the keeper before oLevel's Step
    // deactivates entities outside the first camera region.
    game.step(&InputFrame::default());

    let guards = guards_by_birth(&game);
    assert_eq!(guards.len(), 1, "exactly one keeper belongs to this exit");
    assert_eq!(guards[0].pos, game.world.exit);
    assert_eq!(guards[0].state, 4);
    assert_eq!(guards[0].value("enemy_context_created"), 1.0);
    assert!(
        !guards[0].engine_active,
        "the first oLevel activation pass runs after room Create and freezes the offscreen guard"
    );
    assert!(game.data.contains_key("progression_initialized"));
}

#[test]
fn wanted_exit_actual_step_keeps_preexisting_keeper_and_adds_source_guard() {
    let mut game = wanted_exit_room(&[30], "murderer");
    let existing = game.spawn("oShopkeeper", Vec2::new(496., 144.));
    game.step(&InputFrame::default());
    let guards = guards_by_birth(&game);
    assert_eq!(guards.len(), 2);
    assert!(guards.iter().any(|e| e.id == existing));
    assert!(guards.iter().all(|e| e.pos == Vec2::new(496., 144.)));
}

#[test]
fn wanted_exit_actual_step_has_no_fallback_guard_without_an_exit() {
    let mut game = wanted_exit_room(&[], "murderer");
    game.step(&InputFrame::default());
    assert!(guards_by_birth(&game).is_empty());
}

#[test]
fn wanted_exit_actual_step_does_not_guard_olmecs_entrance_only_room() {
    let mut game = Game::shell(1, RulesPreset::Classic);
    game.start_from_hub(false, 16);
    game.flags.insert("murderer".into());
    assert_eq!(game.world.area, Area::Boss);
    assert_eq!(
        game.world
            .entities
            .iter()
            .filter(|e| e.object == "oEntrance")
            .count(),
        2
    );
    assert!(
        !game
            .world
            .entities
            .iter()
            .any(|e| crate::catalog::is_a(&e.object, "oExit"))
    );
    game.step(&InputFrame::default());
    assert!(guards_by_birth(&game).is_empty());
}

#[test]
fn wanted_exit_actual_step_leaves_nonwanted_custom_exits_unguarded() {
    let mut game = wanted_exit_room(&[10, 30], "");
    game.step(&InputFrame::default());
    assert!(guards_by_birth(&game).is_empty());
}

#[test]
fn wanted_exit_initializer_uses_inherited_create_type_and_runtime_overrides() {
    let mut game = wanted_exit_room(&[], "murderer");
    // load_custom already ran room Create. Clear its idempotence marker
    // here so these injected Create controls are present before the guard
    // scan; production entry ordering is covered by the test above.
    game.data.remove("progression_initialized");
    // oXMarket is produced before the guard pass by scrEntityGen. oXGold
    // normally appears later; its injected initial instance is a bounded
    // inherited-Create control, not a claim of a natural room-entry route.
    game.spawn("oXMarket", Vec2::new(176., 144.));
    game.spawn("oXGold", Vec2::new(240., 144.));
    let ordinary = game.spawn("oExit", Vec2::new(304., 144.));
    game.world
        .entity_mut(ordinary)
        .unwrap()
        .text
        .insert("type".into(), "Other Exit".into());
    let overridden_market = game.spawn("oXMarket", Vec2::new(368., 144.));
    game.world
        .entity_mut(overridden_market)
        .unwrap()
        .text
        .insert("type".into(), "Exit".into());
    initialize_level(&mut game);
    assert_eq!(
        guards_by_birth(&game)
            .iter()
            .map(|e| e.pos)
            .collect::<Vec<_>>(),
        [Vec2::new(240., 144.), Vec2::new(368., 144.)]
    );
}

fn game_over_blast_fixture(flags: &[&str]) -> Game {
    let mut game = Game::shell(123, RulesPreset::Classic);
    game.flags
        .extend(flags.iter().map(|flag| (*flag).to_owned()));
    for x in 0..game.world.width {
        game.world.set_tile(x, 3, "oBlock");
    }
    game.player.pos = Vec2::new(40., 40.);
    game.player.previous_pos = game.player.pos;
    game.player.money = 1000;
    game.world.spawn("oExplosion", game.player.pos);
    game.step(&InputFrame::default());
    assert_eq!(game.state, RunState::Dead);
    assert_eq!(game.lifetime_stats.level_deaths, [0; 16]);
    game
}

#[test]
fn real_fatal_blast_game_over_waits_for_reveal_count_and_explicit_acknowledgment() {
    let mut game = game_over_blast_fixture(&[]);
    game.step(&InputFrame::default());
    assert_eq!(game.game_over.draw_status, 1);
    assert_eq!(game.alarms[0], 50);
    for _ in 0..50 {
        game.step(&InputFrame::default());
    }
    assert_eq!(game.game_over.draw_status, 2);
    assert_eq!(game.alarms[1], 49, "Alarm1 ticks after Alarm0 schedules it");
    for _ in 0..49 {
        game.step(&InputFrame::default());
    }
    assert_eq!(game.game_over.draw_status, 3);
    assert_eq!(
        game.game_over.money_count, 100,
        "exactly1000 uses the100 tier"
    );
    for _ in 0..120 {
        game.step(&InputFrame::default());
    }
    assert_eq!(
        game.state,
        RunState::Dead,
        "reveal readiness never routes by itself"
    );
    assert_eq!(game.game_over.money_count, 1000);
    assert_eq!(game.lifetime_stats.level_deaths, [0; 16]);
    game.step(&InputFrame {
        start_pressed: true,
        ..Default::default()
    });
    assert_eq!(
        game.game_over.destination,
        Some(GameOverDestination::Scores)
    );
    assert_eq!(game.lifetime_stats.level_deaths[0], 1);
    assert_eq!(game.state, RunState::Transition);
    game.step(&InputFrame {
        attack_pressed: true,
        ..Default::default()
    });
    assert_eq!(game.lifetime_stats.level_deaths[0], 1);
}

#[test]
fn game_over_money_reveal_tracks_money_stolen_after_the_tally() {
    let mut game = game_over_blast_fixture(&[]);
    game.game_over.draw_status = 3;
    game.game_over.money_count = 1000;
    // A Monkey may steal from the corpse after Game Over reaches status 3.
    game.player.money = 500;

    game.step(&InputFrame::default());

    assert_eq!(game.game_over.money_count, 500);
}

#[test]
fn post_death_monkey_theft_updates_game_over_tally_on_next_step() {
    for seed in 0..32 {
        let mut game = game_over_blast_fixture(&[]);
        game.game_over.draw_status = 3;
        game.game_over.money_count = 1000;
        game.player.money = 1000;
        let monkey = game.spawn("oMonkey", game.player.pos);
        for actor in &mut game.world.entities {
            if actor.id != monkey {
                actor.alive = false;
            }
        }
        let actor = game.world.entity_mut(monkey).unwrap();
        actor.state = 7;
        actor.timer = 0;
        actor.data.insert("grab_x".into(), 0.0);
        actor.data.insert("grab_y".into(), 0.0);
        // Isolate the source theft branch from effects left by the fatal
        // blast; the Monkey itself still runs through Game::step.
        game.rng = crate::model::Rng::new(seed);

        game.step(&InputFrame::default());

        if game.player.money == 500 {
            assert_eq!(game.game_over.money_count, 1000);
            game.step(&InputFrame::default());
            assert_eq!(game.game_over.money_count, 500);
            return;
        }
    }
    panic!("bounded seeds should reach the Monkey's source money-theft branch");
}

#[test]
fn real_game_over_skip_and_ack_are_distinct_edges_with_source_routing_and_stat_gate() {
    for (flags, destination, counted) in [
        (&[][..], GameOverDestination::Scores, true),
        (&["tutorial"][..], GameOverDestination::Scores, false),
        (
            &["custom", "custom_level"][..],
            GameOverDestination::CustomLevels,
            false,
        ),
        (
            &["editor_test", "custom", "custom_level"][..],
            GameOverDestination::Editor,
            false,
        ),
    ] {
        let mut game = game_over_blast_fixture(flags);
        game.flags.insert("damsel_rescued".into());
        game.data.insert("pending_damsel_kisses".into(), 1.);
        game.data.insert("damsels".into(), 1.);
        game.player.bombs = 1.0;
        game.player.ropes = 2.0;
        game.player.equipment.insert("Jetpack".into());
        game.flags.insert("unlock_tunnel_man".into());
        game.step(&InputFrame {
            attack_pressed: true,
            ..Default::default()
        });
        assert_eq!(game.state, RunState::Dead);
        assert_eq!(game.game_over.draw_status, 3);
        assert_eq!(game.game_over.money_count, game.player.money);
        assert!(game.game_over.destination.is_none());
        assert_eq!(game.lifetime_stats.level_deaths, [0; 16]);
        game.step(&InputFrame::default());
        game.step(&InputFrame {
            start_pressed: true,
            ..Default::default()
        });
        assert_eq!(game.game_over.destination, Some(destination));
        assert_eq!(game.lifetime_stats.level_deaths[0], u64::from(counted));
        assert_eq!(
            (game.player.health, game.player.bombs, game.player.ropes),
            (4., 4., 4.)
        );
        assert!(game.player.equipment.is_empty());
        assert_eq!(game.data["pending_damsel_kisses"], 0.);
        assert_eq!(game.data["damsels"], 0.);
        assert!(!game.flags.contains("damsel_rescued"));
        assert!(game.flags.contains("unlock_tunnel_man"));
        assert_eq!(
            game.flags.contains("editor_test"),
            flags.contains(&"editor_test")
        );
        assert_eq!(
            game.flags.contains("custom"),
            destination == GameOverDestination::Editor
        );
        assert_eq!(
            game.flags.contains("custom_level"),
            destination == GameOverDestination::Editor
        );
    }
}
fn game(level: u32) -> Game {
    let mut g = Game::shell(1, RulesPreset::Classic);
    g.world.level = level;
    g.player.grounded = true;
    g.player.state = PlayerState::Standing;
    g.level_tick = 2;
    g
}
#[test]
fn ordinary_exit_requires_ground_and_input() {
    let mut g = game(2);
    g.world.spawn("oExit", g.player.pos);
    tick(&mut g, &InputFrame::default());
    assert_eq!(g.state, RunState::Playing);
    g.player.data.insert("source_k_up".into(), 1.0);
    tick(
        &mut g,
        &InputFrame {
            up: true,
            ..Default::default()
        },
    );
    assert_eq!(g.state, RunState::Ending);
    assert_eq!(g.data["next_level"], 3.);
}

#[test]
fn inactive_player_uses_cached_up_for_an_overlapping_exit() {
    let mut g = game(16);
    g.world.area = Area::Boss;
    g.world.name = "rOlmec".into();
    g.player.data.insert("active".into(), 0.0);
    g.player.state = PlayerState::Standing;
    g.player.grounded = true;
    g.player.data.insert("source_platform_grounded".into(), 1.0);
    g.world.spawn("oXEnd", g.player.pos);

    g.step(&InputFrame {
        up: true,
        ..Default::default()
    });

    assert_eq!(g.state, RunState::Playing);
    assert!(g.ending.is_none());

    g.player.data.insert("source_k_up".into(), 1.0);
    g.step(&InputFrame::default());

    assert_eq!(g.state, RunState::Ending);
    assert!(g.ending.is_some());
}

#[test]
fn ankh_revives_once_inside_moai_and_resets_interpolation() {
    let mut g = game(10);
    g.player.health = 0.0;
    g.player.equipment.insert("Ankh".into());
    let p = Vec2::new(100., 100.);
    g.world.spawn("oMoai", Vec2::new(p.x - 16., p.y - 16.));
    let id = g.world.spawn("oMoaiInside", p);
    tick(&mut g, &InputFrame::default());
    assert_eq!(g.player.health, 4.0);
    assert_eq!(g.player.pos, Vec2::new(p.x + 8., p.y + 8.));
    assert_eq!(g.player.previous_pos, g.player.pos);
    assert!(!g.player.has("Ankh"));
    assert!(g.world.entity(id).is_none());
    g.player.health = 0.0;
    tick(&mut g, &InputFrame::default());
    assert_eq!(g.player.health, 0.0);
    g.player.equipment.insert("Ankh".into());
    g.player.pos = g.world.entrance;
    tick(&mut g, &InputFrame::default());
    assert_eq!(g.player.health, 4.0);
    assert_eq!(
        g.player.pos,
        Vec2::new(p.x + 8., p.y + 8.),
        "the Moai remains the revival anchor after its inner blocker is removed"
    );
}

#[test]
fn source_ankh_moai_destroy_runs_inherited_solid_destroy_effects() {
    let mut g = game(10);
    let p = Vec2::new(100., 100.);
    g.world.spawn("oMoai", Vec2::new(p.x - 16., p.y - 16.));
    let inside = g.world.spawn("oMoaiInside", p);
    // oSolid.Destroy checks its literal point x+8,y-1; this source mask
    // covers that point and overlaps the inside block's translated mask.
    let spikes = g.world.spawn("oSpikes", Vec2::new(p.x, p.y - 8.));
    g.world.fluid_dirty = false;
    g.player.health = 0.0;
    g.player.equipment.insert("Ankh".into());

    revive(&mut g);

    assert!(g.world.entity(inside).is_none());
    assert!(g.world.entity(spikes).is_none());
    assert!(g.world.fluid_dirty);
}

#[test]
fn ghost_uses_original_counter_and_spawns_once() {
    let mut g = game(2);
    g.level_tick = 4000;
    g.data.insert("xtime".into(), 120000.);
    tick(&mut g, &InputFrame::default());
    assert!(!g.flags.contains("ghost_warning"));
    g.level_tick = 4001;
    g.data.insert("xtime".into(), 120030.);
    tick(&mut g, &InputFrame::default());
    assert!(g.flags.contains("ghost_warning"));
    g.level_tick = 5001;
    g.data.insert("xtime".into(), 150030.);
    tick(&mut g, &InputFrame::default());
    tick(&mut g, &InputFrame::default());
    assert_eq!(
        g.world
            .entities
            .iter()
            .filter(|e| e.object == "oGhost")
            .count(),
        1
    );
}

#[test]
fn actual_step_does_not_warn_or_spawn_ghost_in_load_room() {
    let mut g = game(7);
    g.world.name = "rLoadLevel".into();
    g.data.insert("xtime".into(), 150030.);

    g.step(&InputFrame::default());

    assert!(!g.flags.contains("ghost_warning"));
    assert!(!g.flags.contains("ghost_exists"));
    assert!(!g.world.entities.iter().any(|e| e.object == "oGhost"));
}

#[test]
fn actual_ghost_spawn_runs_its_source_create_sound_in_the_same_step() {
    let mut g = game(2);
    g.data.insert("xtime".into(), 150030.);

    g.step(&InputFrame::default());

    g.world
        .entities
        .iter()
        .find(|entity| entity.alive && entity.object == "oGhost")
        .expect("ghost should spawn after the run clock expires");
    assert!(
        g.events
            .iter()
            .any(|event| matches!(event, GameEvent::Sound { name, .. } if name == "sndGhost")),
        "oGhost Create plays sndGhost before its same-tick movement"
    );
}

#[test]
fn hedjet_suppresses_ghost() {
    let mut g = game(14);
    g.level_tick = 10000;
    g.data.insert("xtime".into(), 300000.);
    g.player.equipment.insert("Crown".into());
    tick(&mut g, &InputFrame::default());
    assert!(!g.flags.contains("ghost_exists"));
}
#[test]
fn golden_door_consumes_sceptre_only_with_crown() {
    let mut g = game(14);
    let id = g.world.spawn("oSceptre", g.player.pos);
    g.player.held = Some(id);
    g.world.entity_mut(id).unwrap().held = true;
    g.world.spawn("oGoldDoor", g.player.pos);
    tick(&mut g, &InputFrame::default());
    assert!(g.world.entity(id).is_some());
    g.player.equipment.insert("Crown".into());
    tick(&mut g, &InputFrame::default());
    assert!(g.world.entity(id).is_none());
    assert!(g.world.entities.iter().any(|e| e.object == "oXGold"));
}
#[test]
fn donation_unlocks_first_shortcut() {
    let mut g = game(4);
    g.player.money = 100000;
    let id = g.world.spawn("oTunnelMan", g.player.pos);
    g.world
        .entity_mut(id)
        .unwrap()
        .data
        .insert("donate".into(), 100000.);
    tick(
        &mut g,
        &InputFrame {
            pay_pressed: true,
            ..Default::default()
        },
    );
    assert_eq!(g.player.money, 0);
    assert!(g.flags.contains("shortcut_5"));
}
#[test]
fn boss_exit_begins_cinematic_and_custom_exit_keeps_link() {
    let mut g = game(16);
    g.world.area = Area::Boss;
    g.world.spawn("oExit", g.player.pos);
    g.player.data.insert("source_k_up".into(), 1.0);
    tick(
        &mut g,
        &InputFrame {
            up: true,
            ..Default::default()
        },
    );
    assert_eq!(g.state, RunState::Ending);
    let mut g = game(1);
    let id = g.world.spawn("oExit", g.player.pos);
    g.world
        .entity_mut(id)
        .unwrap()
        .text
        .insert("leadsTo".into(), "next.lvl".into());
    g.player.data.insert("source_k_up".into(), 1.0);
    tick(
        &mut g,
        &InputFrame {
            up: true,
            ..Default::default()
        },
    );
    assert!(g.flags.contains("custom_level:next.lvl"));
}
#[test]
fn generated_olmec_lava_death_opens_protected_exit_and_begins_ending() {
    let mut g = Game::shell(17, RulesPreset::Classic);
    g.world = crate::generation::generate(&mut g.rng, 16, &g.flags);
    g.player.pos = g.world.exit;
    g.player.previous_pos = g.player.pos;
    g.update_camera();
    assert!(
        g.world
            .entities
            .iter()
            .any(|e| e.object == "oEntrance" && e.value("boss_exit") > 0.)
    );
    assert!(!g.world.entities.iter().any(|e| e.object == "oXEnd"));
    // Standing at the closed, generated door cannot finish the campaign.
    g.step(&InputFrame {
        up: true,
        ..Default::default()
    });
    assert_eq!(g.state, RunState::Playing);
    let lava = g
        .world
        .entities
        .iter()
        .find(|e| e.object == "oLava" && e.pos.x == 304. && e.pos.y == 768.)
        .unwrap()
        .pos;
    assert_eq!(g.world.tile(19, 48).unwrap().object, "");
    // Reproduce the excavated shaft a player makes through the generated
    // underground rooms; keep the generated lava entities untouched.
    for y in 44..48 {
        for x in 19..23 {
            g.world.set_tile(x, y, "");
        }
    }
    let boss_id = g
        .world
        .entities
        .iter()
        .find(|e| e.object == "oOlmec")
        .unwrap()
        .id;
    let boss = g.world.entity_mut(boss_id).unwrap();
    // Start at the actual generated lava surface: feet enter first, then
    // authoritative ticks must sink the boss until its head enters lava.
    boss.pos = Vec2::new(lava.x, lava.y - 64.);
    boss.previous_pos = boss.pos;
    boss.state = 6;
    boss.vel = Vec2::default();
    g.step(&InputFrame::default());
    assert_eq!(g.world.entity(boss_id).unwrap().state, 4);
    assert!(!g.flags.contains("olmec_dead"));
    for _ in 0..700 {
        g.step(&InputFrame::default());
        if g.flags.contains("olmec_dead") {
            break;
        }
    }
    assert!(
        g.flags.contains("olmec_dead"),
        "Olmec must finish drowning while the player waits at the exit: state={:?}, boss={:?}",
        g.state,
        g.world.entity(boss_id).map(|e| (e.pos, e.vel, e.state))
    );
    assert!(g.world.entity(boss_id).is_none());
    let exit = g
        .world
        .entities
        .iter()
        .find(|e| e.object == "oXEnd")
        .unwrap();
    assert_eq!(exit.text.get("type").map(String::as_str), Some(""));
    assert_eq!(exit.value("blinkToggle"), 0.0);
    let exit = exit.pos;
    assert_eq!(exit, Vec2::new(640., 544.));
    assert!(g.world.tile(40, 35).unwrap().is_solid());
    assert!(
        g.world
            .entities
            .iter()
            .any(|e| e.object == "oTerrainMetadata"
                && e.pos == Vec2::new(648., 568.)
                && e.value("invincible") > 0.)
    );
    assert_eq!(g.state, RunState::Playing);
    // Approach from the open arena after the authored door is created;
    // keep normal player movement and portal input in the loop.
    g.player.pos = Vec2::new(exit.x - 32., exit.y + 8.);
    g.player.previous_pos = g.player.pos;
    g.player.vel = Vec2::default();
    for _ in 0..30 {
        g.step(&InputFrame {
            right: true,
            up: true,
            ..Default::default()
        });
        if g.state != RunState::Playing {
            break;
        }
    }
    assert!(g.player.grounded);
    assert_eq!(g.state, RunState::Ending);
    assert_eq!(
        g.ending.as_ref().unwrap().kind,
        crate::ending::EndingKind::Campaign
    );
    assert!(!g.events.contains(&GameEvent::Won));
    assert_eq!(
        g.world
            .entities
            .iter()
            .filter(|e| e.object == "oXEnd")
            .count(),
        1
    );
    assert_eq!(
        g.ending.as_ref().unwrap().kind,
        crate::ending::EndingKind::Campaign
    );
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
    assert_eq!((g.world.width, g.world.height), (40, 16));
    assert!(
        g.world
            .entities
            .iter()
            .any(|entity| entity.object == "oEnd")
    );
    assert!(
        g.world
            .entities
            .iter()
            .any(|entity| entity.object == "oPDummy")
    );
}

#[test]
fn game_step_olmec_exit_uses_source_point_query_for_dynamic_support() {
    let mut g = Game::shell(17, RulesPreset::Classic);
    g.world = crate::World::new(80, 50, Area::Boss, 17);
    g.world.area = Area::Boss;
    g.world.name = "rOlmec".into();
    g.player.pos = Vec2::new(640.0, 544.0);
    g.player.previous_pos = g.player.pos;
    g.update_camera();

    let entrance = g.world.spawn("oEntrance", Vec2::new(640.0, 544.0));
    g.world
        .entity_mut(entrance)
        .unwrap()
        .data
        .insert("boss_exit".into(), 1.0);
    let support = g.world.spawn("oPushBlock", Vec2::new(640.0, 560.0));
    // Keep the push block settled while the authoritative step reaches
    // oFinalBoss's late resource-ordered Step callback.
    g.world.set_tile(40, 36, "oTemple");
    let controller = g.world.spawn("oFinalBoss", Vec2::default());
    g.world
        .entity_mut(controller)
        .unwrap()
        .data
        .insert("olmecDead".into(), 1.0);

    assert!(g.world.tile(40, 35).unwrap().object.is_empty());
    g.step(&InputFrame::default());

    assert!(
        g.world.entity(entrance).is_some(),
        "the source oFinalBoss has no collision mask for its instance_place query"
    );
    assert!(
        g.world
            .entities
            .iter()
            .any(|entity| { entity.object == "oXEnd" && entity.pos == Vec2::new(640.0, 544.0) })
    );
    assert_eq!(
        g.world.tile(40, 35).unwrap().object,
        "",
        "Classic must reuse the active dynamic solid at (640,560)"
    );
    assert_eq!(g.world.entity(support).unwrap().value("invincible"), 1.0);
}

#[test]
fn new_olmec_exit_temple_runs_live_source_create_rng_and_gold_rolls() {
    for (roll_range, expected_sprite) in [(1..20, "sTempleGold"), (20..30, "sTempleGoldBig")] {
        let seed = (1..10_000)
            .find(|&seed| {
                let mut rng = crate::Rng::new(seed);
                roll_range.contains(&(rng.range(100) + 1))
            })
            .expect("a seed produces the requested Temple roll");
        let mut expected_rng = crate::Rng::new(seed);
        let roll = expected_rng.range(100) + 1;

        let mut g = Game::shell(seed, RulesPreset::Classic);
        g.rng = crate::Rng::new(seed);
        g.world = crate::World::new(42, 55, Area::Boss, 16);
        g.world.name = "rOlmec".into();
        let controller = g.world.spawn("oFinalBoss", Vec2::default());
        g.world
            .entity_mut(controller)
            .unwrap()
            .data
            .insert("olmecDead".into(), 1.0);
        let entrance = g.world.spawn("oEntrance", Vec2::new(640.0, 544.0));
        g.world
            .entity_mut(entrance)
            .unwrap()
            .data
            .insert("boss_exit".into(), 1.0);

        final_boss_step(&mut g, Some(controller));

        let tile = g.world.tile(40, 35).unwrap();
        assert_eq!(tile.object, "oTemple");
        let metadata = g
            .world
            .entities
            .iter()
            .find(|entity| {
                entity.alive
                    && entity.object == "oTerrainMetadata"
                    && entity.pos == Vec2::new(648.0, 568.0)
            })
            .expect("created Temple has source terrain metadata");
        assert_eq!(
            metadata.text.get("terrain_sprite").map(String::as_str),
            Some(expected_sprite)
        );
        assert_eq!(metadata.value("n"), f64::from(roll));
        assert_eq!(metadata.value("invincible"), 1.0);
        assert_eq!(metadata.value("gold_chunks"), 3.0);
        assert_eq!(
            g.rng.next_u64(),
            expected_rng.next_u64(),
            "the runtime Create consumes its rand(1,100) draw"
        );
    }
}

#[test]
fn o_final_boss_game_step_runs_every_source_temple_treasure_branch() {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Treasure {
        None,
        Sapphire,
        Emerald,
        Ruby,
        Underground(u8),
    }

    fn source_create(seed: u32, city: bool) -> (u32, &'static str, Treasure, crate::Rng) {
        // Independent test transcription of oTemple.Create's source-order
        // rand calls. This selects fixtures; Game::step below runs the
        // actual oFinalBoss callback and its live Create path.
        let mut rng = crate::Rng::new(seed);
        let roll = rng.range(100) + 1;
        let (sprite, treasure) = if city {
            ("sGTemple", Treasure::None)
        } else if roll < 20 {
            ("sTempleGold", Treasure::None)
        } else if roll < 30 {
            ("sTempleGoldBig", Treasure::None)
        } else if rng.range(60) == 0 {
            ("sTemple", Treasure::Sapphire)
        } else if rng.range(80) == 0 {
            ("sTemple", Treasure::Emerald)
        } else if rng.range(100) == 0 {
            ("sTemple", Treasure::Ruby)
        } else if rng.range(1200) == 0 {
            ("sTemple", Treasure::Underground(rng.range(19) as u8))
        } else {
            ("sTemple", Treasure::None)
        };
        (roll, sprite, treasure, rng)
    }

    fn game_for_source_step(seed: u32, city: bool) -> (Game, u64) {
        let mut game = Game::shell(seed, RulesPreset::Classic);
        game.rng = crate::Rng::new(seed);
        game.world = crate::World::new(42, 55, Area::Boss, 16);
        game.world.name = "rOlmec".into();
        game.data.insert("progression_initialized".into(), 1.0);
        game.level_tick = 1;
        if city {
            game.flags.insert("cityOfGold".into());
        }
        game.player.pos = Vec2::new(320.0, 320.0);
        game.player.previous_pos = game.player.pos;
        let entrance = game.world.spawn("oEntrance", Vec2::new(640.0, 544.0));
        game.world
            .entity_mut(entrance)
            .unwrap()
            .data
            .insert("boss_exit".into(), 1.0);
        let controller = game.world.spawn("oFinalBoss", Vec2::default());
        game.world
            .entity_mut(controller)
            .unwrap()
            .data
            .insert("olmecDead".into(), 1.0);
        (game, entrance)
    }

    const UNDERGROUND: [(&str, f64, f64); 19] = [
        ("oJetpack", 0.0, -2.0),
        ("oCapePickup", 0.0, 0.0),
        ("oShotgun", 0.0, 0.0),
        ("oMattock", 0.0, 0.0),
        ("oTeleporter", 0.0, 3.0),
        ("oGloves", 0.0, -1.0),
        ("oSpectacles", 0.0, 0.0),
        ("oWebCannon", -2.0, 0.0),
        ("oPistol", 0.0, 0.0),
        ("oMitt", 0.0, -1.0),
        ("oPaste", 0.0, 0.0),
        ("oSpringShoes", 0.0, 0.0),
        ("oSpikeShoes", 0.0, 0.0),
        ("oMachete", 0.0, 0.0),
        ("oBombBox", 0.0, -2.0),
        ("oBow", 0.0, 0.0),
        ("oCompass", 0.0, 0.0),
        ("oParaPickup", 0.0, 0.0),
        ("oRopePile", 0.0, 0.0),
    ];
    let cases = [
        (false, "sTempleGold", Treasure::None),
        (false, "sTempleGoldBig", Treasure::None),
        (true, "sGTemple", Treasure::None),
        (false, "sTemple", Treasure::Sapphire),
        (false, "sTemple", Treasure::Emerald),
        (false, "sTemple", Treasure::Ruby),
        (false, "sTemple", Treasure::Underground(0)),
        (false, "sTemple", Treasure::None),
    ];

    for (city, expected_sprite, expected_treasure) in cases {
        let (seed, roll, mut expected_rng, expected_treasure) = (1..2_000_000)
            .find_map(|seed| {
                let (roll, sprite, treasure, rng) = source_create(seed, city);
                let branch_matches = match (expected_treasure, treasure) {
                    (Treasure::Underground(_), Treasure::Underground(_)) => true,
                    (expected, actual) => expected == actual,
                };
                (sprite == expected_sprite && branch_matches).then_some((seed, roll, rng, treasure))
            })
            .expect("a deterministic seed reaches each Classic Temple Create branch");

        let (mut game, entrance) = game_for_source_step(seed, city);
        game.step(&InputFrame::default());

        assert!(game.flags.contains("boss_door_open"));
        assert!(
            game.world.entities.iter().any(|entity| {
                entity.object == "oXEnd" && entity.pos == Vec2::new(640.0, 544.0)
            })
        );
        assert!(
            game.world
                .entities
                .iter()
                .chain(game.dispatcher.hidden_entities())
                .any(|entity| entity.id == entrance && entity.alive)
        );
        assert_eq!(game.world.tile(40, 35).unwrap().object, "oTemple");
        let metadata = game
            .world
            .entities
            .iter()
            .find(|entity| {
                entity.alive
                    && entity.object == "oTerrainMetadata"
                    && entity.pos == Vec2::new(648.0, 568.0)
            })
            .expect("the source-created Temple retains its live Create result");
        assert_eq!(metadata.value("n"), f64::from(roll));
        assert_eq!(
            metadata.text.get("terrain_sprite").map(String::as_str),
            Some(expected_sprite)
        );
        let expected_gold = match expected_sprite {
            "sTempleGold" => (3.0, 0.0),
            "sTempleGoldBig" | "sGTemple" => (3.0, 1.0),
            _ => (0.0, 0.0),
        };
        assert_eq!(metadata.value("gold_chunks"), expected_gold.0);
        assert_eq!(metadata.value("gold_nuggets"), expected_gold.1);
        assert_eq!(metadata.value("invincible"), 1.0);

        let expected_child = match expected_treasure {
            Treasure::Sapphire => Some(("oSapphireBig", 0.0, 0.0, false)),
            Treasure::Emerald => Some(("oEmeraldBig", 0.0, 0.0, false)),
            Treasure::Ruby => Some(("oRubyBig", 0.0, 0.0, false)),
            Treasure::Underground(index) => {
                let (object, dx, dy) = UNDERGROUND[usize::from(index)];
                Some((object, dx, dy, true))
            }
            Treasure::None => None,
        };
        let actual_children: Vec<_> = game
            .world
            .entities
            .iter()
            .filter(|entity| {
                entity.alive
                    && (matches!(
                        entity.object.as_str(),
                        "oSapphireBig" | "oEmeraldBig" | "oRubyBig"
                    ) || UNDERGROUND
                        .iter()
                        .any(|(name, _, _)| entity.object == *name))
            })
            .collect();
        assert_eq!(
            actual_children.len(),
            if expected_child.is_some() { 1 } else { 0 }
        );
        if let Some((object, dx, dy, underground)) = expected_child {
            let child = actual_children
                .iter()
                .find(|entity| entity.object == object)
                .expect("the selected source Temple Create child exists");
            assert_eq!(child.pos, Vec2::new(648.0 + dx, 568.0 + dy));
            if underground {
                assert_eq!(child.value("cost"), 0.0);
                assert_eq!(child.value("forSale"), 0.0);
            }
        }
        assert_eq!(
            game.rng.next_u64(),
            expected_rng.next_u64(),
            "oTemple.Create consumes the source-order random draws"
        );
    }
}
#[test]
fn tunnel_offers_follow_source_stages_and_area_boundaries() {
    let mut g = game(4);
    g.state = RunState::Transition;
    assert_eq!(
        tunnel_offer(&g),
        Some(TunnelOffer {
            stage: 1,
            remaining: 100000,
            destination: 5
        })
    );
    g.world.level = 8;
    assert_eq!(tunnel_offer(&g), None);
    g.flags.insert("shortcut_5".into());
    assert_eq!(
        tunnel_offer(&g),
        Some(TunnelOffer {
            stage: 2,
            remaining: 200000,
            destination: 9
        })
    );
    g.world.level = 12;
    assert_eq!(tunnel_offer(&g), None);
    g.flags.insert("shortcut_9".into());
    // The source first-encounter marker was consumed on an earlier run.
    g.data.insert("tunnel3_remaining".into(), 300000.);
    assert_eq!(
        tunnel_offer(&g),
        Some(TunnelOffer {
            stage: 3,
            remaining: 300000,
            destination: 13
        })
    );
    g.flags.insert("shortcut_13".into());
    assert_eq!(tunnel_offer(&g), None);
}

#[test]
fn reset_tunnel_markers_skip_once_then_become_payable() {
    let mut g = game(4);
    g.state = RunState::Transition;
    g.data.insert("tunnel1_remaining".into(), 100001.);
    g.data.insert("tunnel2_remaining".into(), 200001.);
    assert_eq!(tunnel_offer(&g), None);

    g.next_level();
    assert_eq!(g.data["tunnel1_remaining"], 100000.);
    assert_eq!(g.data["tunnel2_remaining"], 200001.);

    g.world.level = 4;
    g.state = RunState::Transition;
    assert_eq!(tunnel_offer(&g).unwrap().remaining, 100000);

    g.flags.insert("shortcut_5".into());
    g.world.level = 8;
    g.data.insert("tunnel2_remaining".into(), 200001.);
    assert_eq!(tunnel_offer(&g), None);
    g.next_level();
    assert_eq!(g.data["tunnel2_remaining"], 200000.);

    g.world.level = 8;
    g.state = RunState::Transition;
    assert_eq!(tunnel_offer(&g).unwrap().remaining, 200000);

    g.flags.insert("shortcut_9".into());
    g.world.level = 12;
    g.data.insert("tunnel3_remaining".into(), 300001.);
    assert_eq!(tunnel_offer(&g), None);
    g.next_level();
    assert_eq!(g.data["tunnel3_remaining"], 300000.);
    g.world.level = 12;
    g.state = RunState::Transition;
    assert_eq!(tunnel_offer(&g).unwrap().remaining, 300000);
}

#[test]
fn completing_stage_two_seeds_and_consumes_stage_three_first_encounter_marker() {
    let mut g = game(4);
    g.world.level = 8;
    g.state = RunState::Transition;
    g.flags.insert("shortcut_5".into());
    g.data.insert("tunnel2_remaining".into(), 200_000.);
    g.player.money = 200_000;

    assert_eq!(donate_to_tunnel(&mut g, 200_000), 200_000);
    assert!(g.flags.contains("shortcut_9"));
    assert_eq!(g.data["tunnel3_remaining"], 300_001.);

    g.world.level = 12;
    g.state = RunState::Transition;
    assert_eq!(tunnel_offer(&g), None);

    g.next_level();
    assert_eq!(g.data["tunnel3_remaining"], 300_000.);
    g.world.level = 12;
    g.state = RunState::Transition;
    assert_eq!(tunnel_offer(&g).unwrap().remaining, 300_000);
}

#[test]
fn partial_transition_donation_preserves_world_and_carry_and_survives_runs() {
    let mut g = game(4);
    g.state = RunState::Transition;
    g.player.money = 30000;
    let id = g.world.spawn("oShotgun", g.player.pos);
    g.world.entity_mut(id).unwrap().held = true;
    g.player.held = Some(id);
    g.flags.insert("carry:oShotgun".into());
    let world = serde_json::to_string(&g.world).unwrap();
    let tick = g.tick;
    assert_eq!(donate_to_tunnel(&mut g, 50000), 30000);
    assert_eq!(g.player.money, 0);
    assert_eq!(g.data["tunnel1_remaining"], 70000.);
    assert_eq!(g.state, RunState::Transition);
    assert_eq!(g.tick, tick);
    assert_eq!(g.player.held, Some(id));
    assert!(g.flags.contains("carry:oShotgun"));
    assert_eq!(serde_json::to_string(&g.world).unwrap(), world);
    let mut next = game(4);
    next.state = RunState::Transition;
    next.flags = g.flags.clone();
    next.data = g.data.clone();
    next.player.money = 80000;
    assert_eq!(tunnel_offer(&next).unwrap().remaining, 70000);
    assert_eq!(donate_to_tunnel(&mut next, u32::MAX), 70000);
    assert_eq!(next.player.money, 10000);
    assert!(next.flags.contains("shortcut_5"));
    assert_eq!(donate_to_tunnel(&mut next, 1000), 0);
}
#[test]
fn donation_rejects_playing_custom_tutorial_and_wrong_boundary() {
    let mut g = game(4);
    g.player.money = 100000;
    assert_eq!(donate_to_tunnel(&mut g, 100), 0);
    g.state = RunState::Transition;
    g.flags.insert("custom_level".into());
    assert_eq!(donate_to_tunnel(&mut g, 100), 0);
    g.flags.clear();
    g.flags.insert("tutorial".into());
    assert_eq!(donate_to_tunnel(&mut g, 100), 0);
    g.flags.clear();
    g.world.level = 3;
    assert_eq!(donate_to_tunnel(&mut g, 100), 0);
    assert_eq!(g.player.money, 100000);
}
fn carried_exit(object: &str) -> (Game, u64) {
    let mut g = Game::shell(3, RulesPreset::Classic);
    g.world.spawn("oExit", Vec2::new(80., 48.));
    for x in 0..g.world.width {
        g.world.set_tile(x, 4, "oTemple");
    }
    g.player.pos = Vec2::new(85., 56.);
    g.player.previous_pos = g.player.pos;
    g.player.grounded = true;
    let id = g.world.spawn(object, g.player.pos);
    g.world.entity_mut(id).unwrap().held = true;
    g.player.held = Some(id);
    (g, id)
}
#[test]
fn actual_step_exit_advances_source_level_before_transition_load() {
    let (mut game, _) = carried_exit("oRock");
    game.data.insert("currLevel".into(), 1.);
    game.data.insert("levelType".into(), 0.);

    game.step(&InputFrame {
        up: true,
        ..Default::default()
    });

    assert_eq!(game.state, RunState::Ending);
    assert_eq!(game.data["currLevel"], 2.);
    assert_eq!(game.data["next_level"], 2.);
    assert_eq!(game.data["levelType"], 0.);

    // Let the actual exit animation and transition tally finish through
    // Game::step, then apply the same next-room setup used by the host.
    for _ in 0..180 {
        if game.state == RunState::Transition {
            break;
        }
        game.step(&InputFrame {
            attack_pressed: true,
            ..Default::default()
        });
    }
    assert_eq!(game.state, RunState::Transition);
    assert_eq!(game.world.name, "rTransition1");
    assert_eq!(game.data["currLevel"], 2.);
    assert_eq!(game.data["levelType"], 0.);

    game.next_level();
    assert_eq!(game.world.level, 2);
    assert_eq!(game.data["currLevel"], 2.);
    assert_eq!(game.data["levelType"], 0.);
}

#[test]
fn actual_step_carries_light_items_but_drops_heavy_bodies_at_centered_exit() {
    for object in ["oRock", "oSkull", "oShotgun", "oSceptre"] {
        let (mut g, _) = carried_exit(object);
        g.step(&InputFrame {
            up: true,
            ..Default::default()
        });
        assert_eq!(g.state, RunState::Ending);
        assert_eq!(g.player.pos, Vec2::new(88., 56.));
        assert!(g.flags.contains(&format!("carry:{object}")));
        g.next_level();
        let held = g.world.entity(g.player.held.unwrap()).unwrap();
        assert_eq!(held.object, object);
    }
    for object in ["oCrate", "oChest", "oLampItem"] {
        let (mut g, id) = carried_exit(object);
        g.step(&InputFrame {
            up: true,
            ..Default::default()
        });
        assert_eq!(g.state, RunState::Ending);
        assert!(!g.flags.iter().any(|f| f.starts_with("carry:")));
        assert!(!g.world.entity(id).unwrap().held);
    }
}
#[test]
fn actual_step_refunds_unarmed_bomb_and_rope_but_leaves_armed_bomb() {
    for (object, bombs, ropes) in [("oBomb", 5.0, 4.0), ("oRopeThrow", 4.0, 5.0)] {
        let (mut g, id) = carried_exit(object);
        g.step(&InputFrame {
            up: true,
            ..Default::default()
        });
        assert_eq!(g.state, RunState::Ending);
        assert_eq!((g.player.bombs, g.player.ropes), (bombs, ropes));
        assert!(g.world.entity(id).is_none());
        assert!(!g.flags.iter().any(|f| f.starts_with("carry:")));
    }
    let (mut g, id) = carried_exit("oBomb");
    crate::items::explosives::arm_bomb(g.world.entity_mut(id).unwrap());
    g.step(&InputFrame {
        up: true,
        ..Default::default()
    });
    assert_eq!(g.player.bombs, 4.0);
    assert!(!g.world.entity(id).unwrap().held);
    assert!(!g.flags.contains("carry:oBomb"));
}
#[test]
fn actual_step_redeems_crystal_skull_and_rescues_held_damsel_once() {
    let (mut g, id) = carried_exit("oCrystalSkull");
    g.world.area = Area::Jungle;
    g.world.level = 5;
    g.data.insert("currLevel".into(), 5.);
    g.data.insert("levelType".into(), 1.);
    g.step(&InputFrame {
        up: true,
        ..Default::default()
    });
    assert_eq!(
        g.player.money as f64 + g.data.get("collect").copied().unwrap_or(0.),
        30000.
    );
    assert!(g.world.entity(id).is_none());
    let (mut g, _) = carried_exit("oDamsel");
    g.step(&InputFrame {
        up: true,
        ..Default::default()
    });
    assert_eq!(g.data["damsels"], 1.);
    assert_eq!(g.player.health, 4.0);
    g.next_level();
    assert_eq!(g.player.health, 5.0);
}

#[test]
fn actual_olmec_exit_pays_carried_idol_and_crystal_skull_at_level_type_four_value() {
    for (object, counter, payout) in [
        ("oGoldIdol", "idols", 25_000.),
        ("oCrystalSkull", "skulls", 75_000.),
    ] {
        let (mut game, id) = carried_exit(object);
        game.world.area = Area::Boss;
        game.world.level = 16;
        game.data.insert("currLevel".into(), 16.);
        game.data.insert("levelType".into(), 4.);

        game.step(&InputFrame {
            up: true,
            ..Default::default()
        });

        assert_eq!(game.state, RunState::Ending, "{object}");
        assert_eq!(game.data[counter], 1., "{object}");
        assert_eq!(game.data["idolsConverted"], 1., "{object}");
        assert_eq!(
            game.player.money as f64 + game.data.get("collect").copied().unwrap_or(0.),
            payout,
            "{object}"
        );
        assert!(game.world.entity(id).is_none(), "{object}");
    }
}

#[test]
fn actual_step_inventory_bomb_exit_recreates_remembered_weapon_type() {
    let (mut g, id) = carried_exit("oShotgun");
    g.step(&InputFrame {
        cycle_pressed: true,
        ..Default::default()
    });
    assert_eq!(g.player.pickup_item_type, "Shotgun");
    assert!(g.world.entity(id).is_none());
    assert_eq!(g.player.bombs, 3.0);
    let bomb = g.player.held.unwrap();
    assert_eq!(g.world.entity(bomb).unwrap().object, "oBomb");
    g.step(&InputFrame {
        up: true,
        ..Default::default()
    });
    assert_eq!(g.state, RunState::Ending);
    assert_eq!(g.player.bombs, 4.0);
    assert!(!g.player.data.contains_key("stash_id"));
    assert!(g.flags.contains("carry:oShotgun"));
    g.next_level();
    let held = g.world.entity(g.player.held.unwrap()).unwrap();
    assert_eq!(held.object, "oShotgun");
    assert_eq!(held.value("stashed"), 0.);
    assert!(held.pos.distance(g.player.pos) < 1.);
}

#[test]
fn actual_market_exits_consume_the_forced_market_once() {
    let mut game = Game::shell(0, RulesPreset::Classic);
    game.start_from_hub(false, 5);
    game.player.pos = game.world.entrance;
    game.player.previous_pos = game.player.pos;
    game.player.grounded = true;
    game.player.state = PlayerState::Standing;
    game.world.spawn("oXMarket", game.player.pos);
    game.step(&InputFrame {
        up: true,
        ..Default::default()
    });
    assert_eq!(game.state, RunState::Ending);
    assert_eq!(game.data["next_level"], 6.);
    assert!(game.flags.contains("genBlackMarket"));

    game.next_level();
    assert_eq!(game.world.level, 6);
    assert_eq!(game.world.name, "Black Market");
    assert!(game.flags.contains("genBlackMarket"));
    assert!(game.flags.contains("made_black_market"));
    game.step(&InputFrame::default());
    assert!(game.flags.contains("made_black_market"));

    for x in 0..game.world.width {
        game.world.set_tile(x, 4, "oLush");
    }
    let ordinary_exit = game.world.spawn("oExit", Vec2::new(80., 48.));
    game.player.pos = Vec2::new(85., 56.);
    game.player.previous_pos = game.player.pos;
    game.player.grounded = true;
    game.player.state = PlayerState::Standing;
    game.player.attack_timer = 0;
    game.step(&InputFrame {
        up: true,
        ..Default::default()
    });
    let market_exit_query = exit_query(&mut game, "oExit");
    assert_eq!(
        game.state,
        RunState::Ending,
        "market exit interaction failed at {:?}; door {:?}, state {:?}, grounded {}, stun {}, attack {}, exiting {}, sprite {}, health {}, query {:?}",
        game.player.pos,
        game.world.entity(ordinary_exit).map(|door| door.pos),
        game.player.state,
        game.player.grounded,
        game.player.stun,
        game.player.attack_timer,
        game.player.is_exiting(),
        game.player.sprite,
        game.player.health,
        market_exit_query
    );
    assert_eq!(game.data["next_level"], 7.);
    // World-local entity IDs may be reused after next_level replaces the
    // World, so assert the consumed Market entrance by its source type.
    assert!(
        !game
            .world
            .entities
            .iter()
            .any(|entity| entity.alive && entity.object == "oXMarket")
    );

    game.next_level();
    assert_eq!(game.world.level, 7);
    assert_ne!(game.world.name, "Black Market");
    assert!(game.flags.contains("genBlackMarket"));
}

#[test]
fn actual_step_secret_exits_clear_charged_arrow() {
    for object in ["oXMarket", "oXGold"] {
        let mut game = game(2);
        for x in 0..game.world.width {
            game.world.set_tile(x, 4, "oBlock");
        }
        game.player.pos = Vec2::new(80., 56.);
        game.player.previous_pos = game.player.pos;
        game.player.grounded = true;
        game.player.state = PlayerState::Standing;
        game.player.data.insert("hold_arrow".into(), 1.0);
        game.world.spawn(object, game.player.pos);

        game.step(&InputFrame {
            up: true,
            ..Default::default()
        });

        assert_eq!(game.state, RunState::Ending, "{object}");
        assert_eq!(game.player.data.get("hold_arrow"), Some(&0.0), "{object}");
    }
}

#[test]
fn actual_step_udjat_alarm_holds_blink_and_alternates_source_sounds() {
    let (mut g, _) = carried_exit("oRock");
    g.player.pos = Vec2::new(88., 56.);
    g.player.previous_pos = g.player.pos;
    g.world.spawn("oXMarket", Vec2::new(92., 56.));
    g.player.equipment.insert("UdjatEye".into());
    g.step(&InputFrame::default());
    assert!(!g.flags.contains("udjat_blink"));
    for _ in 0..4 {
        g.step(&InputFrame::default());
    }
    assert!(g.flags.contains("udjat_blink"));
    assert!(
        g.events
            .iter()
            .any(|e| matches!(e,GameEvent::Sound{name,..} if name=="sndBlink1"))
    );
    g.step(&InputFrame::default());
    assert!(g.flags.contains("udjat_blink"));
    for _ in 0..3 {
        g.step(&InputFrame::default());
    }
    assert!(!g.flags.contains("udjat_blink"));
    assert!(
        g.events
            .iter()
            .any(|e| matches!(e,GameEvent::Sound{name,..} if name=="sndBlink2"))
    );
}
#[test]
fn actual_step_gold_door_requires_held_sceptre_sprite_overlap() {
    let mut g = Game::shell(2, RulesPreset::Classic);
    for x in 0..g.world.width {
        g.world.set_tile(x, 4, "oTemple");
    }
    g.player.pos = Vec2::new(67., 56.);
    g.player.previous_pos = g.player.pos;
    g.player.grounded = true;
    g.player.equipment.insert("Crown".into());
    let sceptre = g.world.spawn("oSceptre", g.player.pos);
    g.player.held = Some(sceptre);
    g.world.entity_mut(sceptre).unwrap().held = true;
    let door = g.world.spawn("oGoldDoor", Vec2::new(80., 48.));
    g.step(&InputFrame::default());
    assert!(g.world.entity(door).is_some());
    assert!(g.world.entity(sceptre).is_some());
    g.player.pos.x = 70.;
    g.player.previous_pos = g.player.pos;
    g.step(&InputFrame::default());
    assert!(g.world.entity(door).is_none());
    assert!(g.world.entity(sceptre).is_none());
    assert!(g.world.entities.iter().any(|e| e.object == "oXGold"));
}

#[test]
fn actual_step_gold_door_uses_the_receiving_collision_pair() {
    let mut g = Game::shell(3, RulesPreset::Classic);
    let event_first_door = g.world.spawn("oGoldDoor", Vec2::new(88.0, 48.0));
    crate::dispatcher::register_instances(&mut g);
    let storage_first_door = g.world.spawn("oGoldDoor", Vec2::new(80.0, 48.0));
    crate::dispatcher::register_instances(&mut g);

    // Dispatcher registration records source instance order. Put the
    // other receiver first in World storage so a global scan would pick it.
    let event_index = g
        .world
        .entities
        .iter()
        .position(|entity| entity.id == event_first_door)
        .unwrap();
    let storage_index = g
        .world
        .entities
        .iter()
        .position(|entity| entity.id == storage_first_door)
        .unwrap();
    g.world.entities.swap(event_index, storage_index);
    for x in 0..g.world.width {
        g.world.set_tile(x, 4, "oTemple");
    }
    g.player.pos = Vec2::new(88.0, 56.0);
    g.player.previous_pos = g.player.pos;
    g.player.grounded = true;
    g.player.state = PlayerState::Standing;
    g.player.equipment.insert("Crown".into());
    let sceptre = g.world.spawn("oSceptre", g.player.pos);
    g.player.held = Some(sceptre);
    g.world.entity_mut(sceptre).unwrap().held = true;

    assert!(
        g.world
            .entity(event_first_door)
            .unwrap()
            .event_intersects(g.world.entity(sceptre).unwrap())
    );
    assert!(
        g.world
            .entity(storage_first_door)
            .unwrap()
            .event_intersects(g.world.entity(sceptre).unwrap())
    );
    assert_eq!(
        crate::dispatcher::descendant_instances(&g, "oGoldDoor"),
        [
            crate::dispatcher::Instance::Entity(event_first_door),
            crate::dispatcher::Instance::Entity(storage_first_door),
        ]
    );

    g.step(&InputFrame::default());

    assert!(g.world.entity(event_first_door).is_none());
    assert!(g.world.entity(storage_first_door).is_some());
    assert!(g.world.entity(sceptre).is_none());
    let opened = g
        .world
        .entities
        .iter()
        .find(|entity| entity.object == "oXGold")
        .expect("the actual collision receiver creates the XGold");
    assert_eq!(opened.pos, Vec2::new(88.0, 48.0));
    assert_eq!(opened.text.get("type").map(String::as_str), Some("Exit"));
    assert_eq!(opened.text.get("leadsTo").map(String::as_str), Some(""));
}

#[test]
fn actual_step_deposits_idol_and_damsel_without_exiting() {
    let (mut g, id) = carried_exit("oGoldIdol");
    g.step(&InputFrame::default());
    assert_eq!(g.state, RunState::Playing);
    assert!(g.world.entity(id).is_none());
    assert!(g.player.held.is_none());
    assert_eq!(g.data["collect"], 5000.);
    assert_eq!(g.data["idols"], 1.);

    let (mut g, id) = carried_exit("oDamsel");
    g.step(&InputFrame::default());
    assert_eq!(g.state, RunState::Playing);
    assert!(g.player.held.is_none());
    let rescued = g.world.entity(id).expect("damsel plays its exit animation");
    assert_eq!(rescued.state, 4);
    assert_eq!(rescued.sprite, "sDamselExit2");
    assert_eq!(rescued.pos, Vec2::new(88., 56.));
    assert_eq!(g.data["pending_damsel_kisses"], 1.);
    g.step(&InputFrame::default());
    assert_eq!(g.data["damsels"], 1., "rescue must be counted only once");
}

#[test]
fn player_activated_exit_uses_the_held_damsel_exit_animation() {
    let (mut g, id) = carried_exit("oDamsel");
    g.step(&InputFrame {
        up: true,
        ..Default::default()
    });

    assert_eq!(g.state, RunState::Ending);
    assert_eq!(g.player.held, None);
    let rescued = g
        .world
        .entity(id)
        .expect("rescued Damsel remains in the exit room");
    assert_eq!(rescued.state, 4);
    assert_eq!(rescued.sprite, "sDamselExit");
    assert_eq!(g.data["damsels"], 1.);
    assert_eq!(g.data["pending_damsel_kisses"], 1.);
}

fn walk_carried_item_to_portal(object: &str, door: &str) -> (Game, u64) {
    let mut g = Game::shell(3, RulesPreset::Classic);
    g.world = crate::World::new(
        40,
        20,
        if door == "oXEnd" {
            Area::Boss
        } else {
            Area::Mines
        },
        if door == "oXEnd" { 16 } else { 1 },
    );
    for x in 0..g.world.width {
        g.world.set_tile(x, 4, "oTemple");
    }
    g.world.spawn(door, Vec2::new(128., 48.));
    g.player.pos = Vec2::new(88., 56.);
    g.player.previous_pos = g.player.pos;
    g.player.grounded = true;
    let id = g.world.spawn(object, g.player.pos);
    g.step(&InputFrame::default());
    g.step(&InputFrame {
        down: true,
        attack_pressed: true,
        ..Default::default()
    });
    assert_eq!(g.player.held, Some(id), "controller pickup: {object}");
    assert!(g.world.entity(id).unwrap().held);
    for _ in 0..60 {
        if g.player.pos.x >= 132. {
            break;
        }
        g.step(&InputFrame {
            right: true,
            ..Default::default()
        });
    }
    assert!((132.0..144.0).contains(&g.player.pos.x));
    assert!(g.player.grounded);
    (g, id)
}

#[test]
fn actual_pickup_and_walk_redeems_at_ordinary_exit_but_drops_at_ending() {
    for (object, counter, value) in [
        ("oGoldIdol", "idols", 5000.),
        ("oCrystalSkull", "skulls", 15000.),
        ("oDamsel", "damsels", 0.),
    ] {
        let (mut ordinary, id) = walk_carried_item_to_portal(object, "oExit");
        assert_eq!(ordinary.state, RunState::Playing);
        assert_eq!(ordinary.player.held, None);
        assert_eq!(ordinary.data[counter], 1., "ordinary exit: {object}");
        assert_eq!(
            ordinary.player.money as f64 + ordinary.data.get("collect").copied().unwrap_or(0.),
            value
        );
        if object == "oDamsel" {
            assert_eq!(ordinary.world.entity(id).unwrap().state, 4);
            assert_eq!(ordinary.data["pending_damsel_kisses"], 1.);
        } else {
            assert!(ordinary.world.entity(id).is_none());
        }
        ordinary.data.insert("thiefLevel".into(), 1.);
        ordinary.flags.insert("wanted".into());
        ordinary.step(&InputFrame {
            up: true,
            ..Default::default()
        });
        assert_eq!(ordinary.state, RunState::Ending);
        assert_eq!(ordinary.data["thiefLevel"], 0.);
        assert!(!ordinary.flags.contains("wanted"));
        assert_eq!(ordinary.data["next_level"], 2.);
        assert_eq!(
            ordinary.player.money as f64 + ordinary.data.get("collect").copied().unwrap_or(0.),
            value
        );

        let (mut ending, id) = walk_carried_item_to_portal(object, "oXEnd");
        // Merely touching the ending door is not an ordinary rescue or
        // treasure deposit, even though both portals share an exit sprite.
        assert_eq!(ending.state, RunState::Playing);
        assert_eq!(ending.player.held, Some(id));
        assert!(ending.world.entity(id).unwrap().held);
        assert_eq!(ending.data.get(counter).copied().unwrap_or(0.), 0.);
        assert_eq!(ending.data.get("collect").copied().unwrap_or(0.), 0.);
        assert_eq!(ending.player.money, 0);

        ending.data.insert("thiefLevel".into(), 1.);
        ending.flags.insert("wanted".into());
        ending.step(&InputFrame {
            up: true,
            ..Default::default()
        });
        assert_eq!(ending.state, RunState::Ending);
        assert_eq!(ending.player.held, None);
        let dropped = ending.world.entity(id).expect("heavy item is dropped");
        assert!(!dropped.held);
        if object == "oDamsel" {
            assert_ne!(dropped.state, 4);
            assert!(!ending.data.contains_key("pending_damsel_kisses"));
        }
        assert_eq!(ending.data.get(counter).copied().unwrap_or(0.), 0.);
        assert_eq!(ending.data.get("collect").copied().unwrap_or(0.), 0.);
        assert_eq!(ending.player.money, 0);
        assert!(!ending.flags.iter().any(|f| f.starts_with("carry:")));
        assert_eq!(ending.data["thiefLevel"], 1.);
        assert!(ending.flags.contains("wanted"));
        assert!(!ending.data.contains_key("next_level"));
    }
}

#[test]
fn natural_monkey_grab_is_released_by_ordinary_exit_but_not_ending_portal() {
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        for portal in ["oExit", "oXEnd"] {
            let mut level = crate::level::Level::default();
            level.starting_bombs = 0;
            level.starting_ropes = 0;
            level.set_tile(6, 7, '@').unwrap();
            for x in 0..crate::level::LEVEL_WIDTH {
                level.set_tile(x, 8, '1').unwrap();
            }
            let mut game = Game::shell(31, rules);
            game.load_custom(&level, "monkey-exit", "");
            game.spawn(portal, Vec2::new(128., 128.));
            for _ in 0..8 {
                game.step(&InputFrame::default());
            }
            assert!(game.player.grounded);
            game.spawn(
                "oGoldBar",
                Vec2::new(game.player.pos.x, game.player.pos.y + 4.),
            );
            for _ in 0..60 {
                if game.player.money == 500 {
                    break;
                }
                game.step(&InputFrame::default());
            }
            assert_eq!(game.player.money, 500, "real treasure pickup/count-up");
            let monkey = game.spawn(
                "oMonkey",
                Vec2::new(game.player.pos.x - 8., game.player.pos.y - 8.),
            );
            game.step(&InputFrame::default());
            assert_eq!(
                game.world.entity(monkey).unwrap().state,
                7,
                "actual automatic collision must acquire GRAB"
            );
            // Wait using real source counters, without forcing a state or
            // timer, so the old GRAB would steal during the live exit.
            for _ in 0..80 {
                if game.world.entity(monkey).unwrap().timer <= 24 {
                    break;
                }
                game.step(&InputFrame::default());
            }
            assert_eq!(game.world.entity(monkey).unwrap().state, 7);
            let mut expected_rng = game.rng.clone();
            let mut entered = false;
            for _ in 0..20 {
                expected_rng = game.rng.clone();
                if portal == "oExit" {
                    expected_rng.range(2);
                    expected_rng.range(2);
                }
                game.step(&InputFrame {
                    right: true,
                    up: true,
                    ..Default::default()
                });
                if game.ending.is_some() {
                    entered = true;
                    break;
                }
            }
            assert!(entered, "actual Right+Up must enter {portal}");
            assert_eq!(
                serde_json::to_value(&game.rng).unwrap(),
                serde_json::to_value(expected_rng).unwrap(),
                "ordinary exit consumes exactly two source release draws"
            );
            let actor = game.world.entity(monkey).unwrap();
            if portal == "oExit" {
                assert_ne!(actor.state, 7);
                assert_eq!(actor.value("vine_counter"), 19.);
                assert_eq!(actor.value("grab_counter"), 59.);
                let mut entered_transition = false;
                for _ in 0..40 {
                    if game.ending.as_ref().unwrap().stage == crate::ending::EndingStage::Transition
                    {
                        entered_transition = true;
                        break;
                    }
                    game.step(&InputFrame::default());
                    assert_eq!(
                        game.player.money, 500,
                        "released monkey must not steal during the live exit"
                    );
                }
                assert!(entered_transition);
            } else {
                assert_eq!(
                    actor.state, 7,
                    "source XEnd start-portal branch does not release monkeys"
                );
                assert_eq!(actor.value("grab_counter"), 0.);
            }
        }
    }
}

#[test]
fn natural_exit_destroys_carried_instance_and_recreates_only_its_source_type() {
    for object in ["oRock", "oBow", "oShotgun"] {
        let (mut g, old_id) = walk_carried_item_to_portal(object, "oExit");
        g.data.insert("arrows".into(), 9.);
        let old = g.world.entity_mut(old_id).unwrap();
        old.data.insert("local_state_probe".into(), 31.);
        old.data.insert("cost".into(), 6000.);
        old.data.insert("new".into(), 1.);
        old.timer = 23;
        g.step(&InputFrame {
            up: true,
            ..Default::default()
        });
        assert_eq!(g.state, RunState::Ending);
        assert_eq!(g.player.held, None);
        assert!(
            g.world.entity(old_id).is_none(),
            "old carried {object} is destroyed on Up"
        );
        assert!(g.flags.contains(&format!("carry:{object}")));
        // The public room continuation adapter implements scrHoldItem's
        // creation boundary; its source globals survive the room change.
        let mut without_carry = g.clone();
        without_carry
            .flags
            .retain(|flag| !flag.starts_with("carry:"));
        without_carry.next_level();
        g.next_level();
        assert_eq!(
            serde_json::to_value(&g.rng).unwrap(),
            serde_json::to_value(&without_carry.rng).unwrap(),
            "source {object} recreation has no Create randomness"
        );
        let item = g.world.entity(g.player.held.unwrap()).unwrap();
        assert_eq!(item.object, object);
        assert!(item.held);
        assert!(item.alive);
        assert!(!item.data.contains_key("local_state_probe"));
        assert_eq!(item.timer, 0);
        assert_eq!(item.value("cost"), 0.);
        assert_eq!(item.value("new"), 0.);
        assert_eq!(item.value("items_initialized"), 1.);
        assert_eq!(g.data["arrows"], 9., "Bow ammunition is a source global");
    }
}

#[test]
fn actual_step_multiple_rescues_create_one_transition_kiss() {
    let (mut g, _) = carried_exit("oDamsel");
    g.step(&InputFrame::default());
    let id = g.world.spawn("oDamsel", g.player.pos);
    g.world.entity_mut(id).unwrap().held = true;
    g.player.held = Some(id);
    g.step(&InputFrame {
        up: true,
        ..Default::default()
    });
    assert_eq!(g.state, RunState::Ending);
    assert_eq!(g.data["damsels"], 2.);
    assert_eq!(g.data["pending_damsel_kisses"], 2.);
    g.next_level();
    assert_eq!(g.player.health, 5.0);
    assert!(!g.data.contains_key("pending_damsel_kisses"));
}

#[test]
fn actual_step_ankh_relocates_curse_and_clears_fall_history() {
    let mut g = Game::shell(8, RulesPreset::Classic);
    g.world.entrance = Vec2::new(88., 56.);
    for x in 0..g.world.width {
        g.world.set_tile(x, 4, "oTemple");
    }
    g.player.pos = Vec2::new(240., 56.);
    g.player.previous_pos = g.player.pos;
    g.player.health = 0.0;
    g.player.equipment.insert("Ankh".into());
    g.player.data.insert("fall_timer".into(), 80.);
    g.player.data.insert("fall_ticks".into(), 80.);
    let ball = g.world.spawn("oBall", Vec2::new(240., 40.));
    let chain = g.world.spawn("oChain", Vec2::new(248., 48.));
    g.step(&InputFrame::default());
    assert_eq!(g.state, RunState::Playing);
    assert_eq!(g.player.health, 4.0);
    assert_eq!(g.player.pos, g.world.entrance);
    assert_eq!(g.player.data["blink"], 59.);
    assert_eq!(g.player.data["fall_timer"], 0.);
    assert_eq!(g.player.data["fall_ticks"], 0.);
    for id in [ball, chain] {
        let curse = g.world.entity(id).unwrap();
        assert_eq!(curse.pos, g.player.pos);
        assert_eq!(curse.previous_pos, curse.pos);
    }
    for _ in 0..8 {
        g.step(&InputFrame::default());
    }
    assert_eq!(
        g.player.health, 4.0,
        "old fall must not hurt the revived player"
    );
    assert!(
        (g.player.pos.x - 88.).abs() < 8.,
        "old ball must not pull player away"
    );
}
#[test]
fn ankh_uses_current_entrance_array_after_real_membership_rebuild() {
    let mut g = Game::shell(7, RulesPreset::Classic);
    g.world = crate::World::new(80, 40, Area::Mines, 1);
    g.world.name = "fixture".into();
    g.player.pos = Vec2::new(40., 72.);
    g.player.previous_pos = g.player.pos;
    for x in 0..80 {
        g.world.set_tile(x, 5, "oBrick");
    }
    let first = g.spawn("oEntrance", Vec2::new(24., 48.));
    let current = g.spawn("oEntrance", Vec2::new(240., 48.));
    g.world
        .entity_mut(first)
        .unwrap()
        .data
        .insert("depth".into(), 0.);
    g.world
        .entity_mut(current)
        .unwrap()
        .data
        .insert("depth".into(), 100.);
    g.spawn("oPoof", Vec2::new(600., 64.));
    g.step(&InputFrame::default());
    crate::dispatcher::activate_object(&mut g, "oPoof");
    assert_eq!(
        crate::dispatcher::descendant_instances(&g, "oEntrance")[0],
        crate::dispatcher::Instance::Entity(current)
    );
    // Controlled fatal state isolates the source's current-array lookup;
    // the preceding depth sort and activation are actual engine phases.
    g.player.health = 0.0;
    g.player.equipment.insert("Ankh".into());
    g.step(&InputFrame::default());
    assert_eq!(g.player.health, 4.0);
    assert_eq!(g.player.pos, Vec2::new(248., 56.));
    assert!(!g.player.has("Ankh"));
}

#[test]
fn actual_step_fatal_explosion_ankh_preserves_stun_and_sets_blink() {
    let mut g = Game::shell(5, RulesPreset::Classic);
    g.world.entrance = Vec2::new(88., 56.);
    g.player.pos = Vec2::new(240., 120.);
    g.player.previous_pos = g.player.pos;
    g.player.health = 1.0;
    g.player.equipment.insert("Ankh".into());
    g.world.spawn("oExplosion", g.player.pos);
    g.step(&InputFrame::default());
    assert_eq!(g.state, RunState::Playing);
    assert_eq!(g.player.health, 4.0);
    assert_eq!(g.player.pos, g.world.entrance);
    assert_eq!(g.player.invincible, 59);
    assert_eq!(g.player.data["blink"], 59.);
    assert_eq!(
        g.player.stun, 100,
        "Ankh must preserve the explosion's independent stun"
    );
    assert!(g.player.is_stunned());
    assert_eq!(
        g.player.state,
        PlayerState::Falling,
        "revival preserves the pre-existing movement controller rather than overwriting it"
    );
}

fn pickup_free_ankh() -> Game {
    let mut g = Game::new(42, RulesPreset::Classic);
    let ankh = g
        .world
        .spawn("oAnkh", Vec2::new(g.player.pos.x, g.player.pos.y + 4.));
    crate::items::init_entity(g.world.entity_mut(ankh).unwrap());
    let item = g.world.entity_mut(ankh).unwrap();
    item.data.insert("cost".into(), 0.);
    item.data.insert("forSale".into(), 0.);
    g.step(&InputFrame {
        down: true,
        attack_pressed: true,
        ..Default::default()
    });
    assert!(g.player.has("Ankh"));
    g
}

#[test]
fn controlled_intro_explosion_ankh_restores_active_and_stun_recovery() {
    let mut g = pickup_free_ankh();
    while g.world.level < 16 {
        g.next_level();
    }
    assert_eq!(g.player.health, 4.0);
    assert_eq!(g.player.data["active"], 0.);
    // Controlled hazard during the real generated intro, not a claim that
    // an explosion naturally occurs on arrival. The final blast frame
    // avoids repeated damage after revival and retains the real hurt path.
    let blast = g.world.spawn("oExplosion", g.player.pos);
    crate::items::init_entity(g.world.entity_mut(blast).unwrap());
    // Explosion lifetime is its source Animation End, not timer.
    g.world.entity_mut(blast).unwrap().animation = 9.6;
    g.step(&InputFrame::default());
    assert_eq!(g.state, RunState::Playing);
    assert_eq!(g.player.health, 4.0);
    assert!(!g.player.has("Ankh"));
    assert_eq!(g.player.data["active"], 1.);
    assert_eq!(g.player.stun, 100);
    assert_eq!(g.player.data["blink"], 59.);
    for _ in 0..200 {
        g.step(&InputFrame::default());
    }
    assert!(
        g.level_tick < 439,
        "intro alarm must not release the player"
    );
    assert_eq!(g.state, RunState::Playing);
    assert_eq!(g.player.health, 4.0);
    assert_eq!(g.player.data["active"], 1.);
    assert_eq!(g.player.stun, 0);
    assert!(!g.player.is_stunned());
}

#[test]
fn natural_ankh_pickup_then_exit_lava_revives_without_cancelling_pending_exit() {
    for character in [
        crate::characters::Character::Explorer,
        crate::characters::Character::Damsel,
        crate::characters::Character::TunnelMan,
    ] {
        let mut level = crate::level::Level::default();
        level.set_tile(6, 7, '@').unwrap();
        level.set_tile(7, 7, 'X').unwrap();
        for x in 0..40 {
            level.set_tile(x, 8, '1').unwrap();
        }
        let mut g = Game::shell(11, RulesPreset::Classic);
        g.load_custom(&level, "exit-ankh", "");
        crate::characters::apply(&mut g, character);
        for _ in 0..8 {
            g.step(&InputFrame::default());
        }
        let ankh = g
            .world
            .spawn("oAnkh", Vec2::new(g.player.pos.x, g.player.pos.y + 4.));
        crate::items::init_entity(g.world.entity_mut(ankh).unwrap());
        let item = g.world.entity_mut(ankh).unwrap();
        item.data.insert("cost".into(), 0.);
        item.data.insert("forSale".into(), 0.);
        g.step(&InputFrame {
            down: true,
            attack: true,
            attack_pressed: true,
            ..Default::default()
        });
        assert!(g.player.has("Ankh"));
        for _ in 0..30 {
            g.step(&InputFrame {
                right: true,
                up: true,
                ..Default::default()
            });
            if g.player.is_exiting() {
                break;
            }
        }
        assert_eq!(g.state, RunState::Ending);
        assert!(g.player.is_exiting());
        let sprite = g.player.sprite.clone();
        let phase = g.player.animation;
        // A controlled arriving lava tile tests the real hazard branch;
        // the pickup, walk and exit interaction use normal controllers.
        let lava = g
            .world
            .spawn("oLava", Vec2::new(g.player.pos.x - 8., g.player.pos.y - 8.));
        let age = g.world.entity(lava).unwrap().age;
        g.step(&InputFrame::default());
        assert_eq!(g.state, RunState::Ending, "{character:?}");
        assert_eq!(g.player.health, 4.0);
        assert!(!g.player.has("Ankh"));
        assert_eq!(g.player.data["active"], 1.);
        assert_eq!(g.player.data["blink"], 59.);
        assert_eq!(g.player.invincible, 59);
        assert_eq!(g.player.pos, g.world.entrance);
        assert_eq!(g.player.sprite, sprite);
        assert_eq!(g.player.animation, phase + 0.5);
        assert_eq!(
            g.ending.as_ref().unwrap().stage,
            crate::ending::EndingStage::Exit
        );
        assert!(
            g.events.contains(&GameEvent::Damage { amount: 99 }),
            "lava remains harmful"
        );
        assert!(!g.events.contains(&GameEvent::Died));
        assert_eq!(g.world.entity(lava).unwrap().age, age + 1);
        for _ in 0..40 {
            g.step(&InputFrame {
                right: true,
                jump: true,
                jump_pressed: true,
                ..Default::default()
            });
            if g.ending.as_ref().unwrap().stage != crate::ending::EndingStage::Exit {
                break;
            }
            assert_eq!(
                g.player.pos, g.world.entrance,
                "source exit sprite still excludes character movement"
            );
            assert_eq!(g.player.sprite, sprite);
            assert_eq!(g.player.health, 4.0);
        }
        assert_eq!(
            g.ending.as_ref().unwrap().stage,
            crate::ending::EndingStage::Transition
        );
        assert_eq!(g.player.health, 4.0);
        assert!(!g.player.has("Ankh"));
    }
}

#[test]
fn controlled_challenge_entry_ankh_revives_only_in_source_challenge_rooms() {
    use crate::hub::HubKind;
    for kind in [
        HubKind::Sun,
        HubKind::Moon,
        HubKind::Stars,
        HubKind::Title,
        HubKind::Scores,
    ] {
        let mut g = pickup_free_ankh();
        // The public room-loading API supplies a controlled carried-Ankh
        // entry. This does not claim that normal menu navigation carries
        // campaign equipment into a challenge in the original game.
        g.load_hub(kind);
        assert!(g.player.has("Ankh"));
        let room = g.world.name.clone();
        let time = g.data.get("time").copied();
        let blast = g.world.spawn("oExplosion", g.player.pos);
        crate::items::init_entity(g.world.entity_mut(blast).unwrap());
        // Explosion lifetime is its source Animation End, not timer.
        g.world.entity_mut(blast).unwrap().animation = 9.6;
        g.step(&InputFrame::default());
        if kind.challenge() {
            assert_eq!(g.state, RunState::Playing, "{kind:?}");
            assert_eq!(g.player.health, 4.0);
            assert!(!g.player.has("Ankh"));
            assert_eq!(g.player.pos, g.world.entrance);
            assert_eq!(g.player.invincible, 59);
            assert_eq!(g.player.data["blink"], 59.);
            assert_eq!(
                g.events
                    .iter()
                    .filter(|event| matches!(event, GameEvent::Sound { name, .. } if name == "sndTeleport"))
                    .count(),
                1
            );
            for frame in 1..=12 {
                g.step(&InputFrame::default());
                if kind == HubKind::Sun {
                    // Sun's interior entrance floor is destructible. The
                    // unchanged late blast removes it; revival preserves
                    // stun, so the same neutral tape reaches contained Lava
                    // on frame 9. Source Lava damage ignores invincibility.
                    if frame < 9 {
                        assert_eq!(g.state, RunState::Playing);
                        assert_eq!(g.player.health, 4.0);
                    } else {
                        assert_eq!(g.state, RunState::Dead);
                    }
                    if frame == 9 {
                        assert!(g.player.invincible > 0);
                        assert!(g.events.contains(&GameEvent::Damage { amount: 99 }));
                        assert!(g.events.contains(&GameEvent::Died));
                        assert_eq!(g.player.health, 0.0);
                    }
                }
            }
            if kind == HubKind::Sun {
                assert_eq!(g.state, RunState::Dead);
            } else {
                assert_eq!(g.state, RunState::Playing);
                assert_eq!(g.player.health, 4.0);
            }
            assert!(!g.player.has("Ankh"));
        } else {
            assert_eq!(g.state, RunState::Playing, "{kind:?}");
            assert!(g.player.has("Ankh"));
            g.step(&InputFrame::default());
            assert_eq!(g.player.health, 4.0);
            assert!(g.player.has("Ankh"));
        }
        assert_eq!(g.world.name, room);
        assert_eq!(g.world.level, 0);
        assert_eq!(g.data.get("time").copied(), time);
        assert!(!g.data.contains_key("next_level"));
        assert!(!g.data.contains_key("progression_initialized"));
    }
}

#[test]
fn actual_step_ankh_uses_first_entrance_even_when_linked_spawn_and_activation_differ() {
    let mut g = Game::shell(7, RulesPreset::Classic);
    g.world = crate::model::World::new(80, 20, Area::Mines, 1);
    g.world.spawn("oEntrance", Vec2::new(24., 48.));
    g.world.spawn("oEntrance", Vec2::new(700., 48.));
    g.world.entrance = Vec2::new(708., 56.);
    g.flags.insert("custom_level".into());
    g.player.pos = g.world.entrance;
    g.player.previous_pos = g.player.pos;
    g.player.health = 0.0;
    g.player.equipment.insert("Ankh".into());
    g.update_camera();
    assert!(g.camera.x > 400.);
    g.step(&InputFrame::default());
    assert_eq!(g.state, RunState::Playing);
    assert_eq!(g.player.pos, Vec2::new(32., 56.));
}

#[test]
fn healed_latched_dead_player_cannot_activate_level_exit() {
    let (mut g, _) = carried_exit("oRock");
    g.player.health = 1.0;
    g.player.state = PlayerState::Dead;
    g.state = RunState::Dead;
    g.step(&InputFrame {
        up: true,
        ..Default::default()
    });
    assert_eq!(g.state, RunState::Dead);
    assert!(!g.events.contains(&GameEvent::LevelComplete));
}
#[test]
fn ankh_moai_getter_keeps_current_family_order_and_pending_birth_visibility() {
    for preset in [RulesPreset::Classic, RulesPreset::Assisted] {
        let mut g = Game::shell(7, preset);
        let a = g.world.spawn("oMoai", Vec2::new(64., 64.));
        let b = g.world.spawn("oMoai", Vec2::new(192., 64.));
        let c = g.world.spawn("oMoai", Vec2::new(320., 64.));
        crate::dispatcher::register_instances(&mut g);
        // A bounded current-family getter fixture: C,A,B in native array,
        // C,B,A in independent storage, then retirement of C.
        g.dispatcher.registration_order = vec![
            crate::dispatcher::Instance::Entity(c),
            crate::dispatcher::Instance::Entity(a),
            crate::dispatcher::Instance::Entity(b),
        ];
        g.world.entities.sort_by_key(|e| {
            if e.id == c {
                0
            } else if e.id == b {
                1
            } else {
                2
            }
        });
        g.world.entity_mut(c).unwrap().alive = false;
        let before = g.dispatcher.registration_order.clone();
        assert_eq!(moai_revival_anchor(&g), Some(Vec2::new(88., 88.)));
        g.world.entity_mut(a).unwrap().engine_active = false;
        assert_eq!(moai_revival_anchor(&g), Some(Vec2::new(216., 88.)));
        g.world.entity_mut(b).unwrap().engine_active = false;
        assert_eq!(moai_revival_anchor(&g), None);
        let pending = g.world.spawn("oMoai", Vec2::new(448., 64.));
        assert!(!before.contains(&crate::dispatcher::Instance::Entity(pending)));
        assert_eq!(moai_revival_anchor(&g), Some(Vec2::new(472., 88.)));
        assert_eq!(g.dispatcher.registration_order, before);
        let mut after_revival = before.clone();
        after_revival.push(crate::dispatcher::Instance::Entity(pending));
        g.player.health = 0.0;
        g.player.equipment.insert("Ankh".into());
        revive(&mut g);
        assert_eq!(g.player.health, 4.0);
        assert_eq!(g.player.pos, Vec2::new(472., 88.));
        assert!(!g.player.has("Ankh"));
        assert_eq!(g.dispatcher.registration_order, after_revival);
    }
}

#[test]
fn idol_exit_redemption_births_source_collection_effect_before_retirement() {
    for preset in [RulesPreset::Classic, RulesPreset::Assisted] {
        for action in [ExitAction::TouchDeposit, ExitAction::LeaveRoom] {
            for object in ["oGoldIdol", "oCrystalSkull"] {
                let mut g = Game::shell(3, preset);
                g.world.area = Area::Jungle;
                g.data.insert("levelType".into(), 1.);
                g.world.level = 5;
                g.player.pos = Vec2::new(100.25, 120.5);
                let id = g.spawn(object, Vec2::new(110.25, 108.5));
                let idol = g.world.entity_mut(id).unwrap();
                idol.data.insert("value".into(), 5000.);
                idol.held = true;
                g.player.held = Some(id);
                let first = g
                    .world
                    .entities
                    .iter()
                    .map(|e| e.creation_serial)
                    .max()
                    .unwrap();
                redeem_held_idol(&mut g, id, action);
                let effects: Vec<_> = g
                    .world
                    .entities
                    .iter()
                    .filter(|e| e.alive && e.object == "oBigCollect")
                    .collect();
                assert_eq!(effects.len(), 1);
                assert_eq!(effects[0].pos, Vec2::new(100.25, 112.5));
                assert!(effects[0].creation_serial > first);
                assert_eq!(effects[0].alarms[0], 30);
                assert!(g.world.entity(id).is_none());
                assert!(g.player.held.is_none());
                assert_eq!(g.data["idolsConverted"], 1.);
                if action == ExitAction::LeaveRoom {
                    assert_eq!(g.player.money, 10000);
                } else {
                    assert_eq!(g.data["collect"], 10000.);
                    assert_eq!(g.data["collectCounter"], 20.);
                }
                assert_eq!(
                    g.data[if object == "oCrystalSkull" {
                        "skulls"
                    } else {
                        "idols"
                    }],
                    1.
                );
            }
        }
    }
}
