use crate::{Game, RulesPreset};

#[test]
fn serialized_campaign_probability_override_controls_the_next_room() {
    let mut game = Game::shell(0, RulesPreset::Classic);
    game.world.level = 6;
    game.data.insert("probLake".into(), 1.0);

    let serialized = serde_json::to_value(&game).unwrap();
    let mut restored: Game = serde_json::from_value(serialized).unwrap();
    restored.next_level();

    assert_eq!(restored.world.level, 7);
    assert_eq!(restored.world.name, "Lake");
    assert_eq!(restored.data.get("probLake"), Some(&1.0));
}
