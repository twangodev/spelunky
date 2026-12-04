//! Room Create and the oGame and oLevel callbacks that run once per source tick.

use super::game_over;
use crate::model::{Area, Game, InputFrame, Vec2};

/// Alarm callback after the canonical dispatcher has decremented Game.alarms.
pub(crate) fn game_alarm(game: &mut Game, index: usize) {
    match index {
        2 => {
            let on = !game.flags.remove("udjat_blink");
            if on {
                game.flags.insert("udjat_blink".into());
            }
            if game.player.has("UdjatEye") {
                game.sound(if on { "sndBlink1" } else { "sndBlink2" }, game.player.pos);
            }
        }
        _ => game_over::reveal_alarm(game, index),
    }
}

/// oGame Step (resource318) observes the independent dead flag before Player319.
pub(crate) fn game_step(game: &mut Game, _input: &InputFrame) {
    update_udjat_alarm(game);
    game_over::advance_reveal(game);
    if game.is_level() {
        ghost_step(game);
    }
}

fn update_udjat_alarm(game: &mut Game) {
    let market = game
        .world
        .entities
        .iter()
        .filter(|e| e.alive && e.engine_active && crate::catalog::is_a(&e.object, "oXMarket"))
        .map(|e| {
            // oGame executes this query inside with oPlayer1. The receiver
            // is Player's cached envelope, not Game's origin or mask.
            crate::world_events::mask_distance(
                game.player.collision_mask().point_bounds(),
                e.collision_mask().point_bounds(),
            )
            .min(1_000_000.0)
        })
        .min_by(f64::total_cmp);
    if let Some(distance) = market.filter(|_| game.player.engine_active) {
        // The canonical alarm setter converts its real value using x87's
        // default nearest-even integer mode, rather than truncating it.
        let distance = distance.max(4.).round_ties_even() as i32;
        if game.alarms[2] < 1 || distance < game.alarms[2] {
            game.alarms[2] = distance;
        }
    } else if market.is_none() {
        game.flags.remove("udjat_blink");
    }
}

/// Source room Create work must run before inactive instances are partitioned.
/// The host clears this marker in reset_position for every new authored world.
pub(crate) fn initialize_level(game: &mut Game) {
    if game.flags.contains("hub") || game.data.contains_key("progression_initialized") {
        return;
    }
    game.data.insert("progression_initialized".into(), 1.);
    game.data
        .insert("progression_level".into(), game.world.level as f64);
    game.flags.remove("ghost_exists");
    game.flags.remove("ghost_warning");
    crate::music::room_create(game);
    game.data.insert("udjat_blink_counter".into(), 0.);
    if game.world.dark {
        game.flags.insert("had_dark_level".into());
    }
    if game.world.tiles.iter().any(|t| t.object == "oMoai")
        || game
            .world
            .entities
            .iter()
            .any(|e| e.alive && e.object == "oMoai")
    {
        game.flags.insert("made_moai".into());
    }
    if game.world.name == "Black Market" {
        game.flags.insert("made_black_market".into());
    }
    if game.flags.contains("murderer") || game.data.get("thiefLevel").copied().unwrap_or(0.) > 0. {
        // scrInitLevel's with(oExit) visits every freshly created ordinary
        // exit, even when a keeper already occupies it. oXGold inherits the
        // parent's "Exit" type; oXMarket's Create changes it to "Market Exit".
        let mut exits: Vec<_> = game
            .world
            .entities
            .iter()
            .filter(|e| {
                e.alive
                    && crate::catalog::is_a(&e.object, "oExit")
                    && e.text
                        .get("type")
                        .map_or(e.object != "oXMarket", |kind| kind == "Exit")
            })
            .map(|e| (e.creation_serial, e.pos))
            .collect();
        // Initialization precedes activation/rebuilt instance lists. Preserve
        // that room's initial birth order independently from entity storage.
        exits.sort_by_key(|(serial, _)| *serial);
        for (_, pos) in exits {
            let id = game.spawn("oShopkeeper", pos);
            // Source producer writes only PATROL after synchronous Create.
            game.world.entity_mut(id).unwrap().state = 4;
        }
    }
}

/// oLevel553 Step16 precedes camera and activation work.
pub(crate) fn level_music_step(game: &mut Game) {
    let timer = game.data.get("music_fade_timer").copied().unwrap_or(0.0);
    if !game.flags.contains("music_fade") || timer >= 100.0 {
        return;
    }
    if game.is_level() {
        if let Some(music) = crate::music::level_track(game) {
            // Keep signed source requests, even beyond this port's positive-Hz backend domain.
            let hz = game.source_music.frequency(music) - 100;
            game.data.insert("music_frequency".into(), hz as f64);
            game.set_source_music_frequency(music, hz);
        }
    }
    game.data.insert("music_fade_timer".into(), timer + 1.0);
}

fn ghost_step(game: &mut Game) {
    // The level clock advances only while its player is alive. Dead world
    // ticks must not be reinterpreted as elapsed run time.
    let elapsed = game.data.get("xtime").copied().unwrap_or(0.);
    if game.world.level <= 1
        || game.world.area == Area::Boss
        // oGame Step explicitly suppresses both ghost branches in rLoadLevel.
        || game.world.name == "rLoadLevel"
        || game.flags.contains("custom_level")
        || game.flags.contains("custom")
        || game.player.has("Crown")
        || matches!(game.player.sprite.as_str(), "sPExit" | "sDamselExit")
    {
        return;
    }
    if elapsed > 120000. && game.flags.insert("ghost_warning".into()) {
        game.flags.insert("music_fade".into());
        crate::enemies::shop_dialogue::say(
            game,
            "A CHILL RUNS UP YOUR SPINE...",
            "LET'S GET OUT OF HERE!",
            200,
        );
    }
    if elapsed > 150000. && !game.flags.contains("ghost_exists") {
        let view = game.simulation_view_rect();
        let x = if game.player.pos.x > game.world.width as f64 * 8. {
            view.x + view.w + 8.
        } else {
            view.x - 32.
        };
        game.spawn("oGhost", Vec2::new(x, view.y + (view.h / 2.).floor()));
        game.flags.insert("ghost_exists".into());
    }
}
