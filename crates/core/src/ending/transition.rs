use crate::{
    characters::{Character, selected},
    model::{Area, Entity, Game, InputFrame, Vec2},
    progression::{TunnelStage, campaign_shortcuts_allowed},
};

use super::{EndingState, action, actors::spawn, finish, selected_sprite};

pub(super) const LOOT_START: Vec2 = Vec2::new(100., 83.);
const KILLS_START: Vec2 = Vec2::new(96., 91.);

pub(super) fn transition_room(game: &Game) -> &'static str {
    let next = game
        .data
        .get("next_level")
        .copied()
        .unwrap_or(game.world.level as f64 + 1.) as u32;
    TunnelStage::transition_room(next).unwrap_or(match game.world.area {
        Area::Mines => "rTransition1",
        Area::Jungle => "rTransition2",
        Area::Ice => "rTransition3",
        _ => "rTransition4",
    })
}
pub(super) fn controller_alarm(game: &mut Game, s: &mut EndingState, i: usize) {
    match i {
        0 => transition_icon(game, s),
        1 => {
            s.draw_loot += 1;
            if s.draw_loot < 0 {
                s.alarms[1] = if s.hurry_up { 1 } else { 30 };
            }
        }
        _ => {}
    }
}
pub(super) fn controller_step(game: &mut Game, s: &mut EndingState, input: &InputFrame) {
    // The source writes this gameplay flag in Draw after revealing
    // the time. Apply it once per simulation step so display refresh
    // rates cannot change level-generation eligibility.
    if s.draw_loot > -2 {
        if s.level_time_ms / 1000 % 60 <= 20 {
            game.flags.insert("no_dark_level".into());
        } else {
            game.flags.remove("no_dark_level");
        }
    }
    let gate = game
        .world
        .first_stored("oTunnelMan")
        .is_none_or(|e| e.value("talk") >= 3.);
    // Classic's oTransition Step queues room_goto in the confirmation
    // branch, then still processes checkUpPressed/checkDownPressed in
    // that same event (references/classic-1.1/Objects/oTransition.events/Step.xml).
    if action(input) {
        if s.draw_loot == 2 && s.money_count == s.level_money && gate {
            finish(game, s);
        } else {
            s.hurry_up = true;
        }
    }
    // oTransition handles fresh direction presses independently from
    // oTunnelMan's held-key repeat. This also lets the player preselect
    // an amount during the donor's introductory dialogue.
    if let Some(tunnel) = game.world.first_live_mut("oTunnelMan") {
        let remaining = TunnelStage::from_actor(tunnel).raw_remaining(&game.data);
        let mut donate = tunnel.value("donate");
        if input.up_pressed {
            donate = (donate + 100.).min(remaining).min(game.player.money as f64);
            tunnel.data.insert("donate".into(), donate);
        } else if input.down_pressed {
            tunnel.data.insert("donate".into(), (donate - 100.).max(0.));
        }
    }
    if s.draw_loot == 2 && s.money_count < s.level_money {
        s.money_count = if s.hurry_up {
            s.level_money
        } else {
            s.money_count.saturating_add(100).min(s.level_money)
        };
    }
}

fn consume_icon(game: &mut Game, categories: &[(&str, &str)]) -> Option<String> {
    for &(key, sprite) in categories {
        let Some(count) = game.data.get_mut(key).filter(|n| **n > 0.) else {
            continue;
        };
        *count -= 1.;
        let sprite = match (selected(game), key) {
            (Character::Damsel, "xdamsels") => "sStandLeft",
            (Character::Damsel, "damselsKilled") => "sStandLeftIco",
            _ => sprite,
        };
        return Some(sprite.into());
    }
    None
}
fn transition_icon(game: &mut Game, s: &mut EndingState) {
    let (start, right_edge) = if s.draw_loot == 0 {
        (LOOT_START, 272.)
    } else {
        (KILLS_START, 232.)
    };
    if s.draw_pos.x > right_edge {
        s.draw_pos.x = start.x;
        s.draw_pos.y += 2.;
        if s.draw_pos.y > start.y + 4. {
            s.draw_pos.y = start.y;
        }
    }
    let mut icon = None;
    if s.draw_loot >= 0 {
        icon = consume_icon(game, crate::game::run_globals::TALLY_LOOT);
        if icon.is_some() {
            s.is_loot = true;
        } else {
            if s.draw_loot == 0 {
                s.draw_loot = 1;
                s.draw_pos = KILLS_START;
            }
            icon = consume_icon(game, crate::game::run_globals::TALLY_KILLS);
            if icon.is_some() {
                s.is_kills = true;
            } else {
                s.draw_loot = 2;
            }
        }
    }
    if let Some(sprite) = icon {
        let id = spawn(game, s, "oSprite", s.draw_pos);
        game.world.entity_mut(id).unwrap().sprite = sprite;
    }
    if s.draw_loot >= 0 {
        s.draw_pos.x += if s.draw_loot == 0 { 4. } else { 8. };
    }
    if s.draw_loot != 2 {
        s.alarms[0] = if s.hurry_up { 1 } else { 3 };
    }
}
pub(super) fn setup_tunnel(game: &mut Game, s: &mut EndingState, room: &str) {
    if !campaign_shortcuts_allowed(game) {
        return;
    }
    let Some(stage) = TunnelStage::offer_for_room(game, room) else {
        return;
    };
    let key = stage.progress_key();
    let cost = f64::from(stage.maximum_cost());
    s.transition_tunnel = true;
    // Fresh source scores use max+1, consumed on the first encounter without
    // an offer. Missing persisted balance is the equivalent sentinel.
    let Some(remaining) = game.data.get(&key).copied() else {
        game.data.insert(key, cost);
        return;
    };
    if remaining > cost {
        game.data.insert(key, remaining - 1.);
        return;
    }
    if remaining <= 0. {
        return;
    }
    game.data
        .insert(stage.legacy_progress_key().into(), remaining);
    let id = spawn(game, s, "oTunnelMan", Vec2::new(104., 184.));
    let e = game.world.entity_mut(id).unwrap();
    stage.write_actor(e);
    e.data.insert("talk".into(), 0.);
    e.data.insert("donate".into(), 0.);
}
pub(super) fn tunnel_step(game: &mut Game, e: &mut Entity, input: &InputFrame) {
    let stage = TunnelStage::from_actor(e);
    let remaining = stage.raw_remaining(&game.data);
    let mut donate = e.value("donate");
    let talk = e.value("talk") as u8;
    if input.attack_pressed {
        if talk == 1 {
            e.data.insert("talk".into(), 2.);
        } else if talk == 2 {
            let new_talk = if donate > 0. {
                if donate >= remaining { 5 } else { 3 }
            } else {
                4
            };
            e.data.insert("talk".into(), new_talk as f64);
            if donate > 0. {
                crate::progression::apply_donation(game, stage.number(), donate as u32);
                game.data.insert(
                    stage.legacy_progress_key().into(),
                    (remaining - donate).max(0.),
                );
            }
            let sprite = selected_sprite(game, "sRunLeft", "sDamselRunL", "sRunLeft").to_owned();
            if let Some(dummy) = game.world.first_stored_mut("oPDummy") {
                dummy.state = 0;
                dummy.sprite = sprite;
            }
        }
    }
    if e.value("talk") == 2. {
        for (pressed, step, counter_key, hold_key) in [
            (input.up, 100., "up_counter", "up_held"),
            (input.down && !input.up, -100., "down_counter", "down_held"),
        ] {
            if !pressed {
                e.data.insert(counter_key.into(), 0.);
                e.data.insert(hold_key.into(), 0.);
                continue;
            }
            let held = e.value(hold_key) + 1.;
            let counter = e.value(counter_key);
            e.data.insert(hold_key.into(), held);
            if counter < 20. {
                e.data.insert(counter_key.into(), counter + 1.);
            } else {
                donate += if held > 100. { step * 10. } else { step };
            }
        }
    }
    e.data.insert(
        "donate".into(),
        donate.max(0.).min(remaining).min(game.player.money as f64),
    );
}
