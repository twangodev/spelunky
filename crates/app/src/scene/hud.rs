//! Campaign inventory and status, challenge counters, and the records room.
use spelunky_core::{Game, PlayerState, Vec2, catalog, items};

use crate::viewport::Viewport;
#[cfg(test)]
use crate::{atlas::Atlas, renderer::DrawQuad};

use super::primitives::{ElapsedSeconds, Panel, Sprites, WHITE, YELLOW, centered_text_x};

pub(super) fn hub_value(game: &Game, key: &str) -> f64 {
    let value = game.value(key);
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

pub(super) fn challenge(game: &Game) -> Option<(&str, &str, &str, &str)> {
    [
        ("hub_sun", "DAMSEL", "sDamselIcon", "points"),
        ("hub_moon", "ARCHERY", "sTimerIcon", "timer"),
        ("hub_stars", "SHOTGUN", "sShopkeeperIcon", "stars_kills"),
    ]
    .into_iter()
    .find(|(flag, ..)| game.flags.contains(*flag))
}

pub(super) fn hub_hud(room: &mut Panel<'_>, game: &Game, camera: Vec2, view: Viewport) {
    if let Some((flag, title, icon, key)) = challenge(game) {
        room.anchored_hud(view, |panel| {
            if flag == "hub_moon" {
                panel.counter(0, "sHoopsIcon", hub_value(game, "baskets") as u32);
            } else {
                panel.counter(0, "sHeart", game.player.health.max(0.0) as u32);
            }
            panel.counter(1, icon, hub_value(game, key) as u32);
        });
        let status = hub_value(game, "hub_draw_status") as u32;
        if status < 3 {
            let message = format!("{title} CHALLENGE BEGINS IN {}...", 3 - status);
            room.centered(&message, 216.0, YELLOW);
        }
        return;
    }
    let mut room_label = |value: &str, [x, y]: [f32; 2], color| {
        room.label(value, [x - camera.x as f32, y - camera.y as f32], color);
    };
    if !game.flags.contains("hub_scores") {
        if game.flags.contains("hub_title")
            && game.player.value("hidden") != 1.0
            && game.player.pos.x < 256.0
            && game.camera.x <= 1.0
        {
            let message = "WELCOME TO THE SHORTCUT HOUSE!";
            room_label(message, [centered_text_x(message.len()), 224.0], WHITE);
        }
        return;
    }
    if game.player.pos.y < 156.0 {
        room_label("SECRET CHALLENGES", [144.0, 32.0], YELLOW);
        for (label, key, y) in [
            ("SUN:", "best_mini1", 48.0),
            ("MOON:", "best_mini2", 64.0),
            ("STARS:", "best_mini3", 80.0),
        ] {
            let value = hub_value(game, key) as u32;
            room_label(&format!("{label:<7}{value}"), [128.0, y], WHITE);
        }
        let (title, title_x, flag, detail) = if game.player.pos.y < 64.0 {
            (
                "SUN ROOM",
                168.0,
                "unlock_sun",
                "KEEP YOURSELF AND\nTHE DAMSEL ALIVE\nFOR AS LONG AS\nPOSSIBLE!",
            )
        } else if game.player.pos.y < 96.0 {
            (
                "MOON ROOM",
                168.0,
                "unlock_moon",
                "SHOOT THE MOVING\nTARGETS WITH YOUR\nBOW AND ARROWS!",
            )
        } else if game.player.pos.y < 128.0 {
            (
                "STARS ROOM",
                168.0,
                "unlock_stars",
                "KILL AS MANY ANGRY\nSHOPKEEPS AS YOU CAN\nBEFORE THEY GET YOU!",
            )
        } else {
            ("CHANGING ROOM", 160.0, "unlock_damsel", "LADY IN RED...")
        };
        room_label(title, [title_x, 96.0], YELLOW);
        let unlocked = game.flags.contains(flag) && !game.flags.contains("hub_records_erased");
        let description = if unlocked { detail } else { "LOCKED." };
        for (line, value) in description.lines().enumerate() {
            room_label(value, [128.0, 112.0 + line as f32 * 16.0], WHITE);
        }
    } else {
        let record = |label: &str, key| format!("{label:<8}{}", hub_value(game, key) as u64);
        room_label("TOP DEFILERS", [160.0, 32.0], YELLOW);
        for (label, key, y) in [
            ("MONEY:", "best_money", 48.0),
            ("KILLS:", "best_kills", 64.0),
            ("SAVES:", "best_saves", 80.0),
        ] {
            room_label(&record(label, key), [128.0, y], WHITE);
        }
        if hub_value(game, "total_wins") > 0.0 {
            let best = ElapsedSeconds(hub_value(game, "best_time") as u64);
            room_label(&format!("TIME:   {best}"), [128.0, 96.0], WHITE);
        }
        room_label("STATISTICS", [168.0, 112.0], YELLOW);
        for (label, key, y) in [
            ("PLAYS:", "total_plays", 128.0),
            ("DEATHS:", "total_deaths", 144.0),
            ("WINS:", "total_wins", 160.0),
        ] {
            room_label(&record(label, key), [128.0, y], WHITE);
        }
        let clear_button =
            super::active_entities(game).find(|entity| entity.object == "oButtonHighscore");
        let block = super::active_entities(game)
            .filter(|entity| catalog::is_a(&entity.object, "oPushBlock"))
            .min_by(|left, right| {
                left.pos
                    .distance(Vec2::new(160.0, 240.0))
                    .total_cmp(&right.pos.distance(Vec2::new(160.0, 240.0)))
            });
        if clear_button.is_some_and(|button| button.value("pushed") == 0.0)
            && block.is_some_and(|block| block.pos.x > 160.0)
        {
            let message = "THIS WILL CLEAR EVERYTHING!";
            room_label(message, [centered_text_x(message.len()), 216.0], YELLOW);
        }
    }
}

#[cfg(test)]
pub(super) fn hud(quads: &mut Vec<DrawQuad>, game: &Game, camera: Vec2, atlas: &Atlas) {
    hud_in_view(
        &mut Panel::new(quads, atlas),
        game,
        camera,
        Viewport::canonical(),
    );
}

pub(super) fn hud_in_view(ui: &mut Panel<'_>, game: &Game, camera: Vec2, view: Viewport) {
    if game.opening.as_ref().is_some_and(|opening| {
        opening.kind == spelunky_core::opening::OpeningKind::Intro || !opening.player_present
    }) {
        return;
    }
    // oPlayer1's death handler clears global.drawHUD while the corpse and
    // surrounding actors continue to simulate behind the game-over text.
    if game.player.state == PlayerState::Dead {
        return;
    }
    if game.flags.contains("hub") {
        hub_hud(ui, game, camera, view);
        return;
    }
    // scrDrawHUD is gated by global.drawHUD independently of the player's
    // death state. Ghost/ManTrap collisions clear this flag before the same
    // room Draw runs, one simulation tick before the host marks the run dead.
    if game
        .data
        .get("draw_hud")
        .or_else(|| game.data.get("drawHUD"))
        .is_some_and(|draw_hud| *draw_hud == 0.0)
    {
        return;
    }
    let player = &game.player;
    let bomb_icon = if player.has("Paste") {
        "sStickyBombIcon"
    } else {
        "sBombIcon"
    };
    ui.anchored_hud(view, |panel| {
        panel.counter(0, "sHeart", player.health.max(0.0));
        panel.counter(1, bomb_icon, player.bombs);
        panel.counter(2, "sRopeIcon", player.ropes);
        panel.counter(3, "sDollarSign", player.money);
        if player.has("Compass") {
            draw_compass(panel, game, camera, view);
        }
        draw_inventory(panel, game);
    });
}

fn draw_compass(panel: &mut Panel<'_>, game: &Game, camera: Vec2, view: Viewport) {
    let [ox, oy] = view.ui_origin();
    // World exits are stored at the 16x16 door center. Classic's global
    // exitX/exitY and compass Draw use the door's top-left tile origin.
    let exit_x = (game.world.exit.x - 8.0 - camera.x) as f32 + ox;
    let exit_y = (game.world.exit.y - 8.0 - camera.y) as f32 + oy;
    let below_view = exit_y > view.height;
    let right = view.width - 16.0;
    // scrDrawHUD uses smaller artwork during messages, with the same 16px geometry.
    let (regular, small) = match (exit_x, below_view) {
        (x, true) if x < 0.0 => ("sCompassLL", "sCompassSmallLL"),
        (x, true) if x > right => ("sCompassLR", "sCompassSmallLR"),
        (_, true) => ("sCompassDown", "sCompassSmallDown"),
        (x, false) if x < 0.0 => ("sCompassLeft", "sCompassSmallLeft"),
        (x, false) if x > right => ("sCompassRight", "sCompassSmallRight"),
        _ => return,
    };
    let message_active = game
        .data
        .get("source_message_begin_timer")
        .or_else(|| game.data.get("message_timer"))
        .is_some_and(|&timer| timer > 0.0);
    let name = if message_active { small } else { regular };
    let x = exit_x.clamp(0.0, right);
    let y = if below_view {
        view.height - 16.0
    } else {
        exit_y
    };
    Sprites {
        atlas: panel.atlas,
        view,
    }
    .draw(panel.quads, name, 0.0, [x, y]);
}

fn draw_inventory(panel: &mut Panel<'_>, game: &Game) {
    let player = &game.player;
    panel.icon("sHoldItemIcon", 0.0, [8.0, 24.0]);
    // Canonical scrDrawHUD reads the remembered type, including while a
    // Bomb/Rope reservation occupies the hand. Actor frames/facing do not apply.
    let item = items::inventory_object(game);
    let icon = match item {
        Some("oBow") => Some("sBowDisp"),
        _ => item.and_then(catalog::sprite),
    };
    if let Some(icon) = icon {
        panel.icon(icon, 0.0, [16.0, 32.0]);
    }
    const KAPALA_ICON: &str = "sKapalaIcon";
    let eye_icon = if game.flags.contains("udjat_blink") {
        "sUdjatEyeIcon2"
    } else {
        "sUdjatEyeIcon"
    };
    let slots: &[(&[&str], &str)] = &[
        (&["UdjatEye", "Udjat Eye"], eye_icon),
        (&["Ankh"], "sAnkhIcon"),
        (&["Crown"], "sCrownIcon"),
        (&["Kapala"], KAPALA_ICON),
        (&["Spectacles"], "sSpectaclesIcon"),
        (&["Gloves", "Climbing Gloves"], "sGlovesIcon"),
        (&["Mitt"], "sMittIcon"),
        (&["SpringShoes", "Spring Shoes"], "sSpringShoesIcon"),
        (&["SpikeShoes", "Spike Shoes"], "sSpikeShoesIcon"),
        (&["Cape"], "sCapeIcon"),
        (&["Jetpack"], "sJetpackIcon"),
        (&["Compass"], "sCompassIcon"),
        (&["Parachute"], "sParachuteIcon"),
    ];
    let mut x = 28.0;
    for &(names, icon) in slots {
        if !names.iter().any(|name| player.has(name)) {
            continue;
        }
        // Even an out-of-range Kapala fill occupies its equipment slot.
        let slot = x;
        x += 20.0;
        let frame = if icon == KAPALA_ICON {
            match game.value("bloodLevel") {
                0.0 => 0.0,
                ..=2.0 => 1.0,
                ..=4.0 => 2.0,
                ..=6.0 => 3.0,
                ..=8.0 => 4.0,
                _ => continue,
            }
        } else {
            0.0
        };
        panel.icon(icon, frame, [slot, 24.0]);
    }
    // Source bow HUD displays ammunition, not the animated world bow's charge.
    if item == Some("oBow") {
        let mut arrows = game.value("arrows");
        while arrows > 0.0 {
            panel.icon("sArrowIcon", 0.0, [x, 24.0]);
            x += 4.0;
            arrows -= 1.0;
        }
    }
    let collect = game.value("collect");
    if collect > 0.0 {
        panel.label(&format!("+{collect}"), [176.0, 24.0], YELLOW);
    }
}

impl Panel<'_> {
    fn counter(&mut self, slot: u8, icon: &str, value: impl ToString) {
        let x = 8.0 + f32::from(slot) * 56.0;
        self.icon(icon, 0.0, [x, 8.0]);
        self.heading(&value.to_string(), [x + 16.0, 8.0], WHITE);
    }

    fn anchored_hud(&mut self, view: Viewport, draw: impl FnOnce(&mut Self)) {
        // Cancel the authored panel offset for the HUD that follows the viewport.
        self.translated(view.ui_origin().map(|v| -v), draw);
    }
}
