//! Authored opening, transition, ending, and game-over panels.
use spelunky_core::{
    Game, Vec2,
    ending::{EndingKind, EndingStage, EndingState},
    opening::OpeningKind,
};

use crate::{atlas::Atlas, renderer::DrawQuad, viewport::Viewport};

use super::{
    hud::{self, hub_value},
    primitives::{Panel, WHITE, YELLOW, centered_text_x, rect, translate_quads},
};

pub(super) struct Overlay<'a> {
    quads: &'a mut Vec<DrawQuad>,
    view: Viewport,
}

impl<'a> Overlay<'a> {
    pub(super) fn new(quads: &'a mut Vec<DrawQuad>, view: Viewport) -> Self {
        Self { quads, view }
    }

    fn authored(&mut self, draw: impl FnOnce(&mut Vec<DrawQuad>)) {
        let start = self.quads.len();
        draw(self.quads);
        translate_quads(&mut self.quads[start..], self.view.ui_origin());
    }

    fn fade(&mut self, opacity: f64) {
        rect(
            self.quads,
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
    let mut overlay = Overlay::new(quads, view);
    if let Some(ending) = cinematic {
        let fade = interpolate_fade(ending.previous_fade_level, ending.fade_level, alpha);
        match ending.stage {
            EndingStage::Landing | EndingStage::Summary => ending_summary(
                &mut overlay,
                atlas,
                ending.draw_status,
                ending.money_count,
                ending.source_time_ms,
                game.data.get("kills").copied().unwrap_or(0.0).max(0.0) as u32,
                game.data.get("damsels").copied().unwrap_or(0.0).max(0.0) as u32,
                ending.fade_out,
                fade,
            ),
            EndingStage::Credits => {
                overlay.authored(|quads| ending_credits(quads, atlas, ending.credits_page));
                if ending.fade_in || ending.fade_out {
                    overlay.fade(fade);
                }
            }
            EndingStage::Transition => {
                overlay.authored(|quads| transition_text(quads, atlas, game, ending));
            }
            _ => {}
        }
    } else {
        let [ox, oy] = view.ui_origin();
        // World-attached source HUD text retains world coordinates after panel translation.
        let panel_camera = Vec2::new(camera.x + f64::from(ox), camera.y + f64::from(oy));
        overlay.authored(|quads| hud::hud_in_view(quads, game, panel_camera, atlas, view));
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
                atlas,
                opening.draw_status,
                interpolate_fade(opening.previous_fade_level, opening.fade_level, alpha),
                &opening.lines,
            ),
            OpeningKind::Title => title_opening_overlay(
                &mut overlay,
                atlas,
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
    atlas: &Atlas,
    draw_status: i8,
    fade_level: f64,
    lines: &[String; 3],
) {
    // oIntro Draw places the story over the fade, so it remains legible while
    // the authored desert and travelling actor are still completely black.
    overlay.fade(fade_level);
    overlay.authored(|quads| {
        let mut ui = Panel::new(quads, atlas);
        for (index, value) in lines.iter().enumerate() {
            if draw_status > index as i8 {
                ui.centered(value, 100.0 + index as f32 * 16.0, WHITE);
            }
        }
    });
}

pub(super) fn title_opening_overlay(
    overlay: &mut Overlay<'_>,
    atlas: &Atlas,
    stage: u8,
    darkness: f64,
) {
    // oScreen Begin Step retains this alpha for the presentation credit too.
    let alpha = darkness.clamp(0.0, 1.0);
    if alpha > 0.0 {
        overlay.fade(alpha);
    }
    if stage == 1 {
        overlay.authored(|quads| {
            let mut ui = Panel::new(quads, atlas);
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
    let living_moon_finish =
        game.flags.contains("hub_moon") && game.data.get("timer").copied().unwrap_or(0.0) < 0.0;
    if game.state != spelunky_core::RunState::Dead && !living_moon_finish {
        return;
    }
    let challenge = ["hub_sun", "hub_moon", "hub_stars"]
        .iter()
        .any(|flag| game.flags.contains(*flag));
    if game.flags.contains("hub_moon") && game.data.get("timer").copied().unwrap_or(0.0) >= 0.0 {
        return;
    }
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
    if status > 0 {
        ui.heading(
            if challenge { "FINISHED!" } else { "GAME OVER" },
            [88.0, 48.0],
            YELLOW,
        );
    }
    if challenge {
        if status > 1 {
            let message = if highscore {
                "YOU SET A NEW RECORD!"
            } else {
                "BETTER LUCK NEXT TIME..."
            };
            ui.centered(message, 80.0, YELLOW);
        }
    } else {
        if status > 1 {
            ui.label("FINAL SCORE:", [88.0, 80.0], YELLOW);
        }
        if status > 2 {
            ui.heading(&format!("${money_count}"), [88.0, 88.0], WHITE);
            ui.centered(hint, 120.0, YELLOW);
        }
    }
}

/// Source oEnd3/oEndCustom Draw. Simulation owns every reveal and countup.
pub(super) fn ending_summary(
    overlay: &mut Overlay<'_>,
    atlas: &Atlas,
    status: u8,
    money: u32,
    source_time_ms: u64,
    kills: u32,
    saves: u32,
    fade_out: bool,
    fade: f64,
) {
    overlay.authored(|quads| {
        let mut ui = Panel::new(quads, atlas);
        if status > 0 {
            ui.heading("YOU MADE IT!", [64.0, 32.0], YELLOW);
        }
        if status > 1 {
            ui.label("FINAL SCORE:", [64.0, 64.0], YELLOW);
        }
        if status > 2 {
            ui.heading(&format!("${money}"), [64.0, 72.0], WHITE);
        }
        if status > 4 {
            let seconds = source_time_ms / 1000;
            ui.label("TIME: ", [64.0, 96.0], YELLOW);
            ui.label(
                &format!("{}:{:02}", seconds / 60, seconds % 60),
                [120.0, 96.0],
                WHITE,
            );
        }
        if status > 5 {
            ui.label("KILLS: ", [64.0, 104.0], YELLOW);
            ui.label(&kills.to_string(), [120.0, 104.0], WHITE);
        }
        if status > 6 {
            ui.label("SAVES: ", [64.0, 112.0], YELLOW);
            ui.label(&saves.to_string(), [120.0, 112.0], WHITE);
        }
    });
    if fade_out {
        overlay.fade(fade);
    }
    // The hero inscription draws after the black fade in the original event.
    if status == 8 {
        let message = "YOU SHALL BE REMEMBERED AS A HERO.";
        overlay.authored(|quads| {
            let mut ui = Panel::new(quads, atlas);
            ui.centered(message, 116.0, WHITE);
        });
    }
}

// Source opacity advances at 30 Hz. Only presentation reads the two actual
// snapshots; source alarms, stage changes and draw reveals stay authoritative.
fn interpolate_fade(previous: f64, current: f64, alpha: f64) -> f64 {
    previous + (current - previous) * alpha
}

/// Both source credits controllers use identical text, coordinates and fonts.
pub(super) fn ending_credits(quads: &mut Vec<DrawQuad>, atlas: &Atlas, page: u8) {
    let mut ui = Panel::new(quads, atlas);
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
            for (i, value) in [
                "ANNABELLE K.",
                "BENZIDO",
                "CHUTUP",
                "CORPUS",
                "GENERALVALTER",
                "GUERT",
                "GRAHAM GORING",
                "HAOWAN",
                "HIDEOUS",
                "INANE",
            ]
            .iter()
            .enumerate()
            {
                ui.label(value, [16.0, 24.0 + i as f32 * 8.0], WHITE);
            }
            for (i, value) in [
                "INCREPARE",
                "KAO",
                "MARK JOHNS",
                "MELLY",
                "PAUL ERES",
                "SUPER JOE",
                "TANTAN",
                "TEAM QUIGGAN",
                "TERRY",
                "XION",
                "ZAPHOS",
            ]
            .iter()
            .enumerate()
            {
                ui.label(value, [128.0, 24.0 + i as f32 * 8.0], WHITE);
            }
        }
        6 => {
            ui.label("THANKS FOR PLAYING!", [16.0, 16.0], YELLOW);
            ui.label("SEE YOU NEXT ADVENTURE!", [32.0, 32.0], WHITE);
        }
        _ => {}
    }
}

fn transition_text(quads: &mut Vec<DrawQuad>, atlas: &Atlas, game: &Game, ending: &EndingState) {
    let mut ui = Panel::new(quads, atlas);
    if let Some(tunnel) = game
        .world
        .entities
        .iter()
        .find(|entity| entity.alive && entity.engine_active && entity.object == "oTunnelMan")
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
                let remaining = game.data.get(key).copied().unwrap_or(0.0).max(0.0) as u32;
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
    } else if game.world.entities.iter().any(|entity| {
        entity.alive
            && entity.engine_active
            && entity.object == "oDamselKiss"
            && entity.value("kissed") != 0.0
    }) {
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
        let level = ending.level_time_ms / 1000;
        let total = ending.source_time_ms / 1000;
        ui.label(
            &format!(
                "{}:{:02} / {}:{:02}",
                level / 60,
                level % 60,
                total / 60,
                total % 60
            ),
            [96.0, 64.0],
            WHITE,
        );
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
