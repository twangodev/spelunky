use crate::model::{Game, InputFrame, Vec2};

use super::{
    EndingKind, EndingStage, EndingState, action,
    actors::spawn,
    credits, finish,
    rooms::{enter, set_menu},
    transition,
};

pub(super) fn controller_alarm(game: &mut Game, s: &mut EndingState, i: usize) {
    match s.stage {
        EndingStage::Volcano => match i {
            0 => {
                spawn(game, s, "oPlayerSil", Vec2::new(240., 132.));
                s.alarms[1] = 30;
            }
            1 => {
                spawn(game, s, "oTreasureSil", Vec2::new(240., 132.));
            }
            2 => {
                let x = 224. + game.rng.range(49) as f64;
                let y = 144. + game.rng.range(9) as f64;
                spawn(game, s, "oVolcanoFlame", Vec2::new(x, y));
                s.alarms[2] = 10 + game.rng.range(11) as i32;
            }
            _ => {}
        },
        EndingStage::Landing if i == 0 => {
            spawn(game, s, "oPDummy2", Vec2::new(144., -32.));
            game.sound("sndPFall", Vec2::new(144., -32.));
        }
        EndingStage::Summary => match i {
            0 => {
                reveal_summary(game, s);
                set_menu(game, true);
            }
            1 => {
                s.draw_status = 2;
                s.alarms[2] = 50;
            }
            2 => s.draw_status = 3,
            11 => {
                s.draw_status = 4;
                if !s.bonus_awarded {
                    game.player.money = game.player.money.saturating_add(50_000);
                    s.money_count = s.money_count.saturating_add(50_000);
                    s.bonus_awarded = true;
                    game.sound("sndThump", Vec2::new(160., 120.));
                }
                s.alarms[3] = 50;
            }
            3 => {
                s.draw_status = 5;
                s.alarms[4] = 10;
            }
            4 => {
                s.draw_status = 6;
                s.alarms[5] = 10;
            }
            5 => s.draw_status = 7,
            _ => {}
        },
        EndingStage::Transition => transition::controller_alarm(game, s, i),
        EndingStage::Credits => credits::controller_alarm(game, s, i),
        _ => {}
    }
}
pub(super) fn controller_step(game: &mut Game, s: &mut EndingState, input: &InputFrame) {
    match s.stage {
        EndingStage::Exit if s.kind == EndingKind::TitleCredits => {
            if s.fade_out {
                if s.fade_level < 1. {
                    s.fade_level += 0.1;
                } else {
                    enter(game, s, EndingStage::Credits, "rCredits1");
                }
            }
        }
        EndingStage::Chamber => {
            if action(input) && s.stage_tick > 50 {
                enter(game, s, EndingStage::Landing, "rEnd3");
                return;
            }
            game.camera.x = (game.camera.x + 1.).min(game.world.width as f64 * 16. - 320.);
            let shake = game.data.get("shake").copied().unwrap_or(0.);
            if shake > 0. {
                game.camera.y = if s.stage_tick % 2 == 0 {
                    1. + game.rng.range(8) as f64
                } else {
                    0.
                };
                game.data.insert("shake".into(), shake - 1.);
            } else {
                game.camera.y = 0.;
            }
        }
        EndingStage::Volcano => {
            if action(input) {
                enter(game, s, EndingStage::Landing, "rEnd3");
            }
        }
        EndingStage::Summary => {
            if action(input) {
                if s.draw_status == 7 {
                    if s.money_count < game.player.money {
                        s.money_count = game.player.money;
                    } else {
                        s.fade_out = true;
                    }
                } else if s.draw_status == 8 {
                    if s.kind == EndingKind::Custom {
                        finish(game, s);
                    } else {
                        enter(game, s, EndingStage::Credits, "rCredits2");
                    }
                    return;
                }
            }
            if s.draw_status > 2 {
                let diff = game.player.money.saturating_sub(s.money_count);
                s.money_count = s.money_count.saturating_add(if diff > 1000 {
                    1000
                } else if diff > 100 {
                    100
                } else {
                    diff
                });
                if s.draw_status == 3 && diff == 0 && !s.bonus_scheduled {
                    s.alarms[11] = 50;
                    s.bonus_scheduled = true;
                }
            }
            if s.fade_out {
                if s.fade_level < 1. {
                    s.fade_level += 0.1;
                } else {
                    s.draw_status = 8;
                }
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
    s.music = "musVictory".into();
    s.music_looping = false;
    crate::music::play(game, "musVictory", false);
}
