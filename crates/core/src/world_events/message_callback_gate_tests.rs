use super::*;
use crate::{Area, PlayerState, RulesPreset, World};
fn fixture() -> Game {
    let mut game = Game::shell(29, RulesPreset::Classic);
    game.world = World::new(20, 15, Area::Mines, 1);
    game.world.name = "rLevel".into();
    game.data.insert("message_timer".into(), 20.);
    game
}
#[test]
fn screen_begin_requires_level_and_query_visible_player_but_not_living_or_visible() {
    let mut game = fixture();
    game.player.state = PlayerState::Dead;
    game.player.data.insert("visible".into(), 0.);
    assert_eq!(begin_step(&mut game), 20.);
    assert_eq!(game.data["message_timer"], 19.);
    game.player.engine_active = false;
    assert_eq!(begin_step(&mut game), 0.);
    assert_eq!(game.data["message_timer"], 19.);
    game.player.engine_active = true;
    game.world.name = "rMoon".into();
    assert_eq!(begin_step(&mut game), 0.);
    assert_eq!(game.data["message_timer"], 19.);
}
#[test]
fn invisible_screen_receives_begin_but_inactive_screen_and_invisible_level_do_not() {
    let mut game = fixture();
    let screen = game.world.spawn("oScreen", Vec2::default());
    game.world
        .entity_mut(screen)
        .unwrap()
        .data
        .insert("visible".into(), 0.);
    assert_eq!(begin_step(&mut game), 20.);
    game.world.entity_mut(screen).unwrap().engine_active = false;
    assert_eq!(begin_step(&mut game), 0.);
    let level = game.world.spawn("oLevel", Vec2::default());
    game.world
        .entity_mut(level)
        .unwrap()
        .data
        .insert("visible".into(), 0.);
    assert_eq!(message_draw(&mut game), 0.);
    game.world
        .entity_mut(level)
        .unwrap()
        .data
        .insert("visible".into(), 1.);
    // Actual oLevel Draw has neither isLevel nor Player existence guards.
    game.world.name = "rMoon".into();
    game.player.engine_active = false;
    assert_eq!(message_draw(&mut game), 19.);
    game.world.dark = true;
    assert_eq!(message_draw(&mut game), 0.);
    assert_eq!(game.data["message_timer"], 18.);
}
