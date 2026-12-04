use super::*;

#[test]
fn room_end_kiss_is_applied_before_campaign_room_create() {
    let mut game = Game::shell(11, RulesPreset::Classic);
    game.player.health = 2.0;
    game.data.insert("pending_damsel_kisses".into(), 2.0);
    game.data.insert("next_level".into(), 2.0);
    CAMPAIGN_ROOM_CREATE_HEALTH.with(|observed| {
        observed.set(Some((0, f64::NAN)));
    });

    game.next_level();

    let health_seen_by_create = CAMPAIGN_ROOM_CREATE_HEALTH.with(|observed| {
        let value = observed.get();
        observed.set(None);
        value
    });
    assert_eq!(health_seen_by_create, Some((2, 3.0)));
    assert_eq!(game.player.health, 3.0);
}

#[test]
fn room_end_kiss_is_applied_before_campaign_win_returns() {
    let mut game = Game::shell(11, RulesPreset::Classic);
    game.world.level = 16;
    game.player.health = 2.0;
    game.data.insert("pending_damsel_kisses".into(), 1.0);
    game.data.insert("next_level".into(), 17.0);

    game.next_level();

    assert_eq!(game.state, RunState::Won);
    assert!(game.events.contains(&GameEvent::Won));
    assert_eq!(game.player.health, 3.0);
    assert!(!game.data.contains_key("pending_damsel_kisses"));
}
