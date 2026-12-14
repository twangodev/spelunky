use crate::{
    model::{Game, InputFrame, Vec2},
    progression::money_count_increment,
};

use super::{
    EndingKind, EndingStage, EndingState, action,
    actors::spawn,
    credits, finish,
    rooms::{enter, set_menu},
    transition,
};

pub(super) fn controller_alarm(game: &mut Game, s: &mut EndingState, slot: usize) {
    use EndingStage::{Credits, Landing, Summary, Transition, Volcano};

    match (s.stage, slot) {
        (Volcano, 0 | 1) => {
            let silhouette = ["oPlayerSil", "oTreasureSil"][slot];
            spawn(game, s, silhouette, Vec2::new(240., 132.));
            if slot == 0 {
                s.alarms[1] = 30;
            }
        }
        (Volcano, 2) => {
            let x = 224. + game.rng.range(49) as f64;
            let y = 144. + game.rng.range(9) as f64;
            spawn(game, s, "oVolcanoFlame", Vec2::new(x, y));
            s.alarms[2] = 10 + game.rng.range(11) as i32;
        }
        (Landing, 0) => {
            let drop = Vec2::new(144., -32.);
            spawn(game, s, "oPDummy2", drop);
            game.sound("sndPFall", drop);
        }
        (Summary, 0) => {
            reveal_summary(game, s);
            set_menu(game, true);
        }
        (Summary, 1) => {
            s.draw_status = 2;
            s.alarms[2] = 50;
        }
        (Summary, 2) => s.draw_status = 3,
        (Summary, 11) => {
            s.draw_status = 4;
            if !s.bonus_awarded {
                game.player.money = game.player.money.saturating_add(50_000);
                s.money_count = s.money_count.saturating_add(50_000);
                s.bonus_awarded = true;
                game.sound("sndThump", Vec2::new(160., 120.));
            }
            s.alarms[3] = 50;
        }
        (Summary, 3 | 4) => {
            s.draw_status = if slot == 3 { 5 } else { 6 };
            s.alarms[slot + 1] = 10;
        }
        (Summary, 5) => s.draw_status = 7,
        (Transition, _) => transition::controller_alarm(game, s, slot),
        (Credits, _) => credits::controller_alarm(game, s, slot),
        _ => {}
    }
}

pub(super) fn controller_step(game: &mut Game, s: &mut EndingState, input: &InputFrame) {
    match s.stage {
        EndingStage::Exit if s.kind == EndingKind::TitleCredits => {
            if s.advance_fade_out() {
                enter(game, s, EndingStage::Credits, "rCredits1");
            }
        }
        EndingStage::Chamber | EndingStage::Volcano
            if action(input) && (s.stage == EndingStage::Volcano || s.stage_tick > 50) =>
        {
            enter(game, s, EndingStage::Landing, "rEnd3");
        }
        EndingStage::Chamber => {
            game.camera.x = (game.camera.x + 1.).min(game.world.width as f64 * 16. - 320.);
            game.camera.y = 0.;
            if let Some(shake) = game.data.get_mut("shake").filter(|ticks| **ticks > 0.) {
                if s.stage_tick.is_multiple_of(2) {
                    game.camera.y = 1. + f64::from(game.rng.range(8));
                }
                *shake -= 1.;
            }
        }
        EndingStage::Summary if s.draw_status == 8 && action(input) => {
            if s.kind == EndingKind::Custom {
                finish(game, s);
            } else {
                enter(game, s, EndingStage::Credits, "rCredits2");
            }
        }
        EndingStage::Summary => {
            if s.draw_status == 7 && action(input) {
                if s.money_count < game.player.money {
                    s.money_count = game.player.money;
                } else {
                    s.fade_out = true;
                }
            }
            if s.draw_status > 2 {
                let diff = game.player.money.saturating_sub(s.money_count);
                s.money_count = s.money_count.saturating_add(money_count_increment(diff));
                if s.draw_status == 3 && diff == 0 && !s.bonus_scheduled {
                    s.alarms[11] = 50;
                    s.bonus_scheduled = true;
                }
            }
            if s.advance_fade_out() {
                s.draw_status = 8;
            }
        }
        EndingStage::Credits => credits::controller_step(game, s, input),
        EndingStage::Transition => transition::controller_step(game, s, input),
        _ => {}
    }
}
pub(super) fn reveal_summary(game: &mut Game, s: &mut EndingState) {
    s.draw_status = 1;
    s.alarms[1] = 50;
    s.play_once(game, "musVictory");
}
