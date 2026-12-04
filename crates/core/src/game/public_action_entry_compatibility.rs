use super::*;
#[test]
fn public_player_tick_updates_action_history_before_its_inactive_guard() {
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        let mut game = Game::shell(7, rules);
        game.world = World::new(20, 20, Area::Mines, 1);
        game.player.pos = Vec2::new(88., 152.);
        for x in 0..20 {
            game.world.set_tile(x, 10, "oBlock");
        }
        game.player.data.insert("active".into(), 0.);
        let held = InputFrame {
            attack: true,
            up: true,
            ..Default::default()
        };
        crate::player::tick(&mut game, &held);
        assert_eq!(game.data["input_frame_attack"], 1.);
        assert_eq!(game.data["input_frame_up"], 1.);
        crate::player::tick(
            &mut game,
            &InputFrame {
                up: true,
                ..Default::default()
            },
        );
        assert!(!game.data.contains_key("input_frame_attack"));
        let next = game.normalize_action_edges(&InputFrame {
            up: true,
            ..Default::default()
        });
        assert!(!next.attack_released && !next.up_pressed);
        // Direct controller normalizes only its own input boundary; no
        // implicit extra item event is added to this public Player API.
        assert_eq!(game.player.data["active"], 0.);
    }
}
#[test]
fn game_step_retains_held_only_bow_release_without_extra_item_events() {
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        let mut game = Game::shell(7, rules);
        game.world = World::new(20, 20, Area::Mines, 1);
        for x in 0..20 {
            game.world.set_tile(x, 10, "oBlock");
        }
        game.player.pos = Vec2::new(88., 152.);
        game.player.previous_pos = game.player.pos;
        game.player.state = PlayerState::Standing;
        game.player.grounded = true;
        game.data.insert("arrows".into(), 3.);
        let bow = game.world.spawn("oBow", game.player.pos);
        game.player.held = Some(bow);
        game.world.entity_mut(bow).unwrap().held = true;
        // Ordinary full dispatcher frames arm/charge the initial held Bow.
        game.step(&InputFrame {
            attack: true,
            attack_pressed: true,
            ..Default::default()
        });
        assert_eq!(game.player.data["bow_armed"], 1.);
        let ammo = game.data["arrows"];
        game.step(&InputFrame {
            attack: true,
            ..Default::default()
        });
        assert_eq!(game.data["arrows"], ammo);
        game.step(&InputFrame::default());
        assert_eq!(game.data["arrows"], ammo - 1.);
        assert_eq!(game.player.data["bow_armed"], 0.);
        game.step(&InputFrame::default());
        assert_eq!(game.data["arrows"], ammo - 1.);
    }
}
