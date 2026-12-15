//! Source AlienBoss floor clearing excludes actual STUNNED knockback.
//! Authored default births; real TombLord -> Fly collision, then neutral inputs.
use super::alien_fly_encounter::*;
use spelunky_core::{InputFrame, RulesPreset, Vec2};

#[test]
fn ordinary_tomb_fly_knockback_leaves_the_floor_while_alien_boss_is_stunned() {
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        let (mut game, boss) = ordinary_fly_hit(rules, Ceiling::Open);
        let before = game.world.entity(boss).unwrap().clone();
        assert!(before.pos.x > game.camera.x - 36.0 && before.pos.x < game.camera.x + 320.0);
        assert!(before.pos.y > game.camera.y - 36.0 && before.pos.y < game.camera.y + 240.0);
        let next_clock = game.engine_time() + 1;
        let source_vx = before.vel.x - 0.1;
        let source_vy = (before.vel.y + 0.6).min(10.0);
        let expected = Vec2::new(
            before.pos.x + source_displacement(source_vx, next_clock),
            before.pos.y + source_displacement(source_vy, next_clock),
        );
        assert_eq!(expected.x, 125.0);
        assert!(expected.y == 124.0 || expected.y == 125.0);
        game.step(&InputFrame::default());
        assert_eq!(game.engine_time(), next_clock);
        let actor = game.world.entity(boss).unwrap();
        assert_eq!((actor.health, actor.state), (8, 98));
        assert_eq!(actor.vel.x, source_vx);
        assert_eq!(
            actor.vel.y, source_vy,
            "SOURCE_ALIEN_BOSS_STUNNED_BOTTOM_DOES_NOT_ZERO_UPWARD_KNOCKBACK"
        );
        assert!(actor.vel.y < 0.0);
        assert!(actor.pos.y < before.pos.y);
        // Supplemental stored-f64/source-clock integer displacement oracle.
        assert_eq!(actor.pos, expected);
        assert_eq!(game.player.health, 4.0);
        assert_eq!(
            actor.value("psychic_recover"),
            before.value("psychic_recover") - 1.0
        );
    }
}

#[test]
fn ordinary_healthy_alien_boss_still_settles_on_the_floor_without_a_fly() {
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        let (mut game, boss, tomb) = room(rules, false, Ceiling::Open);
        assert!(tomb.is_none());
        for tick in 1..=28 {
            game.step(&InputFrame::default());
            let actor = game.world.entity(boss).unwrap();
            assert_eq!((actor.health, actor.state), (10, 0));
            assert_eq!(actor.pos, Vec2::new(120.0, 128.0));
            assert_eq!(actor.vel, Vec2::default());
            assert_eq!(actor.sprite, "sAlienBoss");
            assert_eq!(actor.value("psychic_recover"), 100.0 - f64::from(tick));
            assert_eq!(game.player.health, 4.0);
            assert!(!game.world.entities.iter().any(|e| matches!(
                e.object.as_str(),
                "oFly" | "oPsychicCreate" | "oPsychicWave"
            )));
        }
    }
}
