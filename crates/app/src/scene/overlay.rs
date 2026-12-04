//! Authored opening, transition, ending, and game-over panels.
use spelunky_core::{
    Game, Vec2,
    ending::{EndingKind, EndingStage, EndingState},
    opening::OpeningKind,
};

use crate::{atlas::Atlas, renderer::DrawQuad, viewport::Viewport};

use super::{
    hud::{self, hub_value},
    primitives::{WHITE, YELLOW, centered_text_x, font, rect, text},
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
        let [x, y] = self.view.ui_origin();
        for quad in &mut self.quads[start..] {
            quad.rect[0] += x;
            quad.rect[1] += y;
        }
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
    for (value, y, color) in [
        (first, 216.0, WHITE),
        (second, 224.0, if tutorial { WHITE } else { YELLOW }),
    ] {
        text(
            quads,
            atlas,
            value,
            centered_text_x(value.chars().count()),
            y,
            1.0,
            color,
        );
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
        for (index, value) in lines.iter().enumerate() {
            if draw_status > index as i8 {
                text(
                    quads,
                    atlas,
                    value,
                    centered_text_x(value.chars().count()),
                    100.0 + index as f32 * 16.0,
                    1.0,
                    WHITE,
                );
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
            text(
                quads,
                atlas,
                "DEREK YU PRESENTS",
                88.0,
                48.0,
                1.0,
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
    if status > 0 {
        font(
            quads,
            atlas,
            if challenge { "FINISHED!" } else { "GAME OVER" },
            88.0,
            48.0,
            1.0,
            YELLOW,
            "sFont",
        );
    }
    if challenge {
        if status > 1 {
            let message = if highscore {
                "YOU SET A NEW RECORD!"
            } else {
                "BETTER LUCK NEXT TIME..."
            };
            text(
                quads,
                atlas,
                message,
                centered_text_x(message.len()),
                80.0,
                1.0,
                YELLOW,
            );
        }
    } else {
        if status > 1 {
            text(quads, atlas, "FINAL SCORE:", 88.0, 80.0, 1.0, YELLOW);
        }
        if status > 2 {
            font(
                quads,
                atlas,
                &format!("${money_count}"),
                88.0,
                88.0,
                1.0,
                WHITE,
                "sFont",
            );
            text(
                quads,
                atlas,
                hint,
                centered_text_x(hint.chars().count()),
                120.0,
                1.0,
                YELLOW,
            );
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
        if status > 0 {
            font(
                quads,
                atlas,
                "YOU MADE IT!",
                64.0,
                32.0,
                1.0,
                YELLOW,
                "sFont",
            );
        }
        if status > 1 {
            text(quads, atlas, "FINAL SCORE:", 64.0, 64.0, 1.0, YELLOW);
        }
        if status > 2 {
            font(
                quads,
                atlas,
                &format!("${money}"),
                64.0,
                72.0,
                1.0,
                WHITE,
                "sFont",
            );
        }
        if status > 4 {
            let seconds = source_time_ms / 1000;
            text(quads, atlas, "TIME: ", 64.0, 96.0, 1.0, YELLOW);
            text(
                quads,
                atlas,
                &format!("{}:{:02}", seconds / 60, seconds % 60),
                120.0,
                96.0,
                1.0,
                WHITE,
            );
        }
        if status > 5 {
            text(quads, atlas, "KILLS: ", 64.0, 104.0, 1.0, YELLOW);
            text(quads, atlas, &kills.to_string(), 120.0, 104.0, 1.0, WHITE);
        }
        if status > 6 {
            text(quads, atlas, "SAVES: ", 64.0, 112.0, 1.0, YELLOW);
            text(quads, atlas, &saves.to_string(), 120.0, 112.0, 1.0, WHITE);
        }
    });
    if fade_out {
        overlay.fade(fade);
    }
    // The hero inscription draws after the black fade in the original event.
    if status == 8 {
        let message = "YOU SHALL BE REMEMBERED AS A HERO.";
        overlay.authored(|quads| {
            text(
                quads,
                atlas,
                message,
                centered_text_x(message.len()),
                116.0,
                1.0,
                WHITE,
            );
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
    let mut line = |value: &str, x: f32, y: f32, yellow: bool| {
        text(
            quads,
            atlas,
            value,
            x,
            y,
            1.0,
            if yellow { YELLOW } else { WHITE },
        );
    };
    match page {
        1 => font(quads, atlas, "SPELUNKY", 16.0, 16.0, 1.0, YELLOW, "sFont"),
        2 => {
            line("A GAME BY", 16.0, 16.0, true);
            line("DEREK YU", 64.0, 32.0, false);
        }
        3 => {
            line("PLATFORM ENGINE", 16.0, 16.0, true);
            line("MARTIN PIECYK", 16.0, 24.0, false);
            line("SOUND EFFECTS MADE USING", 16.0, 40.0, true);
            line("DR PETTER'S SFXR", 16.0, 48.0, false);
            line("SCREEN SCALING CODE", 16.0, 64.0, true);
            line("CHEVYRAY", 16.0, 72.0, false);
        }
        4 => {
            line("MUSIC BY", 16.0, 16.0, true);
            line("GEORGE BUZINKAI", 32.0, 32.0, false);
            line("JONATHAN PERRY", 32.0, 48.0, false);
        }
        5 => {
            line("BETA TESTING BY", 16.0, 16.0, true);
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
                line(value, 16.0, 24.0 + i as f32 * 8.0, false);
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
                line(value, 128.0, 24.0 + i as f32 * 8.0, false);
            }
        }
        6 => {
            line("THANKS FOR PLAYING!", 16.0, 16.0, true);
            line("SEE YOU NEXT ADVENTURE!", 32.0, 32.0, false);
        }
        _ => {}
    }
}

fn transition_text(quads: &mut Vec<DrawQuad>, atlas: &Atlas, game: &Game, ending: &EndingState) {
    let mut centered = |value: &str, y: f32, color| {
        text(
            quads,
            atlas,
            value,
            centered_text_x(value.len()),
            y,
            1.0,
            color,
        );
    };
    if let Some(tunnel) = game
        .world
        .entities
        .iter()
        .find(|entity| entity.alive && entity.engine_active && entity.object == "oTunnelMan")
    {
        match tunnel.value("talk") as u8 {
            1 => {
                centered("HEY THERE! I'M THE TUNNEL MAN!", 208.0, WHITE);
                centered("I DIG SHORTCUTS.", 216.0, WHITE);
            }
            2 => {
                centered("CAN YOU LEND ME A LITTLE MONEY?", 208.0, WHITE);
                let key = if matches!(game.world.name.as_str(), "rTransition1x" | "rTransition3x") {
                    "tunnel1"
                } else {
                    "tunnel2"
                };
                let remaining = game.data.get(key).copied().unwrap_or(0.0).max(0.0) as u32;
                let request = format!("I NEED ${remaining} FOR A NEW SHORTCUT.");
                centered(&request, 216.0, WHITE);
                // Source aligns the donation amount with the request, rather
                // than centering the shorter amount independently.
                text(
                    quads,
                    atlas,
                    &format!("DONATE: {}", tunnel.value("donate") as u32),
                    centered_text_x(request.len()),
                    224.0,
                    1.0,
                    YELLOW,
                );
            }
            3 => centered("THANKS! YOU WON'T REGRET IT!", 216.0, WHITE),
            4 => centered("I'LL NEVER GET THIS SHORTCUT BUILT!", 216.0, WHITE),
            5 => centered("ONE SHORTCUT, COMING UP!", 216.0, WHITE),
            _ => {}
        }
    } else if game.world.entities.iter().any(|entity| {
        entity.alive
            && entity.engine_active
            && entity.object == "oDamselKiss"
            && entity.value("kissed") != 0.0
    }) {
        centered("MY HERO!", 216.0, WHITE);
    }
    let heading = if !ending.completed_name.is_empty() {
        format!("{} COMPLETED!", ending.completed_name)
    } else if ending.completed_level == 0 {
        "TUTORIAL CAVE COMPLETED!".into()
    } else {
        format!("LEVEL {} COMPLETED!", ending.completed_level)
    };
    text(quads, atlas, &heading, 32.0, 48.0, 1.0, YELLOW);
    for (label, y) in [
        ("TIME  = ", 64.0),
        ("LOOT  = ", 80.0),
        ("KILLS = ", 96.0),
        ("MONEY = ", 112.0),
    ] {
        text(quads, atlas, label, 32.0, y, 1.0, WHITE);
    }
    if ending.draw_loot >= 1 && !ending.is_loot {
        text(quads, atlas, "NONE", 96.0, 80.0, 1.0, WHITE);
    }
    if ending.draw_loot > -2 {
        let level = ending.level_time_ms / 1000;
        let total = ending.source_time_ms / 1000;
        text(
            quads,
            atlas,
            &format!(
                "{}:{:02} / {}:{:02}",
                level / 60,
                level % 60,
                total / 60,
                total % 60
            ),
            96.0,
            64.0,
            1.0,
            WHITE,
        );
    }
    if ending.draw_loot == 2 {
        if !ending.is_kills {
            text(quads, atlas, "NONE", 96.0, 96.0, 1.0, WHITE);
        }
        text(
            quads,
            atlas,
            &format!("${} / ${}", ending.money_count, game.player.money),
            96.0,
            112.0,
            1.0,
            WHITE,
        );
    }
}
