//! oTunnelMan's Step uses checkUp/checkDown held-state queries only during the
//! donation dialogue. oTransition separately handles fresh direction presses.

use super::{Game, Vec2, transition::tunnel_step};
use crate::RulesPreset;
use crate::model::Entity;
#[test]
fn tunnel_selection_requires_the_active_dialogue_and_a_held_direction() {
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        for talk in [0., 1.] {
            let mut game = Game::shell(7, rules);
            game.player.money = 1000;
            game.data.insert("tunnel1_remaining".into(), 1000.);
            let mut actor = Entity::new(900, "oTunnelMan", Vec2::new(104., 184.));
            actor.data.insert("tunnel_stage".into(), 1.);
            actor.data.insert("talk".into(), talk);
            actor.data.insert("donate".into(), 300.);
            let input = frame!(up, up_pressed);
            tunnel_step(&mut game, &mut actor, &input);
            assert_eq!(actor.value("donate"), 300., "talk state {talk}");
        }

        let mut game = Game::shell(7, rules);
        game.player.money = 1000;
        game.data.insert("tunnel1_remaining".into(), 1000.);
        let mut actor = Entity::new(900, "oTunnelMan", Vec2::new(104., 184.));
        actor.data.insert("tunnel_stage".into(), 1.);
        actor.data.insert("talk".into(), 2.);
        actor.data.insert("donate".into(), 300.);

        tunnel_step(&mut game, &mut actor, &frame!(up_pressed));
        assert_eq!(actor.value("donate"), 300., "edge without held direction");

        tunnel_step(&mut game, &mut actor, &frame!(up));
        assert_eq!(actor.value("donate"), 300., "held direction repeat delay");
    }
}

#[test]
fn tunnel_selection_matches_source_repeat_boundaries() {
    for rules in [RulesPreset::Classic, RulesPreset::Assisted] {
        let mut game = Game::shell(7, rules);
        game.player.money = 100_000;
        game.data.insert("tunnel1_remaining".into(), 100_000.);
        let mut actor = Entity::new(900, "oTunnelMan", Vec2::new(104., 184.));
        actor.data.insert("tunnel_stage".into(), 1.);
        actor.data.insert("talk".into(), 2.);
        actor.data.insert("donate".into(), 0.);
        let up = frame!(up);

        for _ in 0..20 {
            tunnel_step(&mut game, &mut actor, &up);
        }
        assert_eq!(actor.value("donate"), 0.);
        tunnel_step(&mut game, &mut actor, &up);
        assert_eq!(actor.value("donate"), 100.);

        for _ in 0..79 {
            tunnel_step(&mut game, &mut actor, &up);
        }
        assert_eq!(actor.value("donate"), 8000.);
        tunnel_step(&mut game, &mut actor, &up);
        assert_eq!(actor.value("donate"), 9000.);

        tunnel_step(&mut game, &mut actor, &frame!(up, down));
        assert_eq!(actor.value("donate"), 10_000., "up has priority");
        for _ in 0..20 {
            tunnel_step(&mut game, &mut actor, &frame!(down));
        }
        assert_eq!(actor.value("donate"), 10_000., "down starts a fresh delay");
        tunnel_step(&mut game, &mut actor, &frame!(down));
        assert_eq!(actor.value("donate"), 9900.);
        assert_eq!(actor.value("up_held"), 0.);
        assert_eq!(actor.value("up_counter"), 0.);
    }
}
