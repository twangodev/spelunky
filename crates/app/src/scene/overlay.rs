//! Authored opening, transition, ending, and game-over panels.
use spelunky_core::{
    Game, RunStats, Vec2,
    ending::{EndingKind, EndingStage, EndingState},
    opening::OpeningKind,
};

use crate::{atlas::Atlas, renderer::DrawQuad, viewport::Viewport};

use super::{
    hud::{self, hub_value},
    primitives::{ElapsedSeconds, Panel, WHITE, YELLOW, centered_text_x},
};

pub(super) struct Overlay<'a> {
    ui: Panel<'a>,
    view: Viewport,
}

impl<'a> Overlay<'a> {
    pub(super) fn new(quads: &'a mut Vec<DrawQuad>, atlas: &'a Atlas, view: Viewport) -> Self {
        Self {
            ui: Panel::new(quads, atlas),
            view,
        }
    }

    fn authored(&mut self, draw: impl FnOnce(&mut Panel<'a>)) {
        self.ui.translated(self.view.ui_origin(), draw);
    }

    fn fade(&mut self, opacity: f64) {
        self.ui.rect(
            [0.0, 0.0, self.view.width, self.view.height],
            [0.0, 0.0, 0.0, opacity.clamp(0.0, 1.0) as f32],
        );
    }
}

pub(super) fn draw(
    quads: &mut Vec<DrawQuad>,
    game: &Game,
    cinematic: Option<&EndingState>,
    alpha: f64,
    camera: Vec2,
    atlas: &Atlas,
    view: Viewport,
) {
    let mut overlay = Overlay::new(quads, atlas, view);
    if let Some(ending) = cinematic {
        let fade = interpolate_fade(ending.previous_fade_level, ending.fade_level, alpha);
        match ending.stage {
            EndingStage::Landing | EndingStage::Summary => {
                ending_summary(&mut overlay, game, ending, fade)
            }
            EndingStage::Credits => {
                overlay.authored(|ui| ending_credits(ui, ending.credits_page));
                if ending.fade_in || ending.fade_out {
                    overlay.fade(fade);
                }
            }
            EndingStage::Transition => {
                overlay.authored(|ui| transition_text(ui, game, ending));
            }
            _ => {}
        }
    } else {
        let [ox, oy] = view.ui_origin();
        // World-attached source HUD text retains world coordinates after panel translation.
        let panel_camera = Vec2::new(camera.x + f64::from(ox), camera.y + f64::from(oy));
        overlay.authored(|ui| hud::hud_in_view(ui, game, panel_camera, view));
        if let Some(ending) = game.ending.as_ref().filter(|ending| {
            ending.kind == EndingKind::TitleCredits
                && ending.stage == EndingStage::Exit
                && ending.fade_out
        }) {
            overlay.fade(interpolate_fade(
                ending.previous_fade_level,
                ending.fade_level,
                alpha,
            ));
        }
    }
    if let Some(opening) = &game.opening {
        match opening.kind {
            OpeningKind::Intro => intro_narrative(
                &mut overlay,
                opening.draw_status,
                interpolate_fade(opening.previous_fade_level, opening.fade_level, alpha),
                &opening.lines,
            ),
            OpeningKind::Title => title_opening_overlay(
                &mut overlay,
                opening.stage,
                interpolate_fade(opening.previous_darkness, opening.darkness, alpha),
            ),
        }
    }
}

/// Classic's two independent centered message lines. Their lifetime belongs
/// to the simulation; drawing at 240 Hz must not consume the source timer.
pub fn source_message(
    quads: &mut Vec<DrawQuad>,
    atlas: &Atlas,
    first: &str,
    second: &str,
    tutorial: bool,
) {
    let mut ui = Panel::new(quads, atlas);
    for (value, y, color) in [
        (first, 216.0, WHITE),
        (second, 224.0, if tutorial { WHITE } else { YELLOW }),
    ] {
        ui.centered(value, y, color);
    }
}

pub(super) fn intro_narrative(
    overlay: &mut Overlay<'_>,
    draw_status: i8,
    fade_level: f64,
    lines: &[String; 3],
) {
    // oIntro Draw places the story over the fade, so it remains legible while
    // the authored desert and travelling actor are still completely black.
    overlay.fade(fade_level);
    overlay.authored(|ui| {
        for (index, value) in lines.iter().enumerate() {
            if draw_status > index as i8 {
                ui.centered(value, 100.0 + index as f32 * 16.0, WHITE);
            }
        }
    });
}

pub(super) fn title_opening_overlay(overlay: &mut Overlay<'_>, stage: u8, darkness: f64) {
    // oScreen Begin Step retains this alpha for the presentation credit too.
    let alpha = darkness.clamp(0.0, 1.0);
    if alpha > 0.0 {
        overlay.fade(alpha);
    }
    if stage == 1 {
        overlay.authored(|ui| {
            ui.label(
                "DEREK YU PRESENTS",
                [88.0, 48.0],
                [1.0, 1.0, 1.0, alpha as f32],
            );
        });
    }
}

/// oGame Draw reads the simulation's reveal and countup. The host supplies the
/// current keyboard/controller label for the source acknowledgment instruction.
pub fn game_over_overlay(quads: &mut Vec<DrawQuad>, atlas: &Atlas, game: &Game, hint: &str) {
    let game = game.presentation();
    let moon = game.flags.contains("hub_moon");
    let living_moon_finish = moon && game.value("timer") < 0.0;
    if (game.state != spelunky_core::RunState::Dead && !living_moon_finish)
        || (moon && game.value("timer") >= 0.0)
    {
        return;
    }
    let challenge = hud::challenge(game).is_some();
    if !challenge && !game.is_level() {
        return;
    }
    game_over_text(
        quads,
        atlas,
        game.game_over.draw_status,
        game.game_over.money_count,
        challenge,
        hub_value(game, "challenge_highscore") != 0.0,
        hint,
    );
}

pub(super) fn game_over_text(
    quads: &mut Vec<DrawQuad>,
    atlas: &Atlas,
    status: u8,
    money_count: u32,
    challenge: bool,
    highscore: bool,
    hint: &str,
) {
    let mut ui = Panel::new(quads, atlas);
    if !challenge {
        ui.final_score("GAME OVER", [88.0, 48.0], status, money_count);
        if status > 2 {
            ui.centered(hint, 120.0, YELLOW);
        }
    } else if status > 0 {
        ui.heading("FINISHED!", [88.0, 48.0], YELLOW);
        if status > 1 {
            let message = if highscore {
                "YOU SET A NEW RECORD!"
            } else {
                "BETTER LUCK NEXT TIME..."
            };
            ui.centered(message, 80.0, YELLOW);
        }
    }
}

impl Panel<'_> {
    fn final_score(&mut self, title: &str, [x, y]: [f32; 2], status: u8, money: u32) {
        if status > 0 {
            self.heading(title, [x, y], YELLOW);
        }
        if status > 1 {
            self.label("FINAL SCORE:", [x, y + 32.0], YELLOW);
        }
        if status > 2 {
            self.heading(&format!("${money}"), [x, y + 40.0], WHITE);
        }
    }
}

/// Source oEnd3/oEndCustom Draw. Simulation owns every reveal and countup.
fn ending_summary(overlay: &mut Overlay<'_>, game: &Game, ending: &EndingState, fade: f64) {
    let status = ending.draw_status;
    overlay.authored(|ui| {
        ui.final_score("YOU MADE IT!", [64.0, 32.0], status, ending.money_count);
        let mut stat = |label, y, value: String| {
            ui.label(label, [64.0, y], YELLOW);
            ui.label(&value, [120.0, y], WHITE);
        };
        if status > 4 {
            let elapsed = ElapsedSeconds(ending.source_time_ms / 1000);
            stat("TIME: ", 96.0, elapsed.to_string());
        }
        if status > 5 {
            let stats = RunStats::capture(game);
            stat("KILLS: ", 104.0, stats.kills.to_string());
            if status > 6 {
                stat("SAVES: ", 112.0, stats.saves.to_string());
            }
        }
    });
    if ending.fade_out {
        overlay.fade(fade);
    }
    // The hero inscription draws after the black fade in the original event.
    if status == 8 {
        let message = "YOU SHALL BE REMEMBERED AS A HERO.";
        overlay.authored(|ui| ui.centered(message, 116.0, WHITE));
    }
}

// Source opacity advances at 30 Hz. Only presentation reads the two actual
// snapshots; source alarms, stage changes and draw reveals stay authoritative.
fn interpolate_fade(previous: f64, current: f64, alpha: f64) -> f64 {
    previous + (current - previous) * alpha
}

/// Both source credits controllers use identical text, coordinates and fonts.
pub(super) fn ending_credits(ui: &mut Panel<'_>, page: u8) {
    match page {
        1 => ui.heading("SPELUNKY", [16.0, 16.0], YELLOW),
        2 => {
            ui.label("A GAME BY", [16.0, 16.0], YELLOW);
            ui.label("DEREK YU", [64.0, 32.0], WHITE);
        }
        3 => {
            ui.label("PLATFORM ENGINE", [16.0, 16.0], YELLOW);
            ui.label("MARTIN PIECYK", [16.0, 24.0], WHITE);
            ui.label("SOUND EFFECTS MADE USING", [16.0, 40.0], YELLOW);
            ui.label("DR PETTER'S SFXR", [16.0, 48.0], WHITE);
            ui.label("SCREEN SCALING CODE", [16.0, 64.0], YELLOW);
            ui.label("CHEVYRAY", [16.0, 72.0], WHITE);
        }
        4 => {
            ui.label("MUSIC BY", [16.0, 16.0], YELLOW);
            ui.label("GEORGE BUZINKAI", [32.0, 32.0], WHITE);
            ui.label("JONATHAN PERRY", [32.0, 48.0], WHITE);
        }
        5 => {
            ui.label("BETA TESTING BY", [16.0, 16.0], YELLOW);
            ui.label(
                "ANNABELLE K.\nBENZIDO\nCHUTUP\nCORPUS\nGENERALVALTER\n\
                 GUERT\nGRAHAM GORING\nHAOWAN\nHIDEOUS\nINANE",
                [16.0, 24.0],
                WHITE,
            );
            ui.label(
                "INCREPARE\nKAO\nMARK JOHNS\nMELLY\nPAUL ERES\nSUPER JOE\n\
                 TANTAN\nTEAM QUIGGAN\nTERRY\nXION\nZAPHOS",
                [128.0, 24.0],
                WHITE,
            );
        }
        6 => {
            ui.label("THANKS FOR PLAYING!", [16.0, 16.0], YELLOW);
            ui.label("SEE YOU NEXT ADVENTURE!", [32.0, 32.0], WHITE);
        }
        _ => {}
    }
}

fn transition_text(ui: &mut Panel<'_>, game: &Game, ending: &EndingState) {
    if let Some(tunnel) = super::active_entities(game).find(|entity| entity.object == "oTunnelMan")
    {
        match tunnel.value("talk") as u8 {
            1 => {
                ui.centered("HEY THERE! I'M THE TUNNEL MAN!", 208.0, WHITE);
                ui.centered("I DIG SHORTCUTS.", 216.0, WHITE);
            }
            2 => {
                ui.centered("CAN YOU LEND ME A LITTLE MONEY?", 208.0, WHITE);
                let key = if matches!(game.world.name.as_str(), "rTransition1x" | "rTransition3x") {
                    "tunnel1"
                } else {
                    "tunnel2"
                };
                let remaining = game.value(key).max(0.0) as u32;
                let request = format!("I NEED ${remaining} FOR A NEW SHORTCUT.");
                ui.centered(&request, 216.0, WHITE);
                // Source aligns the donation amount with the request, rather
                // than centering the shorter amount independently.
                ui.label(
                    &format!("DONATE: {}", tunnel.value("donate") as u32),
                    [centered_text_x(request.len()), 224.0],
                    YELLOW,
                );
            }
            3 => ui.centered("THANKS! YOU WON'T REGRET IT!", 216.0, WHITE),
            4 => ui.centered("I'LL NEVER GET THIS SHORTCUT BUILT!", 216.0, WHITE),
            5 => ui.centered("ONE SHORTCUT, COMING UP!", 216.0, WHITE),
            _ => {}
        }
    } else if super::active_entities(game)
        .any(|entity| entity.object == "oDamselKiss" && entity.value("kissed") != 0.0)
    {
        ui.centered("MY HERO!", 216.0, WHITE);
    }
    let heading = if !ending.completed_name.is_empty() {
        format!("{} COMPLETED!", ending.completed_name)
    } else if ending.completed_level == 0 {
        "TUTORIAL CAVE COMPLETED!".into()
    } else {
        format!("LEVEL {} COMPLETED!", ending.completed_level)
    };
    ui.label(&heading, [32.0, 48.0], YELLOW);
    for (label, y) in [
        ("TIME  = ", 64.0),
        ("LOOT  = ", 80.0),
        ("KILLS = ", 96.0),
        ("MONEY = ", 112.0),
    ] {
        ui.label(label, [32.0, y], WHITE);
    }
    if ending.draw_loot >= 1 && !ending.is_loot {
        ui.label("NONE", [96.0, 80.0], WHITE);
    }
    if ending.draw_loot > -2 {
        let level = ElapsedSeconds(ending.level_time_ms / 1000);
        let total = ElapsedSeconds(ending.source_time_ms / 1000);
        ui.label(&format!("{level} / {total}"), [96.0, 64.0], WHITE);
    }
    if ending.draw_loot == 2 {
        if !ending.is_kills {
            ui.label("NONE", [96.0, 96.0], WHITE);
        }
        ui.label(
            &format!("${} / ${}", ending.money_count, game.player.money),
            [96.0, 112.0],
            WHITE,
        );
    }
}
