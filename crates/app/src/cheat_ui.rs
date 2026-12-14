//! Shared native/web sandbox menu. Choices last for this application session.
use crate::{atlas::Atlas, renderer::DrawQuad, scene};
use spelunky_core::{Game, cheats::Cheats};
use winit::keyboard::KeyCode;

const ROW_COUNT: usize = 8;

#[derive(Default)]
pub struct CheatUi {
    selected: usize,
    pub cheats: Cheats,
}

impl CheatUi {
    /// Returns true when the player closes the menu.
    pub fn key(&mut self, key: KeyCode, game: &mut Game) -> bool {
        use KeyCode::{
            ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Enter, Escape, F6, KeyZ, NumpadEnter, Space,
        };
        match key {
            Escape | F6 => return true,
            ArrowUp => self.selected = (self.selected + (ROW_COUNT - 1)) % ROW_COUNT,
            ArrowDown => self.selected = (self.selected + 1) % ROW_COUNT,
            Enter | NumpadEnter | Space | KeyZ | ArrowLeft | ArrowRight => {
                let toggle = |flag: &mut bool| *flag = !*flag;
                match self.selected {
                    0 => toggle(&mut self.cheats.infinite_health),
                    1 => toggle(&mut self.cheats.infinite_bombs),
                    2 => toggle(&mut self.cheats.infinite_ropes),
                    3 => toggle(&mut self.cheats.infinite_money),
                    4 => toggle(&mut self.cheats.free_shops),
                    5 => Cheats::refill(game),
                    6 => Cheats::calm_shopkeepers(game),
                    _ => return true,
                }
                self.cheats.apply(game);
                game.draw_view = None;
            }
            _ => {}
        }
        false
    }

    pub fn draw(&self, atlas: &Atlas, quads: &mut Vec<DrawQuad>) {
        let mut ui = scene::Panel::new(quads, atlas);
        let gold = [1.0, 0.81, 0.32, 1.0];
        let white = [0.94, 0.95, 0.98, 1.0];
        ui.rect([8.0, 8.0, 304.0, 224.0], [0.03, 0.04, 0.07, 0.97]);
        ui.scaled("CHEATS", [120.0, 20.0], 1.5, gold);
        let c = &self.cheats;
        let rows: [_; ROW_COUNT] = [
            ("INFINITE HEALTH", Some(c.infinite_health)),
            ("INFINITE BOMBS", Some(c.infinite_bombs)),
            ("INFINITE ROPES", Some(c.infinite_ropes)),
            ("INFINITE MONEY", Some(c.infinite_money)),
            ("FREE SHOPS", Some(c.free_shops)),
            ("HEAL + REFILL EVERYTHING", None),
            ("CALM SHOPKEEPERS", None),
            ("BACK", None),
        ];
        for (index, (label, enabled)) in rows.into_iter().enumerate() {
            let y = 50.0 + index as f32 * 17.0;
            let color = if index == self.selected {
                ui.rect([16.0, y - 3.0, 288.0, 14.0], [0.18, 0.2, 0.27, 1.0]);
                gold
            } else {
                white
            };
            ui.scaled(label, [24.0, y], 0.9, color);
            if let Some(on) = enabled {
                ui.scaled(if on { "ON" } else { "OFF" }, [265.0, y], 0.9, color);
            }
        }
        for (line, y, scale, color) in [
            ("ARROWS: SELECT   ENTER: TOGGLE / APPLY", 197.0, 0.75, white),
            ("ESC / F6: BACK   SESSION ONLY", 211.0, 0.75, white),
            ("CHEATED RUNS DO NOT SET HIGH SCORES", 223.0, 0.7, gold),
        ] {
            ui.scaled(line, [20.0, y], scale, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cheat_menu_applies_toggles_and_actions_and_returns_without_gameplay() {
        let mut game = Game::new(7, spelunky_core::RulesPreset::Classic);
        let mut menu = CheatUi::default();
        let tick = game.tick;
        assert!(!menu.key(KeyCode::Enter, &mut game));
        assert!(game.player.cheat_invulnerable);
        menu.key(KeyCode::Enter, &mut game);
        assert!(!game.player.cheat_invulnerable);
        menu.key(KeyCode::ArrowUp, &mut game);
        assert!(menu.key(KeyCode::Enter, &mut game));
        assert_eq!(game.tick, tick);
        assert!(menu.key(KeyCode::Escape, &mut game));
    }
}
