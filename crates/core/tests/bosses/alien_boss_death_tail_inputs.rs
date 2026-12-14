//! Literal AlienBoss death-entry depth and independent post-death counter tail.
//! Requires the separately accepted constructor and cached-distance fixes.
//! Same ordinary Boulder/Right9 producer; no post-start actor or RNG writes.
use super::alien_boulder_encounter::*;
use spelunky_core::{CollisionPrecision, Game, InputFrame, RulesPreset, Vec2};

fn effective_depth(game: &Game, id: u64) -> f64 {
    let actor = game.world.entity(id).unwrap();
    actor
        .data
        .get("depth")
        .copied()
        .unwrap_or_else(|| f64::from(spelunky_core::catalog::object(&actor.object).unwrap().depth))
}

fn ordinary_crush(rules: RulesPreset) -> (Game, u64) {
    let (mut game, boss, boulder, birth_vx) = room(rules, true);
    assert_eq!(birth_vx, 2.5, "SEPARATELY_QUALIFIED_CONSTRUCTOR_DEPENDENCY");
    assert_eq!(effective_depth(&game, boss), 60.0);
    approach_first_boss_step(&mut game, boss, boulder, birth_vx);
    game.step(&frame!(right));
    assert_eq!(game.engine_time(), 10);
    assert_eq!(game.player.pos, Vec2::new(228.0, 152.0));
    assert_eq!(game.player.health, 4.0);
    assert_eq!(game.player.stun, 0);
    assert_eq!(game.player.invincible, 0);
    let block = game.world.entity(boulder.unwrap()).unwrap();
    assert_eq!(block.pos, Vec2::new(352.0, 140.0));
    assert_eq!(block.vel.x, 0.0);
    assert_eq!(block.value("bounced"), 0.0);
    assert!(block.mask_contains(Vec2::new(360.0, 136.0), CollisionPrecision::BoundingBox));
    let actor = game.world.entity(boss).unwrap();
    assert_eq!(actor.health, 0, "ACTUAL_ORDINARY_BOULDER_CRUSH");
    assert_eq!(actor.state, 99);
    assert_eq!(actor.sprite, "sAlienBossDie");
    assert_eq!(actor.pos, Vec2::new(354.0, 126.0));
    assert_eq!(actor.vel.x, 2.4);
    assert_eq!(game.data.get("alienbosses"), Some(&1.0));
    assert_eq!(game.data.get("kills"), Some(&1.0));
    (game, boss)
}

#[test]
fn ordinary_boulder_crush_sets_alien_boss_death_depth_before_draw() {
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        let (game, boss) = ordinary_crush(rules);
        assert_eq!(
            effective_depth(&game, boss),
            101.0,
            "SOURCE_ALIEN_BOSS_DEATH_DEPTH_101"
        );
        assert_eq!(
            game.world.entity(boss).unwrap().data.get("depth"),
            Some(&101.0)
        );
        // Scene consumes this same dynamic depth before its larger-first sort.
        // Draw is frozen before Animation; the presented corpse retains it.
        let drawn = game.presentation().world.entity(boss).unwrap();
        assert_eq!(drawn.data.get("depth"), Some(&101.0));
    }
}

#[test]
fn ordinary_boulder_crush_continues_alien_boss_recovery_counter_while_dead() {
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        let (mut game, boss) = ordinary_crush(rules);
        let actor = game.world.entity(boss).unwrap();
        assert_eq!(
            actor.value("psychic_recover"),
            99.0,
            "SOURCE_ALIEN_BOSS_DEAD_COUNTER_CONTINUES"
        );
        // Previous Right Draw supplies signed -1. At this source Step, Player
        // Running aggregate ends at235, and moved Boss Die starts at355.
        assert_eq!(game.player.sprite, "sRunLeft");
        assert_eq!(game.player.data.get("image_xscale"), Some(&-1.0));
        assert_eq!(
            actor.value("dist"),
            120.0,
            "source scratch distance is computed after movement"
        );
        assert!(
            !game
                .world
                .entities
                .iter()
                .any(|e| matches!(e.object.as_str(), "oPsychicCreate" | "oPsychicWave"))
        );
        assert!(actor.pos.x < game.camera.x + 320.0);
        game.step(&InputFrame::default());
        let actor = game.world.entity(boss).unwrap();
        assert_eq!(actor.health, 0);
        assert_eq!(actor.state, 99);
        assert_eq!(actor.value("psychic_recover"), 98.0);
        assert_eq!(effective_depth(&game, boss), 101.0);
        assert_eq!(game.player.health, 4.0);
        assert_eq!(game.data.get("alienbosses"), Some(&1.0));
        assert_eq!(game.data.get("kills"), Some(&1.0));
        assert!(
            !game
                .world
                .entities
                .iter()
                .any(|e| matches!(e.object.as_str(), "oPsychicCreate" | "oPsychicWave"))
        );
    }
}

#[test]
fn ordinary_healthy_alien_boss_retains_live_depth_and_positive_recovery_timing() {
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        let (mut game, boss, boulder, birth_vx) = room(rules, false);
        assert_eq!(birth_vx, 2.5, "SEPARATELY_QUALIFIED_CONSTRUCTOR_DEPENDENCY");
        approach_first_boss_step(&mut game, boss, boulder, birth_vx);
        game.step(&frame!(right));
        let actor = game.world.entity(boss).unwrap();
        assert_eq!(actor.health, 10);
        assert_eq!(actor.state, 0);
        assert_eq!(actor.pos, Vec2::new(352.0, 128.0));
        assert_eq!(actor.vel, Vec2::default());
        assert_eq!(actor.sprite, "sAlienBoss");
        assert_eq!(actor.value("psychic_recover"), 99.0);
        assert_eq!(effective_depth(&game, boss), 60.0);
        assert_eq!(game.data.get("alienbosses").copied().unwrap_or(0.0), 0.0);
        assert!(
            !game
                .world
                .entities
                .iter()
                .any(|e| matches!(e.object.as_str(), "oPsychicCreate" | "oPsychicWave"))
        );
        game.step(&InputFrame::default());
        assert_eq!(
            game.world.entity(boss).unwrap().value("psychic_recover"),
            98.0
        );
        assert_eq!(effective_depth(&game, boss), 60.0);
        assert_eq!(game.player.health, 4.0);
    }
}
