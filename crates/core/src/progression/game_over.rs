//! Game Over reveal, score tally, and exit routing.

use crate::model::{Game, InputFrame, RunState};
use serde::{Deserialize, Serialize};

const TITLE_VISIBLE: u8 = 1;
const SCORE_LABEL_VISIBLE: u8 = 2;
const SCORE_VISIBLE: u8 = 3;
const REVEAL_DELAY: i32 = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameOverDestination {
    Editor,
    CustomLevels,
    Scores,
}

/// oGame's authoritative reveal and score counter. Rendering never advances it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GameOverState {
    pub draw_status: u8,
    pub money_count: u32,
    pub acknowledged: bool,
    pub destination: Option<GameOverDestination>,
}
pub(super) fn reveal_alarm(game: &mut Game, index: usize) {
    match index {
        0 => {
            if game.game_over.draw_status < SCORE_VISIBLE {
                game.game_over.draw_status = SCORE_LABEL_VISIBLE;
            }
            game.alarms[1] = REVEAL_DELAY;
        }
        1 if game.game_over.draw_status < SCORE_VISIBLE => {
            game.game_over.draw_status = SCORE_VISIBLE;
        }
        _ => {}
    }
}

pub(super) fn advance_reveal(game: &mut Game) {
    if game.state != RunState::Dead {
        return;
    }
    let reveal = &mut game.game_over;
    if reveal.draw_status == 0 {
        reveal.draw_status = TITLE_VISIBLE;
        game.alarms[0] = REVEAL_DELAY;
    }
    if reveal.draw_status >= SCORE_VISIBLE {
        let money = game.player.money;
        reveal.money_count = match money.saturating_sub(reveal.money_count) {
            1001.. => reveal.money_count.saturating_add(1000),
            101.. => reveal.money_count.saturating_add(100),
            // A Monkey can steal from the corpse during the reveal. The
            // tally snaps down to the new total on the next Game Step.
            _ => money,
        };
    }
}

/// Player Step's Game Over action. A reveal skip and acknowledgment are separate
/// input edges; lifetime level deaths are counted only by the latter.
pub fn acknowledge_game_over(game: &mut Game, input: &InputFrame) -> bool {
    if game.state != RunState::Dead
        || game.game_over.acknowledged
        || !(input.attack_pressed || input.start_pressed)
    {
        return false;
    }
    if game.game_over.draw_status < SCORE_VISIBLE || game.game_over.money_count < game.player.money
    {
        game.game_over.draw_status = SCORE_VISIBLE;
        game.game_over.money_count = game.player.money;
        return false;
    }
    if crate::statistics::is_real_level(game) {
        let level = game
            .data
            .get("next_level")
            .copied()
            .unwrap_or(game.world.level as f64);
        if level >= 1. && level <= 16. {
            game.lifetime_stats.level_death(level as usize - 1);
        }
    }
    let destination = if game.flags.contains("editor_test") {
        GameOverDestination::Editor
    } else if game.flags.contains("custom") || game.flags.contains("custom_level") {
        GameOverDestination::CustomLevels
    } else {
        for (flag, start) in [("hub_sun", 1), ("hub_moon", 2), ("hub_stars", 3)] {
            if game.flags.contains(flag) {
                game.flags.insert(format!("scores_start:{start}"));
                break;
            }
        }
        game.flags.insert("reset_run_on_hub".into());
        GameOverDestination::Scores
    };
    game.flags
        .retain(|flag| !flag.starts_with("previous_custom_level:"));
    // oPlayer1 Step calls scrClearGlobals immediately before room_goto on
    // every acknowledged death. The destination is already captured, while
    // editor_test remains available to the host's return routing.
    game.clear_run_globals();
    if destination == GameOverDestination::CustomLevels {
        game.flags.remove("custom");
        game.flags.remove("custom_level");
    }
    game.game_over.acknowledged = true;
    game.game_over.destination = Some(destination);
    game.state = RunState::Transition;
    true
}
