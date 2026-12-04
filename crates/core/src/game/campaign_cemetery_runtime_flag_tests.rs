use crate::{Game, RulesPreset, Vec2};

#[test]
fn naturally_selected_cemetery_reaches_runtime_create_and_idol_callbacks() {
    let mut game = Game::shell(7, RulesPreset::Classic);
    game.data.insert("next_level".into(), 5.0);
    game.next_level();

    assert_eq!(game.world.name, "Cemetery");
    assert!(game.flags.contains("cemetary"));
    assert!(!game.flags.contains("cemetery"));

    // oLeaves Create reads global.cemetary directly. At the left boundary,
    // no tree/leaf neighbor changes the right-facing sprite variant.
    let leaves = game.spawn("oLeaves", Vec2::new(16.0, 16.0));
    assert_eq!(game.world.entity(leaves).unwrap().sprite, "sLeavesDead");

    // The Jungle idol callback also reads the same global to choose its
    // cemetery ghost response.
    let idol = game.spawn("oGoldIdol", Vec2::new(320.0, 320.0));
    crate::traps::altar::idol_pickup(&mut game, idol);
    assert!(
        game.world
            .entities
            .iter()
            .any(|entity| { entity.alive && entity.object == "oGhost" })
    );
}
