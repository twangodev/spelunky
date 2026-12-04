use crate::{Game, InputFrame, PlayerState, RulesPreset, RunState, hub::HubKind};

#[test]
fn campaign_win_clears_run_state_and_scores_room_resumes_simulation() {
    let mut game = Game::shell(7, RulesPreset::Classic);
    game.state = RunState::Won;
    game.player.money = 123_456;
    game.player.equipment.insert("Cape".into());
    game.data.insert("kills".into(), 37.0);
    game.data.insert("time".into(), 54_000.0);
    game.flags.insert("won".into());
    game.flags.insert("reset_run_on_hub".into());

    game.load_hub(HubKind::Scores);

    assert_eq!(game.state, RunState::Playing);
    assert_ne!(game.player.state, PlayerState::Dead);
    assert_eq!(game.player.money, 0);
    assert!(game.player.equipment.is_empty());
    assert_eq!(game.data["kills"], 0.0);
    assert_eq!(game.data["time"], 0.0);
    assert!(!game.flags.contains("reset_run_on_hub"));
    assert!(game.flags.contains("hub_scores"));

    let tick = game.level_tick;
    game.step(&InputFrame::default());
    assert_eq!(game.level_tick, tick + 1, "Scores must continue stepping");
}

#[test]
fn transition_into_scores_hub_resumes_simulation_after_death_reset() {
    let mut game = Game::shell(7, RulesPreset::Classic);
    game.state = RunState::Transition;
    game.player.state = PlayerState::Dead;
    game.flags.insert("reset_run_on_hub".into());

    game.load_hub(HubKind::Scores);

    assert_eq!(game.state, RunState::Playing);
    assert_eq!(game.player.health, 4.0);
    assert!(game.player.equipment.is_empty());
    let tick = game.level_tick;
    game.step(&InputFrame::default());
    assert_eq!(game.level_tick, tick + 1, "Scores must continue stepping");
}
