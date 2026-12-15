//! Source-default King and ordinary Pistol pickup/fire. Initial ThinIce only;
//! no receiver or RNG writes after the first Game.step. Independent death-prefix
//! oracle protects the existing blood/bone/loot sequence before the final yell.
use super::king_arena::*;
use spelunky_core::{GameEvent, InputFrame, Rng, RulesPreset, Vec2, catalog};

fn death_prefix(rng: &mut Rng) {
    rand(rng, 5);
    rand(rng, 5);
    for _ in 0..3 {
        launch(rng);
    }
    for _ in 0..4 {
        rand(rng, 5);
        rand(rng, 7);
        launch(rng);
    }
    for _ in 0..4 {
        if rand(rng, 12) != 0 {
            rand(rng, 2);
        }
        rand(rng, 4);
        rand(rng, 4);
        rand(rng, 2);
    }
}

#[test]
fn ordinary_fatal_pistol_hit_keeps_king_final_yell_and_thin_ice_after_complete_death_prefix() {
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        for seed in [17, 42] {
            let (mut game, king) = arena(seed, rules, Some(Vec2::new(288.0, 80.0)));
            assert_eq!(shoot_until(&mut game, king, true, seed == 42), 8);
            let actor = game.world.entity(king).unwrap();
            assert_eq!(actor.health, -2);
            let yelling = seed == 42;
            assert_eq!(actor.state, if yelling { 3 } else { 0 });
            assert_eq!(actor.animation, if yelling { 11.25 } else { 0.5 });
            assert!(game.player.health > 0.0);
            assert!(!game.world.entities.iter().any(|e| e.object == "oBullet"));
            let count = game
                .world
                .entities
                .iter()
                .filter(|e| e.alive && e.engine_active && catalog::is_a(&e.object, "oDetritus"))
                .count();
            assert!(count <= 13, "all three scripted Blood births fit cap16");
            let thin = game
                .world
                .entities
                .iter()
                .find(|e| e.object == "oThinIce")
                .unwrap();
            let thin_id = thin.id;
            let thickness = thin.value("thickness");
            assert_eq!(thickness, if yelling { 24.0 } else { 20.0 });
            let serial = game.world.creation_serial;
            let kills = game.data.get("kills").copied().unwrap_or(0.0);
            let mut expected = game.rng.clone();
            death_prefix(&mut expected);

            game.step(&InputFrame::default());

            assert!(game.world.entity(king).is_none());
            assert_eq!(
                game.world.entity(thin_id).unwrap().value("thickness"),
                thickness - if yelling { 2.0 } else { 0.0 }
            );
            let yells = game
                .events
                .iter()
                .filter(
                    |event| matches!(event,GameEvent::SoundIfIdle{name,..} if name=="sndYetiYell"),
                )
                .count();
            assert_eq!(yells, usize::from(yelling));
            assert_eq!(
                game.world
                    .entities
                    .iter()
                    .filter(|e| e.creation_serial > serial
                        && matches!(
                            e.object.as_str(),
                            "oBlood" | "oBone" | "oSpikeShoes" | "oSapphireBig" | "oRopePile"
                        ))
                    .count(),
                11
            );
            assert_eq!(game.data.get("kills"), Some(&(kills + 1.0)));
            assert_eq!(game.data.get("yetikings"), Some(&1.0));
            assert_eq!(game.rng.clone().next_u64(), expected.clone().next_u64());

            game.step(&InputFrame::default());
            assert!(game.world.entity(king).is_none());
            assert_eq!(
                game.world.entity(thin_id).unwrap().value("thickness"),
                thickness - if yelling { 2.0 } else { 0.0 }
            );
            assert!(!game.events.iter().any(
                |event| matches!(event,GameEvent::SoundIfIdle{name,..} if name=="sndYetiYell")
            ));
        }
    }
}
