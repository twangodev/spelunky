use crate::model::{Entity, Game, InputFrame, Vec2};

use super::{EndingKind, EndingStage, EndingState, actors::spawn, finish};

pub(super) fn controller_alarm(game: &mut Game, s: &mut EndingState, i: usize) {
    match i {
        0 => {
            spawn(game, s, "oCamel", Vec2::new(320., 144.));
            if s.kind != EndingKind::TitleCredits {
                spawn(game, s, "oCaravan", Vec2::new(384., 128.));
            }
        }
        1 => {
            if s.scrolling {
                let scenery = if game.rng.chance(1, 8) {
                    Some(("oShrubScroll", Vec2::new(-16., 176.)))
                } else if game.rng.chance(1, 12) {
                    Some(("oPalmTreeScroll", Vec2::new(-32., 64.)))
                } else {
                    None
                };
                if let Some((object, pos)) = scenery {
                    let id = spawn(game, s, object, pos);
                    set_credit_scroll(game, id);
                }
                for (object, y) in [
                    ("oDesertTopScroll", 176.),
                    ("oDesertScroll2", 192.),
                    ("oDesertScroll", 208.),
                    ("oDesertScroll", 224.),
                ] {
                    let id = spawn(game, s, object, Vec2::new(-16., y));
                    set_credit_scroll(game, id);
                }
                enable_scrolling(game, ScrollLayers::All);
                s.alarms[1] = 16;
            }
        }
        2..=7 => {
            s.credits_page = (i - 1) as u8;
            s.alarms[11] = if i >= 6 { 240 } else { 140 };
            s.alarms[i + 1] = if i >= 6 { 280 } else { 180 };
        }
        8 => {
            s.scrolling = false;
            for e in &mut game.world.entities {
                if ScrollLayers::All.includes(&e.object) {
                    e.data.insert("scroll".into(), 0.0);
                }
                if matches!(e.object.as_str(), "oCamel" | "oCaravan") {
                    e.state = 2;
                }
            }
        }
        11 => s.credits_page = 0,
        _ => {}
    }
}
pub(super) fn controller_step(game: &mut Game, s: &mut EndingState, input: &InputFrame) {
    let camel = game
        .world
        .entities
        .iter()
        .find(|e| e.object == "oCamel")
        .map(|e| e.pos.x);
    if (input.attack || input.credits_keyboard_skip_pressed) && camel.is_some() {
        if s.fade_in {
            s.fade_level = 0.;
        } else {
            s.fade_out = true;
        }
    }
    if camel.is_some_and(|x| x <= 160.) && !s.scroll_started {
        s.alarms[1] = 1;
        s.alarms[2] = 20;
        s.scroll_started = true;
        s.scrolling = true;
        // oCredits Step enables only existing bottom desert rows now;
        // upper layers wait for the following Alarm 1 callback.
        enable_scrolling(game, ScrollLayers::Bottom);
    }
    if s.fade_in {
        if s.fade_level > 0. {
            s.fade_level -= 0.1;
        } else {
            s.fade_in = false;
            s.alarms[0] = 20;
        }
    } else if s.fade_out {
        if s.fade_level < 1. {
            s.fade_level += 0.1;
        } else {
            if game.world.name == "rCredits2" {
                crate::music::stop_all(game);
            }
            finish(game, s);
        }
    }
}
fn set_credit_scroll(game: &mut Game, id: u64) {
    if let Some(entity) = game.world.entity_mut(id) {
        entity.data.insert("scroll".into(), 1.0);
    }
}
enum ScrollLayers {
    Bottom,
    All,
}

impl ScrollLayers {
    fn includes(&self, object: &str) -> bool {
        object == "oDesertScroll"
            || (matches!(self, Self::All)
                && matches!(
                    object,
                    "oDesertScroll2" | "oDesertTopScroll" | "oShrubScroll" | "oPalmTreeScroll"
                ))
    }
}

fn enable_scrolling(game: &mut Game, layers: ScrollLayers) {
    for entity in &mut game.world.entities {
        if entity.alive && layers.includes(&entity.object) {
            entity.data.insert("scroll".into(), 1.0);
        }
    }
}
pub(super) fn step_caravan_member(game: &mut Game, s: &mut EndingState, e: &mut Entity) {
    let limit = if e.object == "oCamel" { 160. } else { 224. };
    match e.state {
        0 => {
            e.pos.x -= 1.;
            if e.pos.x <= limit {
                e.state = 1;
                if e.object == "oCamel" {
                    s.music = "musCredits".into();
                    s.music_looping = false;
                    crate::music::play(game, "musCredits", false);
                }
            }
        }
        1 => e.pos.x -= 0.01,
        2 => e.pos.x -= 2.,
        _ => {}
    }
    if e.pos.x < -64. && (e.object == "oCaravan" || s.kind == EndingKind::TitleCredits) {
        s.fade_out = true;
    }
}
pub(super) fn step_end_backdrop(game: &Game, s: &EndingState, e: &mut Entity) {
    if s.stage == EndingStage::Credits && game.world.entities.iter().any(|e| e.object == "oCamel") {
        let offset = e.value("x_off");
        e.pos.x = game.camera.x + offset;
        e.data.insert("x_off".into(), offset + 0.02);
    }
}
pub(super) fn step_intro_backdrop(game: &Game, e: &mut Entity) {
    // Its source Step first adjusts xOff when the view moves, except
    // in rCredits1 while the Camel exists; it then pins x to the view.
    let has_credits_camel = game.world.name == "rCredits1"
        && game
            .world
            .entities
            .iter()
            .any(|entity| entity.alive && entity.object == "oCamel");
    let mut offset = e.value("x_off");
    if game.camera.x != 0. && !has_credits_camel {
        offset -= 0.02;
        e.data.insert("x_off".into(), offset);
    }
    e.pos.x = game.camera.x + offset;
}
pub(super) fn step_scenery(e: &mut Entity) {
    if e.value("scroll") != 0.0 {
        e.pos.x += 1.;
    }
    if e.pos.x > 320. {
        e.alive = false;
    }
}
