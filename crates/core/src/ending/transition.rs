use std::collections::BTreeMap;

use crate::model::{Entity, Game, InputFrame, Vec2};

use super::{EndingState, action, actors::spawn, finish, selected_sprite};

pub(super) fn transition_room(game: &Game) -> &'static str {
    let next = game
        .data
        .get("next_level")
        .copied()
        .unwrap_or(game.world.level as f64 + 1.) as u32;
    match next {
        5 => "rTransition1x",
        9 => "rTransition2x",
        13 => "rTransition3x",
        _ => match game.world.area {
            crate::model::Area::Mines => "rTransition1",
            crate::model::Area::Jungle => "rTransition2",
            crate::model::Area::Ice => "rTransition3",
            _ => "rTransition4",
        },
    }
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
        .entities
        .iter()
        .find(|e| e.object == "oTunnelMan")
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
    if let Some(tunnel) = game
        .world
        .entities
        .iter_mut()
        .find(|entity| entity.alive && entity.object == "oTunnelMan")
    {
        let stage = tunnel.value("tunnel_stage") as u8;
        let remaining = remaining_donation(&game.data, stage);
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
const LOOT: &[(&str, &str)] = &[
    ("gold", "sGoldChunk"),
    ("emeralds", "sEmerald"),
    ("sapphires", "sSapphire"),
    ("rubies", "sRuby"),
    ("nuggets", "sGoldNugget"),
    ("goldbar", "sGoldBarDraw"),
    ("goldbars", "sGoldBarsDraw"),
    ("bigemeralds", "sEmeraldBig"),
    ("bigsapphires", "sSapphireBig"),
    ("bigrubies", "sRubyBig"),
    ("diamonds", "sDiamond"),
    ("xdamsels", "sDamselLeft"),
    ("scarabs", "sScarabDisp"),
    ("idols", "sGoldIdolIco"),
    ("skulls", "sCrystalSkullIco"),
];
const KILLS: &[(&str, &str)] = &[
    ("bats", "sBatLeft"),
    ("snakes", "sSnakeLeft"),
    ("spiders", "sSpider"),
    ("deadfish", "sDeadFishLeftIco"),
    ("piranhas", "sPiranhaLeftIco"),
    ("skeletons", "sSkeletonLeft"),
    ("zombies", "sZombieLeft"),
    ("vampires", "sVampireLeft"),
    ("frogs", "sFrogLeft"),
    ("firefrogs", "sFireFrogLeft"),
    ("monkeys", "sMonkeyLeft"),
    ("mantraps", "sManTrapLeft"),
    ("yetis", "sYetiLeft"),
    ("ufos", "sUFO"),
    ("aliens", "sAlien"),
    ("alienbosses", "sAlienBossDisp"),
    ("cavemen", "sCavemanLeft"),
    ("hawkmen", "sHawkLeft"),
    ("giantspiders", "sGiantSpiderDisp"),
    ("megamouths", "sMegaMouth"),
    ("yetikings", "sYetiKingDisp"),
    ("tomblords", "sTombLordDisp"),
    ("damselsKilled", "sDamselLeftIco"),
    ("shopkeepers", "sShopLeftIco"),
];
fn consume_icon(game: &mut Game, categories: &[(&str, &str)]) -> Option<String> {
    for &(key, sprite) in categories {
        if let Some(count) = game.data.get_mut(key).filter(|n| **n > 0.) {
            *count -= 1.;
            return Some(
                if crate::characters::selected(game) == crate::characters::Character::Damsel {
                    match key {
                        "xdamsels" => "sStandLeft",
                        "damselsKilled" => "sStandLeftIco",
                        _ => sprite,
                    }
                } else {
                    sprite
                }
                .into(),
            );
        }
    }
    None
}
fn transition_icon(game: &mut Game, s: &mut EndingState) {
    if s.draw_loot == 0 {
        if s.draw_pos.x > 272. {
            s.draw_pos.x = 100.;
            s.draw_pos.y += 2.;
            if s.draw_pos.y > 87. {
                s.draw_pos.y = 83.;
            }
        }
    } else if s.draw_pos.x > 232. {
        s.draw_pos.x = 96.;
        s.draw_pos.y += 2.;
        if s.draw_pos.y > 95. {
            s.draw_pos.y = 91.;
        }
    }
    let mut icon = None;
    if s.draw_loot >= 0 {
        icon = consume_icon(game, LOOT);
        if icon.is_some() {
            s.is_loot = true;
        } else {
            if s.draw_loot == 0 {
                s.draw_loot = 1;
                s.draw_pos = Vec2::new(96., 91.);
            }
            icon = consume_icon(game, KILLS);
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
fn donation_key(stage: u8) -> String {
    format!("tunnel{stage}_remaining")
}

fn donation_cost(stage: u8) -> f64 {
    f64::from(stage) * 100_000.
}

fn remaining_donation(counters: &BTreeMap<String, f64>, stage: u8) -> f64 {
    counters
        .get(&donation_key(stage))
        .copied()
        .unwrap_or_else(|| donation_cost(stage))
}

fn legacy_donation_key(stage: u8) -> &'static str {
    if stage == 2 { "tunnel2" } else { "tunnel1" }
}

pub(super) fn setup_tunnel(game: &mut Game, s: &mut EndingState, room: &str) {
    if ["hub", "custom", "custom_level", "tutorial"]
        .iter()
        .any(|f| game.flags.contains(*f))
    {
        return;
    }
    let stage = match room {
        "rTransition1x" => 1,
        "rTransition2x" => 2,
        "rTransition3x" => 3,
        _ => return,
    };
    let unlocked = |destination| game.flags.contains(&format!("shortcut_{destination}"));
    let expected = if !unlocked(5) {
        1
    } else if !unlocked(9) {
        2
    } else if !unlocked(13) {
        3
    } else {
        return;
    };
    if expected != stage {
        return;
    }
    let key = donation_key(stage);
    let cost = donation_cost(stage);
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
        .insert(legacy_donation_key(stage).into(), remaining);
    let id = spawn(game, s, "oTunnelMan", Vec2::new(104., 184.));
    let e = game.world.entity_mut(id).unwrap();
    e.data.insert("tunnel_stage".into(), stage as f64);
    e.data.insert("talk".into(), 0.);
    e.data.insert("donate".into(), 0.);
}
pub(super) fn tunnel_step(game: &mut Game, e: &mut Entity, input: &InputFrame) {
    let stage = e.value("tunnel_stage") as u8;
    let remaining = remaining_donation(&game.data, stage);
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
                crate::progression::apply_donation(game, stage, donate as u32);
                game.data.insert(
                    legacy_donation_key(stage).into(),
                    (remaining - donate).max(0.),
                );
            }
            let sprite = selected_sprite(game, "sRunLeft", "sDamselRunL", "sRunLeft").to_owned();
            if let Some(dummy) = game
                .world
                .entities
                .iter_mut()
                .find(|a| a.object == "oPDummy")
            {
                dummy.state = 0;
                dummy.sprite = sprite;
            }
        }
    }
    if e.value("talk") == 2. {
        let direction = if input.up {
            1.
        } else if input.down {
            -1.
        } else {
            0.
        };
        let counter_key = if direction > 0. {
            "up_counter"
        } else {
            "down_counter"
        };
        let hold_key = if direction > 0. {
            "up_held"
        } else {
            "down_held"
        };
        if direction != 0. {
            let held = e.value(hold_key) + 1.;
            let counter = e.value(counter_key);
            e.data.insert(hold_key.into(), held);
            if counter < 20. {
                e.data.insert(counter_key.into(), counter + 1.);
            } else {
                donate += direction * if held > 100. { 1000. } else { 100. };
            }
            e.data.insert(
                if direction > 0. {
                    "down_counter"
                } else {
                    "up_counter"
                }
                .into(),
                0.,
            );
            e.data.insert(
                if direction > 0. {
                    "down_held"
                } else {
                    "up_held"
                }
                .into(),
                0.,
            );
        } else {
            for key in ["up_counter", "down_counter", "up_held", "down_held"] {
                e.data.insert(key.into(), 0.);
            }
        }
    }
    e.data.insert(
        "donate".into(),
        donate.max(0.).min(remaining).min(game.player.money as f64),
    );
}
