use crate::{Game, RunState, Vec2, hub, items, model::Entity};

use super::{OpeningKind, OpeningState, hide_player, spawn_dummy};

const LINES: [[&str; 8]; 3] = [
    [
        "AS THE MOON BURNED BRIGHT ABOVE,",
        "WITH THE DESERT STRETCHING BEHIND ME,",
        "AFTER I DOUBLE-CHECKED MY MAP,",
        "MY LIPS CRACKED AND COVERED IN SAND,",
        "WITH FATE GUIDING MY EVERY MOVE,",
        "PUTTING THE FADED PHOTO IN MY POCKET,",
        "AS I RECALLED MY FATHER'S LAST WORDS,",
        "MY MEMORY SLIPPING AWAY FROM ME,",
    ],
    [
        "I STRODE VALIANTLY TOWARD MY DESTINY,",
        "I SQUEEZED THE WHIP AT MY SIDE,",
        "I DRAINED THE REST OF MY CANTEEN,",
        "I SPOTTED THE CAVE'S ENTRANCE,",
        "I FURROWED MY BROW,",
        "I PAID MY BEDOUIN GUIDE,",
        "I DISMOUNTED MY CAMEL,",
        "I SQUINTED INTO THE DARKNESS,",
    ],
    [
        "AND THOUGHT OF HER ONE LAST TIME.",
        "AND HELD MY HAT AGAINST THE WIND.",
        "AND A COLD CHILL TOOK HOLD OF ME.",
        "AND WONDERED HOW LONG I'D BE BELOW.",
        "AND VOWED TO RETURN VICTORIOUS.",
        "AND SWORE I HEARD VOICES UP AHEAD.",
        "AND FELT THE GODS SMILING UPON ME.",
        "AND THAT'S WHEN IT ALL STARTED.",
    ],
];

/// Follow oPDummy3 with rIntro's runtime room_set_view deadzone. The generic
/// gameplay camera is intentionally suspended while the opening controller is
/// active, so mirror its source border rule here (including room-edge clamps).
fn intro_camera_x(old: f64, actor: f64, room_width: f64) -> f64 {
    const VIEW_WIDTH: f64 = 320.0;
    const HORIZONTAL_BORDER: f64 = 128.0;

    let mut desired = old;
    if actor - HORIZONTAL_BORDER < old {
        desired = actor - HORIZONTAL_BORDER;
    } else if actor + HORIZONTAL_BORDER > old + VIEW_WIDTH {
        desired = actor + HORIZONTAL_BORDER - VIEW_WIDTH;
    }
    desired.max(0.0).min(room_width - VIEW_WIDTH)
}

fn setup_intro_walls(game: &mut Game) {
    let ids: Vec<_> = game
        .world
        .entities
        .iter()
        .filter(|e| {
            e.object == "oTerrainMetadata"
                && game
                    .world
                    .tile((e.pos.x / 16.) as i32, (e.pos.y / 16.) as i32)
                    .is_some_and(|t| t.object == "oDark")
        })
        .map(|e| e.id)
        .collect();
    for id in ids {
        let pos = game.world.entity(id).unwrap().pos;
        let x = (pos.x / 16.) as i32;
        let y = (pos.y / 16.) as i32;
        let dark = |dy| {
            game.world
                .tile(x, y + dy)
                .is_some_and(|t| t.object == "oDark")
        };
        let up = y == 0 || dark(-1);
        let down = y * 16 >= 224 || dark(1);
        let sprite = match (up, down) {
            (false, false) => "sDarkUp2",
            (false, true) => "sDarkUp",
            (true, false) => "sDarkDown",
            _ => "sDark",
        };
        game.world
            .entity_mut(id)
            .unwrap()
            .text
            .insert("terrain_sprite".into(), sprite.into());
        if !up && !game.flags.contains("low_graphics") {
            let crop = if game.rng.range(3) < 2 { 0. } else { 16. };
            let id = game.spawn(
                "oGenerationDecoration",
                Vec2::new(f64::from(x * 16), f64::from(y * 16 - 16)),
            );
            let e = game.world.entity_mut(id).unwrap();
            e.set_sprite("bgCaveTop3");
            for (key, value) in [
                ("decoration", 1.),
                ("source_x", crop),
                ("source_y", 0.),
                ("source_w", 16.),
                ("source_h", 16.),
                ("depth", 3.),
            ] {
                e.data.insert(key.into(), value);
            }
        }
    }
    // oBricks is a one-shot room setup controller, not a drawn live actor.
    // oDesert/oDesert2 are authored as solids and stored in the Rust world as
    // tiles. Their Classic Create events replace the tile sprite in rIntro, so
    // apply the same override to the metadata that supplies the rendered tile
    // mask and sprite.
    let night_terrain: Vec<_> = game
        .world
        .entities
        .iter()
        .filter(|entity| entity.object == "oTerrainMetadata")
        .filter_map(|entity| {
            let x = (entity.pos.x / 16.0).floor() as i32;
            let y = (entity.pos.y / 16.0).floor() as i32;
            let sprite = match game.world.tile(x, y)?.object.as_str() {
                "oDesert" => "sDesertNight",
                "oDesert2" => "sDesertNight2",
                _ => return None,
            };
            Some((entity.id, sprite))
        })
        .collect();
    for (id, sprite) in night_terrain {
        if let Some(metadata) = game.world.entity_mut(id) {
            metadata.text.insert("terrain_sprite".into(), sprite.into());
        }
    }
    for e in &mut game.world.entities {
        if e.object == "oBricks" {
            e.alive = false;
        }
    }
}

pub fn begin_intro(game: &mut Game) {
    game.draw_view = None;
    game.world = hub::authored_world("rIntro");
    game.state = RunState::Playing;
    game.ending = None;
    game.dispatcher = Default::default();
    game.game_over = Default::default();
    game.alarms = crate::dispatcher::unset_alarms();
    game.level_tick = 0;
    game.flags
        .retain(|f| f != "hub" && !f.starts_with("hub_") && f != "tutorial" && f != "custom");
    game.camera = Vec2::default();
    game.previous_camera = game.camera;
    game.events.clear();
    let mut state = OpeningState::new(OpeningKind::Intro);
    state.alarms[11] = 20;
    // Source room Create visits authored instances in order. oDark consumes
    // its ordinary Create roll even though rIntro suppresses its gold variants.
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../../../../assets/hub.json")).unwrap();
    for instance in data["rooms"]["rIntro"]["instances"].as_array().unwrap() {
        match instance["object"].as_str().unwrap() {
            "oDark" => {
                game.rng.range(100);
            }
            "oIntro" => {
                for (i, choices) in LINES.iter().enumerate() {
                    state.lines[i] = choices[game.rng.range(8) as usize].into();
                }
            }
            "oBricks" => setup_intro_walls(game),
            _ => {}
        }
    }
    for e in &mut game.world.entities {
        let sprite = match e.object.as_str() {
            "oDesert" => Some("sDesertNight"),
            "oDesert2" => Some("sDesertNight2"),
            "oDesertTop" => Some("sDesertTopNight"),
            _ => None,
        };
        if let Some(sprite) = sprite {
            e.set_sprite(sprite);
        }
        items::init_entity(e);
        e.previous_pos = e.pos;
    }
    hide_player(game);
    game.opening = Some(state);
}

pub(super) fn step_narration(game: &mut Game, state: &mut OpeningState, skip: bool) -> bool {
    if skip {
        if state.dummy.is_none() {
            state.fade_in = true;
        } else {
            state.fade_in = false;
            state.fade_out = true;
        }
    }
    if state.fade_in {
        state.draw_status = -1;
        if state.fade_level > 0. {
            state.fade_level -= 0.1;
        } else {
            state.fade_in = false;
            if state.dummy.is_none() {
                spawn_dummy(game, state, "oPDummy3", Vec2::new(-32., 184.));
            }
        }
    } else if state.fade_out {
        if state.fade_level < 1. {
            state.fade_level += 0.1;
        } else {
            game.flags.insert("title_start:0".into());
            game.load_hub(hub::HubKind::Title);
            return true;
        }
    }
    intro_props(game);
    false
}

pub(super) fn step_dummy(state: &mut OpeningState, e: &mut Entity) {
    match state.dummy_status {
        0 => {
            if e.pos.x >= 904. {
                e.set_sprite("sDuckLeft");
                state.dummy_status = 1;
            } else {
                e.pos.x += 2.;
            }
        }
        1 => {
            state.dummy_alarms[0] = 20;
            state.dummy_status = 2;
        }
        3 => {
            e.set_sprite("sRunLeft");
            if e.pos.x >= 920. {
                e.set_sprite("sClimbUp3");
                state.dummy_status = 4;
            } else {
                e.pos.x += 2.;
            }
        }
        4 => {
            if e.pos.y >= 256. {
                state.fade_out = true;
            } else {
                e.pos.y += 2.;
            }
            if state.dummy_alarms[2] < 1 {
                state.dummy_alarms[2] = 8;
            }
        }
        _ => {}
    }
}

fn intro_props(game: &mut Game) {
    let camera = game.camera.x;
    let ids: Vec<_> = game
        .world
        .entities
        .iter()
        .filter(|e| e.alive)
        .map(|e| e.id)
        .collect();
    for id in ids {
        let Some(mut e) = game.world.entity(id).cloned() else {
            continue;
        };
        match e.object.as_str() {
            "oIntroBG" | "oMoon" => {
                let speed = if e.object == "oMoon" { 0.01 } else { 0.02 };
                let offset = e.value("xOff") - if camera != 0. { speed } else { 0. };
                e.data.insert("xOff".into(), offset);
                e.pos.x = camera + offset + if e.object == "oMoon" { 208. } else { 0. };
            }
            "oBatIntro" => {
                e.pos.x += e.vel.x;
                e.pos.y += e.vel.y;
                e.data.insert("animation_speed".into(), 1.);
                if e.state == 0 && e.pos.x < camera + 336. {
                    e.state = 1;
                    e.vel.x = -game.rng.unit() * 3. - 2.;
                    e.vel.y = -game.rng.unit();
                    e.data.insert("yAcc".into(), -game.rng.unit() * 0.2);
                    game.sound("sndBat", e.pos);
                }
            }
            _ => continue,
        }
        *game.world.entity_mut(id).unwrap() = e;
    }
}

pub(super) fn follow_dummy(game: &mut Game, state: &OpeningState) {
    if let Some(dummy) = state.dummy.and_then(|id| game.world.entity(id)) {
        game.camera = Vec2::new(
            intro_camera_x(game.camera.x, dummy.pos.x, game.world.width as f64 * 16.0),
            0.0,
        );
    }
}
