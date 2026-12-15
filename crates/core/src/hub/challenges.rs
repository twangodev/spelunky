//! Source challenge controller alarms and score snapshots.

mod moon;

use super::HubKind;
use crate::{CollisionPrecision, Game, GameEvent, GenerationRevision, Vec2, items::player_dead};

#[cfg(test)]
pub(super) use moon::{basketball, step as step_moon};
pub(crate) use moon::{
    bat_target_collision, bat_target_step, create_bat_target, create_target, target_collision,
    target_step,
};

pub(super) fn initialize(game: &mut Game, kind: HubKind) {
    game.data.insert("source_hub_music_alarm".into(), 100.0);
    game.data.insert("challenge_highscore".into(), 0.);
    game.player.health = 8.0;
    game.data.insert("points".into(), 0.0);
    game.data.insert("baskets".into(), 0.0);
    game.data.insert("stars_kills".into(), 0.0);
    let hazard = if kind == HubKind::Sun {
        game.data
            .get("hub_alarm0")
            .copied()
            .unwrap_or_else(|| f64::from(200 + game.rng.range(101)))
    } else {
        100.0
    };
    game.data.insert("hub_alarm0".into(), hazard);
    // The countdown starts in Alarm 1 on every challenge controller.
    game.data.insert("hub_alarm1".into(), 30.0);
    game.data.insert("hub_alarm2".into(), -1.0);
    game.data.insert("hub_alarm3".into(), -1.0);
    if kind == HubKind::Moon {
        game.data.insert("timer".into(), 60.0);
        game.data.insert("arrows".into(), 100.0);
        game.data.insert("hub_alarm11".into(), -1.0);
        game.data.insert("hub_alarm10".into(), -1.0);
    } else {
        let delay = if kind == HubKind::Stars { 110.0 } else { 100.0 };
        game.data.insert("hub_alarm11".into(), delay);
    }
}

pub(super) fn step(game: &mut Game, kind: HubKind) {
    if kind == HubKind::Moon {
        return moon::step(game);
    }
    // Sun waits for Player Step to resolve fatal health or an Ankh revival.
    if kind == HubKind::Sun
        && game.game_over.draw_status == 0
        && !game
            .world
            .live_named("oDamsel")
            .any(|damsel| damsel.health >= 1)
    {
        game.player.health = 0.0;
    }
    if game.flags.contains("hub_challenge_finished") {
        return;
    }
    match kind {
        HubKind::Sun if player_dead(game) => record(game, "mini1", value(game, "points")),
        HubKind::Stars if game.player.health <= 0.0 || player_dead(game) => {
            record(game, "mini3", value(game, "stars_kills"));
        }
        _ => {}
    }
}

pub(super) fn step_legacy_objects(game: &mut Game) {
    moon::basketball(game);
    moon::static_targets(game);
}

fn value(game: &Game, key: &str) -> f64 {
    game.data.get(key).copied().unwrap_or(0.0)
}
pub(super) fn record(game: &mut Game, key: &str, score: f64) {
    let score = score.clamp(0.0, 99.0);
    let best = value(game, &format!("best_{key}"));
    let score_eligible = !game.flags.contains("scores_disabled");
    game.data.insert(
        "challenge_highscore".into(),
        f64::from(score_eligible && score > best),
    );
    game.data.insert(key.into(), score);
    game.flags.insert("hub_challenge_finished".into());
    if score_eligible {
        // Host persistence consumes this once after the source callback. The
        // original `scrUpdateHighscores(2)` also updates MONEY/KILLS/SAVES and
        // tunnel donations, even though this is not a campaign record.
        game.flags.insert("source_highscore_update_pending".into());
    }
    game.events.push(GameEvent::Message(format!(
        "Challenge score: {}",
        score as u32
    )));
}

/// oPlayer1's fatal branch snapshots challenge scores before later source
/// objects run their Step events. In particular, the Stars room's
/// oShopkeeper2 Step follows Player and can add a kill in this same tick.
pub(crate) fn player_death_step(game: &mut Game) {
    if game.player.health > 0.0 {
        return;
    }

    if game.flags.contains("hub_sun") && !game.flags.contains("hub_challenge_finished") {
        record(game, "mini1", value(game, "points"));
    } else if game.flags.contains("hub_moon") && value(game, "moon_death_recorded") == 0.0 {
        moon::record_death(game);
    } else if game.flags.contains("hub_stars") && !game.flags.contains("hub_challenge_finished") {
        record(game, "mini3", value(game, "stars_kills"));
    }
}

pub(super) fn spawn_horizontal_poofs(game: &mut Game, pos: Vec2) {
    for sign in [-1.0, 1.0] {
        let id = crate::world_events::spawn_runtime_object(game, "oPoof", pos);
        game.world.entity_mut(id).unwrap().vel = Vec2::new(sign, 0.0);
    }
}
/// Source controller resources keep their persisted alarms in Game::data.
/// The dispatcher visits them in its existing alarm-number/resource passes.
pub(crate) fn challenge_alarm_resource(game: &Game) -> Option<i32> {
    match HubKind::active(game)? {
        HubKind::Sun => Some(721),
        HubKind::Moon => Some(715),
        HubKind::Stars => Some(701),
        HubKind::Title | HubKind::Scores => None,
    }
}

pub(crate) fn challenge_alarm(game: &mut Game, index: u8) {
    let Some(kind) = HubKind::active(game).filter(|kind| kind.challenge()) else {
        return;
    };
    let music_index = if kind == HubKind::Moon { 9 } else { 10 };
    if index == music_index {
        let timer = game
            .data
            .entry("source_hub_music_alarm".into())
            .or_insert(-1.0);
        if *timer > 0.0 {
            *timer -= 1.0;
            if *timer == 0.0 {
                crate::music::start_music(game);
            }
        }
    }
    let key = match index {
        0 => "hub_alarm0",
        1 => "hub_alarm1",
        2 => "hub_alarm2",
        3 => "hub_alarm3",
        10 if kind == HubKind::Moon => "hub_alarm10",
        11 => "hub_alarm11",
        _ => return,
    };
    let timer = game.data.entry(key.into()).or_insert(-1.0);
    if *timer < 0.0 {
        return;
    }
    *timer -= 1.0;
    if *timer != 0.0 {
        return;
    }
    // Later alarm slots run in this same pass, so a chained countdown loses its first tick.
    if (1..=3).contains(&index) {
        game.data.insert("hub_draw_status".into(), f64::from(index));
    }
    // Player Step resolves fatal health after the alarms. Moon has no death guard.
    let dead = player_dead(game);
    match (kind, index) {
        (_, 1) => {
            game.data.insert("hub_alarm2".into(), 30.0);
        }
        (_, 2) => {
            game.data.insert("hub_alarm3".into(), 10.0);
        }
        (HubKind::Moon, 3) => moon::spawn_opening_targets(game),
        (HubKind::Moon, 0) if value(game, "timer") == 60.0 => {
            game.data.insert("hub_alarm11".into(), 1.0);
        }
        (HubKind::Moon, 10) if value(game, "timer") < 0.0 => {
            game.game_over.draw_status = game.game_over.draw_status.max(3);
            game.flags.insert("source_music_stopped".into());
            crate::music::stop_all(game);
        }
        (HubKind::Moon, 11) => moon::moon_alarm11(game),
        (HubKind::Sun, 0) if !dead => sun_alarm0(game),
        (HubKind::Sun, 11) if !dead => {
            let score = (value(game, "points") + 1.0).min(99.0);
            game.data.insert("points".into(), score);
            game.data.insert("hub_alarm11".into(), 30.0);
        }
        (HubKind::Stars, 0) if !dead => stars_alarm0(game),
        (HubKind::Stars, 11) if !dead => {
            if f64::from(1 + game.rng.range(100)) < value(game, "stars_kills") {
                let x = 32.0 + 80.0 * f64::from(game.rng.range(4));
                game.spawn("oSpider", Vec2::new(x, 0.0));
            }
            game.data.insert("hub_alarm11".into(), 20.0);
        }
        // Stars rolls even when dead. Historical recordings skipped this draw.
        (HubKind::Stars, 11) if game.generation_revision == GenerationRevision::SourceClassicV2 => {
            game.rng.range(100);
        }
        _ => {}
    }
}

fn sun_alarm0(game: &mut Game) {
    let x = game.player.pos.x.clamp(40.0, 280.0);
    if game
        .world
        .solid_point_active(Vec2::new(x, 32.0), CollisionPrecision::BoundingBox, None)
    {
        game.data.insert("hub_alarm0".into(), 1.0);
        return;
    }
    let score = value(game, "points");
    if score >= 80.0 {
        if !game.world.has_live("oGhost") {
            let spawn_x = if game.player.pos.x > 160.0 {
                -32.0
            } else {
                320.0
            };
            game.spawn("oGhost", Vec2::new(spawn_x, 104.0));
        }
    } else if score >= 50.0 {
        let id = game.spawn("oVampire", Vec2::new(152.0, 32.0));
        game.world.entity_mut(id).unwrap().state = 7;
        spawn_horizontal_poofs(game, Vec2::new(160.0, 40.0));
    } else {
        let id = game.spawn("oBomb", Vec2::new(x, 32.0));
        let e = game.world.entity_mut(id).unwrap();
        e.set_sprite("sBombArmed");
        e.timer = 80;
        e.alarms[0] = 80;
        e.alarms[2] = 10;
        e.set_image_speed(0.2);
        e.data.insert("armed".into(), 1.0);
        spawn_horizontal_poofs(game, Vec2::new(x, 32.0));
    }
    let delay = 100 + game.rng.range(101);
    game.data.insert("hub_alarm0".into(), f64::from(delay));
}
fn stars_alarm0(game: &mut Game) {
    let kills = value(game, "stars_kills");
    let x = 32.0 + 80.0 * f64::from(game.rng.range(4));
    let id = game.spawn("oShopkeeper2", Vec2::new(x, 0.0));
    let e = game.world.entity_mut(id).unwrap();
    e.text.insert("source_object".into(), "oShopkeeper2".into());
    e.state = 2;
    e.data.insert("hasGun".into(), 0.0);
    e.data.insert("has_gun".into(), 0.0);
    e.data.insert("deathTimer".into(), 200.0);
    let speed_tier = (kills as u32 / 10).min(4);
    let delay = 200.0 - 25.0 * f64::from(speed_tier);
    game.data.insert("hub_alarm0".into(), delay);
}
