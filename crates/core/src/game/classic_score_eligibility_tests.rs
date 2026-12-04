use crate::{Game, RulesPreset, hub::HubKind, level::Level};

#[test]
fn custom_score_suppression_survives_scores_until_title_create() {
    let mut game = Game::shell(7, RulesPreset::Classic);
    game.load_custom(&Level::default(), "custom", "");
    assert!(game.flags.contains("scores_disabled"));

    game.load_hub(HubKind::Scores);
    assert!(game.flags.contains("scores_disabled"));

    game.load_hub(HubKind::Title);
    assert!(!game.flags.contains("scores_disabled"));
}
