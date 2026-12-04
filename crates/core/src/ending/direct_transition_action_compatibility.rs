use super::*;
use crate::RulesPreset;
fn configured_transition(rules: RulesPreset) -> (Game, u64) {
    let mut game = Game::shell(7, rules);
    game.player.money = 1000;
    game.data.insert("tunnel1_remaining".into(), 1000.);
    let mut state = EndingState::new(&game, EndingKind::Transition, EndingStage::Transition);
    enter(
        &mut game,
        &mut state,
        EndingStage::Transition,
        "rTransition1x",
    );
    let id = game
        .world
        .entities
        .iter()
        .find(|e| e.object == "oTunnelMan")
        .unwrap()
        .id;
    assert_eq!(game.world.entity(id).unwrap().value("donate"), 0.);
    assert_eq!(game.world.entity(id).unwrap().value("talk"), 0.);
    game.state = RunState::Ending;
    game.ending = Some(state);
    (game, id)
}
#[test]
fn direct_cinematic_and_game_step_match_source_donation_controls() {
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        for direct in [false, true] {
            let (mut game, id) = configured_transition(rules);
            // Use the source-created actor in its donation subdialogue so
            // both stepping paths exercise the same held controls.
            game.world
                .entity_mut(id)
                .unwrap()
                .data
                .insert("talk".into(), 2.);
            let advance = |game: &mut Game, input: &InputFrame| {
                if direct {
                    tick(game, input);
                } else {
                    game.step(input);
                }
            };
            for _ in 0..20 {
                advance(
                    &mut game,
                    &InputFrame {
                        up: true,
                        ..Default::default()
                    },
                );
                assert_eq!(game.world.entity(id).unwrap().value("donate"), 100.);
            }
            advance(
                &mut game,
                &InputFrame {
                    up: true,
                    ..Default::default()
                },
            );
            assert_eq!(game.world.entity(id).unwrap().value("donate"), 200.);
            advance(&mut game, &InputFrame::default());
            advance(
                &mut game,
                &InputFrame {
                    down: true,
                    ..Default::default()
                },
            );
            for _ in 1..20 {
                advance(
                    &mut game,
                    &InputFrame {
                        down: true,
                        ..Default::default()
                    },
                );
            }
            assert_eq!(game.world.entity(id).unwrap().value("donate"), 100.);
            advance(
                &mut game,
                &InputFrame {
                    down: true,
                    ..Default::default()
                },
            );
            assert_eq!(game.world.entity(id).unwrap().value("donate"), 0.);

            game.world
                .entity_mut(id)
                .unwrap()
                .data
                .insert("donate".into(), 300.);
            advance(
                &mut game,
                &InputFrame {
                    up_pressed: true,
                    ..Default::default()
                },
            );
            assert_eq!(game.world.entity(id).unwrap().value("donate"), 400.);
        }
    }
}

#[test]
fn successful_transition_confirmation_still_applies_same_frame_donation_edge() {
    for (up, expected_donation) in [(true, 400.), (false, 200.)] {
        let (mut game, id) = configured_transition(RulesPreset::Classic);
        {
            let state = game.ending.as_mut().unwrap();
            state.draw_loot = 2;
            state.money_count = state.level_money;
        }
        let tunnel = game.world.entity_mut(id).unwrap();
        tunnel.data.insert("talk".into(), 3.);
        tunnel.data.insert("donate".into(), 300.);

        game.step(&InputFrame {
            attack_pressed: true,
            up,
            up_pressed: up,
            down: !up,
            down_pressed: !up,
            ..Default::default()
        });

        assert_eq!(
            game.world.entity(id).unwrap().value("donate"),
            expected_donation
        );
        let ending = game.ending.as_ref().unwrap();
        assert_eq!(ending.stage, EndingStage::Complete);
        assert_eq!(game.state, RunState::Transition);
    }
}
