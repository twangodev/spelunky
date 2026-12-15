//! Source Keeper Step491–550 and561–565: newly recovered status skips settle and uses normal art.
//! The route uses ordinary inputs without mid-run actor changes.
use super::keeper_encounter::*;
use spelunky_core::*;

#[test]
fn real_shot_stomp_drop_and_timer_recovery_preserve_source_velocity_and_art() {
    for rules in PRESETS {
        let (mut g, id) = room(rules);
        real_whip_then_first_shot_jump(&mut g, id);
        let mut stomp = false;
        for _ in 0..12 {
            let pre = g.world.entity(id).unwrap().clone();
            let hero_state_before = g.player.state;
            let hero_xscale_before = g.player.data.get("image_xscale").copied().unwrap_or(1.0);
            let swimming_before = g.player.data.get("swimming").copied().unwrap_or(0.0);
            let alarm = pre.alarms[0];
            step(&mut g, &frame!(left));
            let e = g.world.entity(id).unwrap();
            assert!(
                e.alarms[0] <= alarm,
                "FIXTURE_NO_SECOND_WHIP_COOLDOWN_REFRESH"
            );
            if e.state != 98 {
                assert_eq!(e.state, 2);
                assert_eq!(e.health, 20);
                continue;
            }
            assert_eq!(pre.state, 2, "FIXTURE_STOMP_FROM_ATTACK");
            assert_eq!(pre.health, 20, "FIXTURE_PRE_STOMP_HEALTH20");
            assert_eq!(pre.value("has_gun"), 1.0);
            assert!(pre.value("firing") > 0.0);
            assert!(matches!(
                hero_state_before,
                PlayerState::Jumping | PlayerState::Falling
            ));
            assert_eq!(swimming_before, 0.0, "FIXTURE_PRE_STOMP_NOT_SWIMMING");
            assert_eq!(g.player.data.get("swimming").copied().unwrap_or(0.0), 0.0);
            assert!(
                e.health > 0 && e.health < pre.health,
                "FIXTURE_REAL_NONLETHAL_STOMP_DAMAGE"
            );
            assert_eq!(e.timer, 5);
            assert_eq!(e.vel.y, -6.0, "FIXTURE_LITERAL_KEEPER_STOMP_UPWARD_KICK");
            assert_eq!(e.value("has_gun"), 1.0);
            assert!(e.value("firing") > 0.0);
            assert_eq!(e.value("animation_speed"), 0.5);
            assert!(g.player.vel.y < 0.0, "FIXTURE_REAL_STOMP_PLAYER_BOUNCE");
            assert!(matches!(
                g.player.state,
                PlayerState::Jumping | PlayerState::Falling
            ));
            // Read the Draw boundary before Animation, as the existing public
            // stomp fixture. Fixed LEFT continuation must preserve the scale
            // that was already present before this callback.
            let shown = g.presentation();
            assert_eq!(
                shown
                    .player
                    .data
                    .get("image_xscale")
                    .copied()
                    .unwrap_or(1.0),
                hero_xscale_before,
                "FIXTURE_STOMP_SCALE_NOT_CHANGED_BY_DRAW"
            );
            assert!(
                hero_proxy(shown).event_intersects(shown.world.entity(id).unwrap()),
                "FIXTURE_NATIVE_STOMP_MASK_CONTACT"
            );
            assert!((g.player.pos.x - (e.pos.x + 8.0)).abs() <= 8.0);
            assert!(g.player.pos.y < e.pos.y + 5.0);
            assert!(sound(&g, "sndHit"));
            stomp = true;
            break;
        }
        assert!(stomp, "FIXTURE_FIXED_LEFT_INPUTS_MUST_REACH_STOMP");
        let stomp_hp = g.world.entity(id).unwrap().health;
        let firing = g.world.entity(id).unwrap().value("firing");
        let first_drop = g.world.next_id;
        let before_drop = g.world.entity(id).unwrap().clone();
        step(&mut g, &InputFrame::default());
        let e = g.world.entity(id).unwrap();
        assert_eq!(e.state, 98);
        assert_eq!(e.health, stomp_hp);
        assert_eq!(e.value("has_gun"), 0.0, "FIXTURE_REAL_STUN_GUN_DROP");
        assert_eq!(
            e.value("firing"),
            firing,
            "FIXTURE_STUN_PHASE_RETAINS_COOLDOWN"
        );
        // Negative control: an ongoing airborne STUNNED callback retains the
        // ordinary gravity result, with no contact that can invoke settlement.
        assert!(
            e.bounds().y + e.bounds().h < 160.0,
            "FIXTURE_FIRST_DROP_AIRBORNE"
        );
        assert_eq!(
            e.vel.y,
            (before_drop.vel.y + 0.6).min(8.0),
            "KEEPER_ONGOING_AIR_STUN_GRAVITY_CONTROL"
        );
        for (key, expected) in [
            ("collision_left", 2.0),
            ("collision_top", 6.0),
            ("collision_right", 14.0),
            ("collision_bottom", 16.0),
        ] {
            assert_eq!(
                e.value(key),
                expected,
                "KEEPER_ONGOING_STUN_SCRIPT_BOUND_CONTROL"
            );
        }
        assert_eq!(
            g.presentation().world.entity(id).unwrap().sprite,
            if before_drop.vel.x < 0.0 {
                "sShopDieLL"
            } else {
                "sShopDieLR"
            },
            "KEEPER_ONGOING_AIR_STUN_ART_CONTROL"
        );
        let dropped = g
            .world
            .entities
            .iter()
            .find(|e| e.id >= first_drop && e.object == "oShotgun")
            .expect("FIXTURE_REAL_DROPPED_GUN_ID")
            .id;
        let mut recovered = false;
        let mut ongoing_floor_control = false;
        for _ in 0..96 {
            let pre = g.world.entity(id).unwrap().clone();
            assert_eq!(pre.state, 98, "FIXTURE_STUN_NOT_UNDONE_BY_REHIT");
            assert_eq!(pre.value("has_gun"), 0.0);
            let rng_before = g.rng.state_bits();
            let birth_before = g.world.next_id;
            step(&mut g, &InputFrame::default());
            let e = g.world.entity(id).unwrap();
            assert_eq!(e.health, stomp_hp, "FIXTURE_NO_EXTRA_STOMP_DAMAGE");
            assert!(e.alarms[0] <= pre.alarms[0], "FIXTURE_NO_LATE_WHIP_REFRESH");
            assert_eq!(
                e.value("firing"),
                firing,
                "FIXTURE_STUN_COUNTDOWN_NO_FIRING_DECAY"
            );
            assert_eq!(
                e.value("has_gun"),
                0.0,
                "FIXTURE_DROPPED_GUN_NOT_RECLAIMED_EARLY"
            );
            assert!(
                g.world.entity(dropped).is_some(),
                "FIXTURE_GUN_REMAINS_A_SEPARATE_BODY"
            );
            if e.state == 2 {
                assert_eq!(pre.timer, 0, "FIXTURE_REAL_GROUNDED_STUN_TIMER_RECOVERY");
                assert!(!pre.held && !e.held, "FIXTURE_GROUNDED_NOT_HELD_RECOVERY");
                assert!(pre.health > 0 && e.health > 0);
                assert!(pre.value("firing") > 0.0);
                assert!(
                    pre.value("bounced") > 0.0,
                    "FIXTURE_EARLIER_GROUND_BLOOD_ALREADY_ACCOUNTED"
                );
                assert_eq!(g.rng.state_bits(), rng_before, "KEEPER_RECOVERY_NO_RNG");
                assert!(!sound(&g, "sndShotgun"));
                assert!(
                    !g.world.entities.iter().any(|e| e.id >= birth_before
                        && matches!(
                            e.object.as_str(),
                            "oBullet" | "oShotgunBlastLeft" | "oShotgunBlastRight"
                        )),
                    "KEEPER_RECOVERY_NO_SHOT_BIRTHS"
                );
                // Earlier ongoing STUNNED callbacks already installed the
                // script bounds. Recovery must retain them while selecting art.
                for (key, expected) in [
                    ("collision_left", 2.0),
                    ("collision_top", 6.0),
                    ("collision_right", 14.0),
                    ("collision_bottom", 16.0),
                ] {
                    assert_eq!(
                        pre.value(key),
                        expected,
                        "FIXTURE_EXISTING_STUN_SCRIPT_BOUNDS"
                    );
                    assert_eq!(
                        e.value(key),
                        expected,
                        "KEEPER_RECOVERY_RETAINS_SOURCE_CUSTOM_BOUNDS"
                    );
                }
                assert!(
                    ongoing_floor_control,
                    "FIXTURE_ONGOING_GROUNDED_STUN_CONTROL_REACHED"
                );
                let shown = g.presentation();
                let shown_actor = shown.world.entity(id).unwrap();
                assert_eq!(shown_actor.state, 2);
                assert_eq!(shown_actor.pos, e.pos, "FIXTURE_PRE_ANIMATION_BODY_POSE");
                assert_eq!(
                    shown_actor.bounds().y + shown_actor.bounds().h,
                    160.0,
                    "FIXTURE_RECOVERY_ON_ORIGINAL_FLOOR"
                );
                // Source early colBot reset excludes incoming STUNNED. Later
                // scrCheckCollisions is guarded by the newly changed status.
                let source_y_velocity = (pre.vel.y + 0.6).min(8.0);
                assert!(
                    source_y_velocity > 0.0,
                    "FIXTURE_POSITIVE_RECOVERY_GRAVITY_RESULT"
                );
                assert_eq!(
                    e.vel.y, source_y_velocity,
                    "KEEPER_RECOVERY_SKIPS_STUNNED_COLLISION_SETTLEMENT"
                );
                let source_sprite = if e.vel.x.abs() > 0.0 {
                    "sShopRunLeft"
                } else {
                    "sShopLeft"
                };
                assert_eq!(
                    shown_actor.sprite, source_sprite,
                    "KEEPER_RECOVERY_NORMAL_ART_AFTER_FRICTION"
                );
                assert_eq!(e.sprite, source_sprite);
                recovered = true;
                break;
            }
            assert_eq!(e.state, 98);
            if pre.pos.y < 144.0 && e.pos.y == 144.0 {
                // Retained actual trace contains these ongoing STUNNED floor
                // impacts before recovery. The source late guard still admits
                // its bounce here; only newly changed ATTACK skips the script.
                let incoming_y = (pre.vel.y + 0.6).min(8.0);
                assert!(incoming_y > 1.0, "FIXTURE_ONGOING_STUN_FLOOR_IMPACT");
                assert_eq!(
                    e.vel.y,
                    -incoming_y * 0.5,
                    "KEEPER_ONGOING_GROUNDED_STUN_BOUNCE_CONTROL"
                );
                ongoing_floor_control = true;
            }
        }
        assert!(
            recovered,
            "FIXTURE_NEUTRAL_RECOVERY_MUST_REACH_UNARMED_ATTACK"
        );
    }
}
