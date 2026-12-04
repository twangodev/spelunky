use super::*;
#[test]
fn held_only_and_independent_edges_normalize_against_every_admitted_frame() {
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        let mut game = Game::shell(7, rules);
        // Transition/Won cannot run the ordinary Player controller, but
        // Game.step is still an admitted input-frame boundary.
        game.state = RunState::Transition;
        game.step(&InputFrame {
            attack: true,
            up: true,
            ..Default::default()
        });
        assert_eq!(game.data["input_frame_attack"], 1.);
        assert_eq!(game.data["input_frame_up"], 1.);
        game.step(&InputFrame {
            up: true,
            attack_released: true,
            ..Default::default()
        });
        assert!(!game.data.contains_key("input_frame_attack"));
        // The release was already consumed; first later receiver must not
        // infer another one from a stale Player-local controller cache.
        let ordinary = game.normalize_action_edges(&InputFrame {
            up: true,
            ..Default::default()
        });
        assert!(!ordinary.attack_released && !ordinary.up_pressed);
        let independent = game.normalize_action_edges(&InputFrame {
            up: true,
            up_pressed: true,
            attack: true,
            attack_released: true,
            down_pressed: true,
            ..Default::default()
        });
        assert!(independent.up_pressed && independent.down_pressed && independent.attack_released);
        assert_eq!(game.normalize_action_edges(&independent), independent);
        let falling = game.normalize_action_edges(&InputFrame::default());
        assert!(falling.attack_released);
        assert!(
            !game
                .normalize_action_edges(&InputFrame::default())
                .attack_released
        );
    }
}
#[test]
fn discarded_host_controls_clear_action_history_without_adding_jump_edges() {
    let mut game = Game::shell(7, RulesPreset::Classic);
    let first = game.normalize_action_edges(&InputFrame {
        attack: true,
        up: true,
        down: true,
        jump: true,
        ..Default::default()
    });
    assert!(first.up_pressed && first.down_pressed);
    assert!(!first.jump_pressed);
    game.clear_direction_input_history();
    let reset = game.normalize_action_edges(&InputFrame::default());
    assert!(!reset.attack_released && !reset.up_pressed && !reset.down_pressed);
    assert!(!reset.jump_pressed && !reset.jump_released);
    assert!(
        game.normalize_action_edges(&InputFrame {
            up: true,
            down: true,
            ..Default::default()
        })
        .up_pressed
    );
}
