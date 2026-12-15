//! Literal oYetiKing Step.xml42-73 death-prefix oracle. Public ordinary Pistol
//! pickup/fire drives every HP change; no actor/RNG writes occur after birth.
use super::king_arena::*;
use spelunky_core::{InputFrame, RulesPreset, Vec2, catalog};

// Literal source moveTo reciprocal/modulo arithmetic, independent of the Rust
// movement helper. The final Bullet sets +3..4,-2. Source moves X first;
// its right bound x+26 stops at the authored upper Brick x288. The upward
// y-2 path is clear after this horizontal clipping.
fn displacement(value: f64, time: u64) -> f64 {
    let fraction = value.abs().fract();
    let extra = fraction > 0.0 && time % (1.0 / fraction).round_ties_even() as u64 == 0;
    (value.abs().floor() + f64::from(extra)) * value.signum()
}

#[test]
fn ordinary_pistol_kills_king_with_three_blood_four_bones_before_four_loot_rolls() {
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        for seed in [17, 42] {
            let (mut game, king) = arena(seed, rules, None);
            assert_eq!(
                shoot_until(&mut game, king, true, seed == 42),
                8,
                "30 HP needs eight four-damage shots"
            );
            let actor = game.world.entity(king).unwrap().clone();
            assert_eq!(actor.health, -2);
            assert!(
                [3.0, 3.5, 4.0].contains(&actor.vel.x),
                "source Pistol6..8 gives half-speed recoil"
            );
            assert_eq!(actor.vel.y, -2.0);
            assert_eq!(actor.value("death_recorded"), 0.0);
            assert!(
                !game.world.entities.iter().any(|e| e.object == "oBullet"),
                "no pending shot adds RNG at death"
            );
            let count = game
                .world
                .entities
                .iter()
                .filter(|e| e.alive && e.engine_active && catalog::is_a(&e.object, "oDetritus"))
                .count();
            assert!(
                count <= 13,
                "three death Blood births must fit script cap16 in ordinary spaced combat"
            );
            let time = game.level_tick.wrapping_add(2) % 100_000_001;
            let origin = Vec2::new(
                actor.pos.x
                    + displacement(actor.vel.x, time).min((288.0 - (actor.pos.x + 26.0)).max(0.0)),
                actor.pos.y + displacement(actor.vel.y, time),
            );
            assert!(
                origin.x >= 200.0 && origin.x + 32.0 < 352.0,
                "upward final recoil stays in open active arena: origin={origin:?}, receiver={:?}",
                actor.pos
            );
            assert!(
                origin.x < game.camera.x + 320.0,
                "death Step uses strict viewport"
            );
            assert!(
                origin.y + 32.0 <= 144.0,
                "final recoil is clear of floor144"
            );
            let serial = game.world.creation_serial;
            let kills = game.data.get("kills").copied().unwrap_or(0.0);
            let mut expected = game.rng.clone();
            // Caller argument draws occur once, even if the Blood script were capped.
            let blood_pos = Vec2::new(
                origin.x + 14.0 + (rand(&mut expected, 5)) as f64,
                origin.y + 14.0 + (rand(&mut expected, 5)) as f64,
            );
            let mut particles = Vec::new();
            for _ in 0..3 {
                let (velocity, gravity) = launch(&mut expected);
                particles.push(("oBlood", blood_pos, velocity, gravity));
            }
            for _ in 0..4 {
                let pos = Vec2::new(
                    origin.x + 14.0 + (rand(&mut expected, 5)) as f64,
                    origin.y + 14.0 + (rand(&mut expected, 7)) as f64,
                );
                let (velocity, gravity) = launch(&mut expected);
                particles.push(("oBone", pos, velocity, gravity));
            }
            let mut loot = Vec::new();
            for _ in 0..4 {
                let object = if rand(&mut expected, 12) == 0 {
                    "oSpikeShoes"
                } else if rand(&mut expected, 2) == 0 {
                    "oSapphireBig"
                } else {
                    "oRopePile"
                };
                let velocity = Vec2::new(
                    (rand(&mut expected, 4)) as f64 - (rand(&mut expected, 4)) as f64,
                    -((1 + rand(&mut expected, 2)) as f64),
                );
                loot.push((object, velocity));
            }
            game.step(&InputFrame::default());
            assert!(game.world.entity(king).is_none());
            let mut births: Vec<_> = game
                .world
                .entities
                .iter()
                .filter(|e| {
                    e.creation_serial > serial
                        && matches!(
                            e.object.as_str(),
                            "oBlood" | "oBone" | "oSpikeShoes" | "oSapphireBig" | "oRopePile"
                        )
                })
                .collect();
            births.sort_by_key(|e| e.creation_serial);
            assert_eq!(
                births.len(),
                11,
                "source three Blood, four Bones, then four loot births"
            );
            for (particle, (object, pos, velocity, gravity)) in births.iter().take(7).zip(particles)
            {
                assert_eq!(particle.object, object, "source birth order");
                assert_eq!(
                    particle.pos, pos,
                    "literal randomized current receiver origin"
                );
                assert_eq!(
                    particle.vel, velocity,
                    "synchronous Create launch before next source draw"
                );
                assert_eq!(particle.value("gravity"), gravity);
                assert_eq!(
                    particle.value("life"),
                    60.0,
                    "Blood370/Bone654 already passed before King877"
                );
                assert_eq!(particle.value("world_effect_initialized"), 1.0);
                assert_eq!(particle.image_speed(), 0.3);
            }
            for (drop, (object, velocity)) in births.iter().skip(7).zip(loot) {
                assert_eq!(
                    drop.object, object,
                    "loot classification uses RNG after all debris Creates"
                );
                assert_eq!(drop.pos, Vec2::new(origin.x + 16.0, origin.y + 16.0));
                assert_eq!(drop.vel, velocity);
                if object != "oSapphireBig" {
                    assert_eq!(drop.value("cost"), 0.0);
                    assert_eq!(drop.value("for_sale"), 0.0);
                }
            }
            let mut actual = game.rng.clone();
            for _ in 0..8 {
                assert_eq!(
                    actual.next_u64(),
                    expected.next_u64(),
                    "complete prefix and loot RNG order"
                );
            }
            assert_eq!(game.data.get("kills"), Some(&(kills + 1.0)));
            assert_eq!(game.data.get("yetikings"), Some(&1.0));
            let last_serial = births.last().unwrap().creation_serial;
            game.step(&InputFrame::default());
            assert!(game.world.entity(king).is_none());
            assert_eq!(
                game.data.get("kills"),
                Some(&(kills + 1.0)),
                "Destroy/credit once"
            );
            assert!(
                !game
                    .world
                    .entities
                    .iter()
                    .any(|e| e.creation_serial > last_serial
                        && matches!(
                            e.object.as_str(),
                            "oBone" | "oSpikeShoes" | "oSapphireBig" | "oRopePile"
                        )),
                "retired King cannot repeat debris or loot on next Step"
            );
        }
    }
}

#[test]
fn ordinary_nonlethal_pistol_hit_leaves_king_alive_without_death_debris_or_loot() {
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        for seed in [17, 42] {
            let (mut game, king) = arena(seed, rules, None);
            assert_eq!(shoot_until(&mut game, king, false, false), 1);
            assert_eq!(game.world.entity(king).unwrap().health, 26);
            game.step(&InputFrame::default());
            assert!(game.world.entity(king).is_some());
            assert!(!game.world.entities.iter().any(|e| matches!(
                e.object.as_str(),
                "oBone" | "oSpikeShoes" | "oSapphireBig" | "oRopePile"
            )));
            assert_eq!(game.data.get("yetikings").copied().unwrap_or(0.0), 0.0);
            assert_eq!(game.data.get("kills").copied().unwrap_or(0.0), 0.0);
        }
    }
}
