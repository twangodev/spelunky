//! Source oAlienBoss Create xVel=2.5, exposed by a real falling Boulder before
//! the Boss's first own Step. Initial authored coordinates/default actor births
//! only; all subsequent motion, crushing and death follow ordinary Right input.
use super::alien_boulder_encounter::*;
use spelunky_core::{CollisionPrecision, RulesPreset, Vec2};

#[test]
fn default_alien_boss_incoming_velocity_survives_ordinary_boulder_crush_before_first_own_step() {
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        let (mut game, boss, boulder, birth_vx) = room(rules, true);
        approach_first_boss_step(&mut game, boss, boulder, birth_vx);
        game.step(&frame!(right));
        assert_eq!(game.engine_time(), 10);
        assert_eq!(game.player.pos, Vec2::new(228.0, 152.0));
        assert_eq!(game.player.health, 4.0);
        let block = game.world.entity(boulder.unwrap()).unwrap();
        assert_eq!(block.pos, Vec2::new(352.0, 140.0));
        assert_eq!(block.vel.x, 0.0);
        assert_eq!(block.value("bounced"), 0.0);
        assert!(
            block.mask_contains(Vec2::new(360.0, 136.0), CollisionPrecision::BoundingBox),
            "the actual earlier Boulder movement still covers the source crush point"
        );
        let actor = game.world.entity(boss).unwrap();
        assert_eq!(
            actor.health, 0,
            "ordinary Solid crushing is the death producer"
        );
        assert_eq!(
            actor.state, 99,
            "crushing enters DEAD before the source IDLE velocity clear"
        );
        assert_eq!(actor.sprite, "sAlienBossDie");
        assert_eq!(game.data.get("alienbosses"), Some(&1.0));
        assert_eq!(game.data.get("kills"), Some(&1.0));
        assert_eq!(
            actor.pos,
            Vec2::new(354.0, 126.0),
            "SOURCE_ALIEN_BOSS_CREATE_INCOMING_VELOCITY_SURVIVES_FIRST_CRUSH"
        );
        assert_eq!(
            actor.vel.x, 2.4,
            "source incoming2.5 is damped before moveTo, rather than cleared as IDLE"
        );
        assert_eq!(birth_vx, 2.5);
    }
}

#[test]
fn default_alien_boss_idle_clears_initial_velocity_without_the_falling_boulder() {
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        let (mut game, boss, boulder, birth_vx) = room(rules, false);
        approach_first_boss_step(&mut game, boss, boulder, birth_vx);
        game.step(&frame!(right));
        let actor = game.world.entity(boss).unwrap();
        assert_eq!(actor.health, 10);
        assert_eq!(actor.state, 0);
        assert_eq!(actor.pos, Vec2::new(352.0, 128.0));
        assert_eq!(
            actor.vel,
            Vec2::default(),
            "healthy source IDLE clears the incoming velocity before moveTo"
        );
        assert_eq!(actor.value("psychic_recover"), 99.0);
        assert_eq!(game.data.get("alienbosses").copied().unwrap_or(0.0), 0.0);
        assert_eq!(game.data.get("kills").copied().unwrap_or(0.0), 0.0);
        assert!(
            !game
                .world
                .entities
                .iter()
                .any(|e| matches!(e.object.as_str(), "oPsychicCreate" | "oPsychicWave"))
        );
    }
}
