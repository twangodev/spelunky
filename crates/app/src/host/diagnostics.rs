#[cfg(target_arch = "wasm32")]
use super::App;
use super::Screen;
use crate::{scene, viewport::Viewport};
use spelunky_core::Game;

#[cfg(target_arch = "wasm32")]
pub(super) struct BrowserDiagnostics {
    render_sequence: u64,
    source_step: Option<js_sys::Function>,
}

#[cfg(target_arch = "wasm32")]
impl BrowserDiagnostics {
    pub(super) fn new() -> Self {
        Self {
            render_sequence: 0,
            source_step: test_source_step_callback(),
        }
    }

    pub(super) fn publish_source_step(&self, game: &Game) {
        if let Some(callback) = &self.source_step {
            publish_test_source_step(callback, game);
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn test_mode_enabled(window: &web_sys::Window) -> bool {
    js_sys::Reflect::get(window, &"__SPELUNKY_TEST_MODE__".into())
        .ok()
        .and_then(|value| value.as_bool())
        == Some(true)
}

#[cfg(target_arch = "wasm32")]
impl App {
    pub(super) fn publish_lifecycle_diagnostics(&self) {
        use wasm_bindgen::JsCast;
        let Some(window) = web_sys::window().filter(test_mode_enabled) else {
            return;
        };
        let key = "__spelunkyTest".into();
        let Some(previous) = js_sys::Reflect::get(&window, &key)
            .ok()
            .and_then(|v| v.dyn_into::<js_sys::Object>().ok())
        else {
            return;
        };
        // Focus loss suppresses redraws. Keep the last frame and its sequence
        // intact, and publish a separate sample with the current host flags.
        let sample = js_sys::Object::assign(&js_sys::Object::new(), &previous);
        let _ = js_sys::Reflect::set(&sample, &"hostFocused".into(), &self.focused.into());
        let _ = js_sys::Reflect::set(&sample, &"hostOccluded".into(), &self.occluded.into());
        let _ = js_sys::Reflect::set(&window, &key, &sample);
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn publish_frame_diagnostics(&mut self, alpha: f64) {
        self.browser_diagnostics.render_sequence =
            self.browser_diagnostics.render_sequence.wrapping_add(1);
        let Some(window) = web_sys::window() else {
            return;
        };
        if !test_mode_enabled(&window) {
            return;
        }
        let mut snapshot = test_snapshot(
            self.screen,
            &self.game,
            alpha,
            self.store.data.settings.pixel_snap,
        );
        snapshot["rendererReady"] = serde_json::Value::Bool(self.graphics.is_some());
        snapshot["hostFocused"] = serde_json::Value::Bool(self.focused);
        snapshot["hostOccluded"] = serde_json::Value::Bool(self.occluded);
        snapshot["renderSequence"] = self.browser_diagnostics.render_sequence.into();
        apply_viewport_snapshot(
            &mut snapshot,
            &self.game,
            self.viewport(),
            self.store.data.settings.pixel_snap,
        );
        snapshot["sourceMessage"] = self.messages.drawn_dialogue.as_ref().map(|message| {
            serde_json::json!({
                "first": message.first, "second": message.second,
                "timer": self.game.presentation().data.get("source_message_begin_timer").copied().unwrap_or(0.),
            })
        }).unwrap_or(serde_json::Value::Null);
        if let Ok(value) = js_sys::JSON::parse(&snapshot.to_string()) {
            let _ = js_sys::Reflect::set(&window, &"__spelunkyTest".into(), &value);
        }
    }
}

#[cfg(any(test, target_arch = "wasm32"))]
fn adaptive_actor_snapshot(game: &Game) -> (Vec<serde_json::Value>, usize) {
    // Explicit fixture families only; include parked source instances as well
    // as published world instances. This reads state and never schedules work.
    let mut selected: Vec<_> = game
        .world
        .entities
        .iter()
        .map(|entity| (entity, false))
        .chain(
            game.dispatcher
                .hidden_entities()
                .iter()
                .map(|entity| (entity, true)),
        )
        .filter(|(entity, _)| {
            matches!(
                entity.object.as_str(),
                "oSnake" | "oShopkeeper" | "oSpringTrap"
            )
        })
        .collect();
    selected.sort_by_key(|(entity, _)| entity.id);
    let total = selected.len();
    let records = selected
        .into_iter()
        .take(64)
        .map(|(entity, hidden)| {
            serde_json::json!({
                "id": entity.id.to_string(), "object": entity.object, "hidden": hidden,
                "alive": entity.alive, "engineActive": entity.engine_active,
                "x": entity.pos.x, "y": entity.pos.y,
                "previousX": entity.previous_pos.x, "previousY": entity.previous_pos.y,
                "sprite": entity.sprite, "frame": entity.animation,
            })
        })
        .collect();
    (records, total)
}

#[cfg(target_arch = "wasm32")]
fn test_source_step_callback() -> Option<js_sys::Function> {
    use wasm_bindgen::JsCast;

    let window = web_sys::window()?;
    if !test_mode_enabled(&window) {
        return None;
    }
    js_sys::Reflect::get(&window, &"__spelunkySourceStep".into())
        .ok()?
        .dyn_into()
        .ok()
}

#[cfg(target_arch = "wasm32")]
fn publish_test_source_step(callback: &js_sys::Function, game: &Game) {
    let player = &game.player;
    let snapshot = serde_json::json!({
        "tick": game.tick,
        "player": {
            "x": player.pos.x, "y": player.pos.y, "vy": player.vel.y,
            "state": format!("{:?}", player.state), "grounded": player.grounded,
        },
    });
    if let Ok(value) = js_sys::JSON::parse(&snapshot.to_string()) {
        let _ = callback.call1(&wasm_bindgen::JsValue::UNDEFINED, &value);
    }
}

#[cfg(any(test, target_arch = "wasm32"))]
pub(super) fn test_snapshot(
    screen: Screen,
    game: &Game,
    alpha: f64,
    pixel_snap: bool,
) -> serde_json::Value {
    let presentation = game.presentation();
    let alpha = if presentation.flags.contains("render_discontinuity") {
        1.
    } else {
        alpha
    };
    let player = &game.player;
    let drawn_player = &presentation.player;
    let rendered = scene::interpolated_move_to(drawn_player.previous_pos, drawn_player.pos, alpha);
    let camera =
        scene::interpolated_move_to(presentation.previous_camera, presentation.camera, alpha);
    let screen_pos = spelunky_core::Vec2::new(rendered.x - camera.x, rendered.y - camera.y);
    let screen_x = if pixel_snap {
        screen_pos.x.round()
    } else {
        screen_pos.x
    };
    let screen_y = if pixel_snap {
        screen_pos.y.round()
    } else {
        screen_pos.y
    };
    let view = game.simulation_view_rect();
    let (actors, actor_count) = adaptive_actor_snapshot(game);
    let (draw_actors, draw_actor_count) = adaptive_actor_snapshot(presentation);
    let flares: Vec<_> = game
        .world
        .entities
        .iter()
        .filter(|entity| entity.alive && spelunky_core::catalog::is_a(&entity.object, "oFlare"))
        .map(|entity| {
            serde_json::json!({
                "id": entity.id, "x": entity.pos.x, "y": entity.pos.y,
                "dist_to_player": entity.data.get("dist_to_player"),
            })
        })
        .collect();
    let screen_name = match screen {
        Screen::Settings(_) => "Settings".to_owned(),
        Screen::Cheats(_) => "Cheats".to_owned(),
        _ => format!("{screen:?}"),
    };
    let mut snapshot = serde_json::json!({
        "screen": screen_name, "state": format!("{:?}", game.state),
        "tick": game.tick, "levelTick": game.level_tick, "alpha": alpha,
        "seed": game.seed.to_string(),
        "rngAlgorithm": game.rng.algorithm(),
        "simulationVersion": game.simulation_version(),
        "rngState": game.rng.state_bits().to_string(),
        "deathTicks": game.data.get("death_ticks").copied().unwrap_or(0.),
        "money": player.money,
        "sourceTimeMs": game.source_elapsed_ms(),
        "opening": game.opening.as_ref().map(|opening| serde_json::json!({
            "kind": format!("{:?}", opening.kind), "stage": opening.stage,
            "drawStatus": opening.draw_status, "canPause": opening.can_pause,
            "playerPresent": opening.player_present, "fadeLevel": opening.fade_level,
        })),
        "gameOver": {
            "drawStatus": game.game_over.draw_status, "moneyCount": game.game_over.money_count,
            "acknowledged": game.game_over.acknowledged,
            "destination": game.game_over.destination.map(|destination| format!("{destination:?}")),
        },
        "ending": game.ending.as_ref().map(|ending| serde_json::json!({
            "kind": format!("{:?}", ending.kind), "stage": format!("{:?}", ending.stage),
            "stageTick": ending.stage_tick, "drawStatus": ending.draw_status,
            "drawLoot": ending.draw_loot,
            "levelMoney": ending.level_money(),
            "moneyCount": ending.money_count, "bonusAwarded": ending.bonus_awarded,
            "recordReady": ending.record_ready, "sourceTimeMs": ending.source_time_ms,
            "shortcutUsed": ending.shortcut_used, "fadeLevel": ending.fade_level,
            "fadeIn": ending.fade_in, "fadeOut": ending.fade_out,
            "creditsPage": ending.credits_page,
        })),
        "darkness": game.data.get("darkness"),
        "darkness_lerp": game.data.get("darkness_lerp"),
        "flares": flares,
        "lighting": scene::lighting_diagnostics(game, alpha),
        "world": {
            "name": game.world.name, "width": game.world.width, "height": game.world.height,
            "level": game.world.level, "entityCount": game.world.entities.len(),
            "dark": game.world.dark,
            "entrance": {"x": game.world.entrance.x, "y": game.world.entrance.y},
            "exit": {"x": game.world.exit.x, "y": game.world.exit.y},
        },
        "player": {
            "x": player.pos.x, "y": player.pos.y,
            "previousX": player.previous_pos.x, "previousY": player.previous_pos.y,
            "vx": player.vel.x, "vy": player.vel.y, "state": format!("{:?}", player.state),
            "grounded": player.grounded, "sprite": player.sprite,
            "health": player.health, "stun": player.stun, "invincible": player.invincible,
            "bombs": player.bombs, "ropes": player.ropes,
            "dist_to_nearest_light_source": player.data.get("dist_to_nearest_light_source"),
        },
        "rendered": {
            "x": rendered.x, "y": rendered.y, "screenX": screen_x, "screenY": screen_y,
            "previousX": drawn_player.previous_pos.x, "previousY": drawn_player.previous_pos.y,
            "currentX": drawn_player.pos.x, "currentY": drawn_player.pos.y,
            "sprite": drawn_player.sprite, "frame": drawn_player.animation,
        },
        "camera": {
            "x": presentation.camera.x, "y": presentation.camera.y,
            "previousX": presentation.previous_camera.x, "previousY": presentation.previous_camera.y,
            "renderedX": camera.x, "renderedY": camera.y,
            "authoritativeX": game.camera.x, "authoritativeY": game.camera.y,
        },
    });
    // Keep the existing large macro unchanged; add diagnostics separately so
    // both native cfg(test) and Wasm stay within the crate's recursion limit.
    snapshot["simulationView"] = serde_json::to_value(game.simulation_view)
        .expect("validated simulation view has finite serializable dimensions");
    snapshot["simulationViewRect"] =
        serde_json::json!({"x": view.x, "y": view.y, "w": view.w, "h": view.h});
    snapshot["actorSnapshotLimit"] = 64.into();
    snapshot["actorCounts"] =
        serde_json::json!({"authoritative": actor_count, "draw": draw_actor_count});
    snapshot["actors"] = serde_json::Value::Array(actors);
    snapshot["drawActors"] = serde_json::Value::Array(draw_actors);
    snapshot
}
#[cfg(any(test, target_arch = "wasm32"))]
pub(super) fn apply_viewport_snapshot(
    snapshot: &mut serde_json::Value,
    game: &Game,
    viewport: Viewport,
    pixel_snap: bool,
) {
    let [ui_x, ui_y] = viewport.ui_origin();
    snapshot["viewport"] = serde_json::json!({
        "surfaceWidth": viewport.surface_width,
        "surfaceHeight": viewport.surface_height,
        "logicalWidth": viewport.width,
        "logicalHeight": viewport.height,
        "scale": viewport.scale,
        "uiOriginX": ui_x,
        "uiOriginY": ui_y,
    });
    let Some(x) = snapshot["camera"]["renderedX"].as_f64() else {
        return;
    };
    let Some(y) = snapshot["camera"]["renderedY"].as_f64() else {
        return;
    };
    let presentation = game.presentation();
    let canonical_camera = spelunky_core::Vec2::new(x, y);
    let camera = if viewport.width != 320. || viewport.height != 240. {
        viewport.camera(
            canonical_camera,
            presentation.world.width as f64 * 16.,
            presentation.world.height as f64 * 16.,
        )
    } else {
        canonical_camera
    };
    snapshot["camera"]["renderedX"] = camera.x.into();
    snapshot["camera"]["renderedY"] = camera.y.into();
    for (coordinate, camera_position, key) in
        [("x", camera.x, "screenX"), ("y", camera.y, "screenY")]
    {
        if let Some(position) = snapshot["rendered"][coordinate].as_f64() {
            let projected = position - camera_position;
            snapshot["rendered"][key] = if pixel_snap {
                projected.round()
            } else {
                projected
            }
            .into();
        }
    }
}
