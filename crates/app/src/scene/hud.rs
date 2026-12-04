//! Campaign inventory and status, challenge counters, and the records room.
use spelunky_core::{Game, PlayerState, Vec2, catalog};

use crate::{atlas::Atlas, renderer::DrawQuad, viewport::Viewport};

use super::{
    carried_item::CarriedItemArt,
    primitives::{WHITE, YELLOW, centered_text_x, font, sprite, sprite_in_view, text},
};

pub(super) fn hub_value(game: &Game, key: &str) -> f64 {
    game.data
        .get(key)
        .copied()
        .filter(|value| value.is_finite())
        .unwrap_or(0.0)
        .max(0.0)
}

pub(super) fn hub_hud(
    quads: &mut Vec<DrawQuad>,
    game: &Game,
    camera: Vec2,
    atlas: &Atlas,
    view: Viewport,
) {
    let (challenge, first_icon, first_value, second_icon, second_value) =
        if game.flags.contains("hub_sun") {
            (
                "DAMSEL",
                "sHeart",
                game.player.health.max(0.0) as f64,
                "sDamselIcon",
                hub_value(game, "points"),
            )
        } else if game.flags.contains("hub_moon") {
            (
                "ARCHERY",
                "sHoopsIcon",
                hub_value(game, "baskets"),
                "sTimerIcon",
                hub_value(game, "timer"),
            )
        } else if game.flags.contains("hub_stars") {
            (
                "SHOTGUN",
                "sHeart",
                game.player.health.max(0.0) as f64,
                "sShopkeeperIcon",
                hub_value(game, "stars_kills"),
            )
        } else {
            ("", "", 0.0, "", 0.0)
        };
    if !challenge.is_empty() {
        let hud_start = quads.len();
        for (icon, value, x) in [
            (first_icon, first_value, 8.0),
            (second_icon, second_value, 64.0),
        ] {
            draw_counter(quads, atlas, icon, &(value as u32).to_string(), x);
        }
        // The countdown stays centered while the counters follow the viewport.
        anchor_to_view(&mut quads[hud_start..], view);
        let status = hub_value(game, "hub_draw_status") as u32;
        if status < 3 {
            let message = format!("{challenge} CHALLENGE BEGINS IN {}...", 3 - status);
            text(
                quads,
                atlas,
                &message,
                centered_text_x(message.len()),
                216.0,
                1.0,
                YELLOW,
            );
        }
        return;
    }
    if !game.flags.contains("hub_scores") {
        if game.flags.contains("hub_title")
            && game.player.data.get("hidden") != Some(&1.0)
            && game.player.pos.x < 256.0
            && game.camera.x <= 1.0
        {
            let message = "WELCOME TO THE SHORTCUT HOUSE!";
            text(
                quads,
                atlas,
                message,
                centered_text_x(message.len()) - camera.x as f32,
                224.0 - camera.y as f32,
                1.0,
                WHITE,
            );
        }
        return;
    }
    let text_in_scores_room =
        |quads: &mut Vec<DrawQuad>, label: &str, x: f32, y: f32, scale: f32, color| {
            text(
                quads,
                atlas,
                label,
                x - camera.x as f32,
                y - camera.y as f32,
                scale,
                color,
            );
        };
    if game.player.pos.y < 156.0 {
        text_in_scores_room(quads, "SECRET CHALLENGES", 144.0, 32.0, 1.0, YELLOW);
        for (label, key, y) in [
            ("SUN", "best_mini1", 48.0),
            ("MOON", "best_mini2", 64.0),
            ("STARS", "best_mini3", 80.0),
        ] {
            text_in_scores_room(
                quads,
                &format!("{:<7}{}", format!("{label}:"), hub_value(game, key) as u32),
                128.0,
                y,
                1.0,
                WHITE,
            );
        }
        let (title, flag, detail): (&str, &str, &[&str]) = if game.player.pos.y < 64.0 {
            (
                "SUN ROOM",
                "unlock_sun",
                &[
                    "KEEP YOURSELF AND",
                    "THE DAMSEL ALIVE",
                    "FOR AS LONG AS",
                    "POSSIBLE!",
                ],
            )
        } else if game.player.pos.y < 96.0 {
            (
                "MOON ROOM",
                "unlock_moon",
                &["SHOOT THE MOVING", "TARGETS WITH YOUR", "BOW AND ARROWS!"],
            )
        } else if game.player.pos.y < 128.0 {
            (
                "STARS ROOM",
                "unlock_stars",
                &[
                    "KILL AS MANY ANGRY",
                    "SHOPKEEPS AS YOU CAN",
                    "BEFORE THEY GET YOU!",
                ],
            )
        } else {
            ("CHANGING ROOM", "unlock_damsel", &["LADY IN RED..."])
        };
        text_in_scores_room(
            quads,
            title,
            if flag == "unlock_damsel" {
                160.0
            } else {
                168.0
            },
            96.0,
            1.0,
            YELLOW,
        );
        if game.flags.contains(flag) && !game.flags.contains("hub_records_erased") {
            for (line, value) in detail.iter().enumerate() {
                text_in_scores_room(quads, value, 128.0, 112.0 + line as f32 * 16.0, 1.0, WHITE);
            }
        } else {
            text_in_scores_room(quads, "LOCKED.", 128.0, 112.0, 1.0, WHITE);
        }
    } else {
        text_in_scores_room(quads, "TOP DEFILERS", 160.0, 32.0, 1.0, YELLOW);
        for (label, key, y) in [
            ("MONEY", "best_money", 48.0),
            ("KILLS", "best_kills", 64.0),
            ("SAVES", "best_saves", 80.0),
        ] {
            text_in_scores_room(
                quads,
                &format!("{:<8}{}", format!("{label}:"), hub_value(game, key) as u64),
                128.0,
                y,
                1.0,
                WHITE,
            );
        }
        let seconds = hub_value(game, "best_time") as u64;
        if hub_value(game, "total_wins") > 0.0 {
            text_in_scores_room(
                quads,
                &format!("TIME:   {}:{:02}", seconds / 60, seconds % 60),
                128.0,
                96.0,
                1.0,
                WHITE,
            );
        }
        text_in_scores_room(quads, "STATISTICS", 168.0, 112.0, 1.0, YELLOW);
        for (label, key, y) in [
            ("PLAYS", "total_plays", 128.0),
            ("DEATHS", "total_deaths", 144.0),
            ("WINS", "total_wins", 160.0),
        ] {
            text_in_scores_room(
                quads,
                &format!("{:<8}{}", format!("{label}:"), hub_value(game, key) as u64),
                128.0,
                y,
                1.0,
                WHITE,
            );
        }
        let clear_button = game.world.entities.iter().find(|entity| {
            entity.alive && entity.engine_active && entity.object == "oButtonHighscore"
        });
        let block = game
            .world
            .entities
            .iter()
            .filter(|entity| {
                entity.alive && entity.engine_active && catalog::is_a(&entity.object, "oPushBlock")
            })
            .min_by(|left, right| {
                left.pos
                    .distance(Vec2::new(160.0, 240.0))
                    .total_cmp(&right.pos.distance(Vec2::new(160.0, 240.0)))
            });
        if clear_button.is_some_and(|button| button.value("pushed") == 0.0)
            && block.is_some_and(|block| block.pos.x > 160.0)
        {
            let message = "THIS WILL CLEAR EVERYTHING!";
            text_in_scores_room(
                quads,
                message,
                centered_text_x(message.len()),
                216.0,
                1.0,
                YELLOW,
            );
        }
    }
}

#[cfg(test)]
pub(super) fn hud(quads: &mut Vec<DrawQuad>, game: &Game, camera: Vec2, atlas: &Atlas) {
    hud_in_view(quads, game, camera, atlas, Viewport::canonical());
}

// Old saves can be drawn before their first migration Step. This is the same
// read-only, whitelist-only inference as the pre-dispatch migration; reserved
// Bomb/Rope and unsupported actor types never imply a remembered weapon.
fn inventory_art(game: &Game) -> Option<&'static CarriedItemArt> {
    if !game.player.pickup_item_type.is_empty() {
        return CarriedItemArt::by_type(&game.player.pickup_item_type);
    }
    let held = game.player.held.and_then(|id| game.world.entity(id))?;
    if !held.held || held.value("stashed") != 0.0 {
        return None;
    }
    CarriedItemArt::by_object(&held.object)
}

pub(super) fn hud_in_view(
    quads: &mut Vec<DrawQuad>,
    game: &Game,
    camera: Vec2,
    atlas: &Atlas,
    view: Viewport,
) {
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
        hub_hud(quads, game, camera, atlas, view);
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
    // Original Classic HUD positions and 16-pixel bitmap font.
    let status_start = quads.len();
    for (icon, value, x) in [
        ("sHeart", player.health.max(0.0).to_string(), 8.0),
        (
            if player.has("Paste") {
                "sStickyBombIcon"
            } else {
                "sBombIcon"
            },
            player.bombs.to_string(),
            64.0,
        ),
        ("sRopeIcon", player.ropes.to_string(), 120.0),
        ("sDollarSign", player.money.to_string(), 176.0),
    ] {
        draw_counter(quads, atlas, icon, &value, x);
    }
    anchor_to_view(&mut quads[status_start..], view);
    if player.has("Compass") {
        draw_compass(quads, game, camera, atlas, view);
    }
    draw_inventory(quads, game, atlas, view);
}

fn draw_compass(
    quads: &mut Vec<DrawQuad>,
    game: &Game,
    camera: Vec2,
    atlas: &Atlas,
    view: Viewport,
) {
    let [ox, oy] = view.ui_origin();
    // World exits are stored at the 16x16 door center. Classic's global
    // exitX/exitY and compass Draw use the door's top-left tile origin.
    let exit_x = (game.world.exit.x - 8.0 - camera.x) as f32 + ox;
    let exit_y = (game.world.exit.y - 8.0 - camera.y) as f32 + oy;
    let below_view = exit_y > view.height;
    let direction = if below_view {
        if exit_x < 0.0 {
            "LL"
        } else if exit_x > view.width - 16.0 {
            "LR"
        } else {
            "Down"
        }
    } else if exit_x < 0.0 {
        "Left"
    } else if exit_x > view.width - 16.0 {
        "Right"
    } else {
        ""
    };
    // scrDrawHUD uses smaller occupied artwork during source messages.
    // Both variants retain their original 16-pixel sprite geometry.
    let name = if direction.is_empty() {
        String::new()
    } else {
        format!(
            "sCompass{}{direction}",
            if game
                .data
                .get("source_message_begin_timer")
                .or_else(|| game.data.get("message_timer"))
                .copied()
                .unwrap_or(0.0)
                > 0.0
            {
                "Small"
            } else {
                ""
            }
        )
    };
    let start = quads.len();
    sprite_in_view(
        quads,
        atlas,
        &name,
        0.0,
        exit_x.clamp(0.0, view.width - 16.0),
        if below_view {
            view.height - 16.0
        } else {
            exit_y
        },
        false,
        WHITE,
        view,
    );
    anchor_to_view(&mut quads[start..], view);
}

fn draw_inventory(quads: &mut Vec<DrawQuad>, game: &Game, atlas: &Atlas, view: Viewport) {
    let player = &game.player;
    let inventory_start = quads.len();
    sprite(quads, atlas, "sHoldItemIcon", 0.0, 8.0, 24.0, false, WHITE);
    // Canonical scrDrawHUD reads the remembered type, including while a
    // Bomb/Rope reservation occupies the hand. Actor frames/facing do not apply.
    let item = inventory_art(game);
    if let Some(item) = item {
        sprite(
            quads,
            atlas,
            item.hud_sprite(),
            0.0,
            16.0,
            32.0,
            false,
            WHITE,
        );
    }
    let mut x = 28.0;
    for name in [
        "UdjatEye",
        "Ankh",
        "Crown",
        "Kapala",
        "Spectacles",
        "Gloves",
        "Mitt",
        "SpringShoes",
        "SpikeShoes",
        "Cape",
        "Jetpack",
        "Compass",
        "Parachute",
    ] {
        let spaced = match name {
            "SpringShoes" => "Spring Shoes",
            "SpikeShoes" => "Spike Shoes",
            "UdjatEye" => "Udjat Eye",
            "Gloves" => "Climbing Gloves",
            _ => name,
        };
        if player.has(name) || player.has(spaced) {
            let frame = if name == "Kapala" {
                let blood = game.data.get("bloodLevel").copied().unwrap_or(0.0);
                if blood == 0.0 {
                    0.0
                } else if blood <= 2.0 {
                    1.0
                } else if blood <= 4.0 {
                    2.0
                } else if blood <= 6.0 {
                    3.0
                } else if blood <= 8.0 {
                    4.0
                } else {
                    // The source still advances the equipment slot if no
                    // Kapala frame matches (natural collection resets at 9).
                    x += 20.0;
                    continue;
                }
            } else {
                0.0
            };
            sprite(
                quads,
                atlas,
                &if name == "UdjatEye" && game.flags.contains("udjat_blink") {
                    "sUdjatEyeIcon2".into()
                } else {
                    format!("s{name}Icon")
                },
                frame,
                x,
                24.0,
                false,
                WHITE,
            );
            x += 20.0;
        }
    }
    // Source bow HUD displays ammunition, not the animated world bow's charge.
    if item.is_some_and(|item| item.item_type == "Bow") {
        let mut arrows = game.data.get("arrows").copied().unwrap_or(0.0);
        while arrows > 0.0 {
            sprite(quads, atlas, "sArrowIcon", 0.0, x, 24.0, false, WHITE);
            x += 4.0;
            arrows -= 1.0;
        }
    }
    let collect = game.data.get("collect").copied().unwrap_or(0.0);
    if collect > 0.0 {
        text(
            quads,
            atlas,
            &format!("+{collect}"),
            176.0,
            24.0,
            1.0,
            YELLOW,
        );
    }
    anchor_to_view(&mut quads[inventory_start..], view);
}

fn draw_counter(quads: &mut Vec<DrawQuad>, atlas: &Atlas, icon: &str, value: &str, x: f32) {
    sprite(quads, atlas, icon, 0.0, x, 8.0, false, WHITE);
    font(quads, atlas, value, x + 16.0, 8.0, 1.0, WHITE, "sFont");
}

// Counteract the authored panel offset for HUD elements already in view coordinates.
fn anchor_to_view(quads: &mut [DrawQuad], view: Viewport) {
    let [x, y] = view.ui_origin();
    for quad in quads {
        quad.rect[0] -= x;
        quad.rect[1] -= y;
    }
}
