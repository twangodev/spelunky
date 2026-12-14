//! Projects the simulation's Draw snapshot into render quads.
use rustc_hash::FxHashSet;
#[cfg(test)]
use spelunky_core::PlayerState;
use spelunky_core::items::collectibles::embedded_treasure_object;
use spelunky_core::{Area, Entity, Game, GenerationRevision, Tile, Vec2, catalog, items};

#[cfg(test)]
use crate::renderer::QuadBlend;
use crate::{
    atlas::{Atlas, AtlasFrame, subimage},
    renderer::DrawQuad,
    viewport::Viewport,
};

mod hud;
mod layers;
mod lighting;
mod overlay;
mod primitives;

use layers::{LayerSource, SceneLayers};
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use lighting::lighting_diagnostics;
#[cfg(test)]
use lighting::{darkness, illumination, red_lamp_distances, scene_lights};
use lighting::{darkness_enabled, darkness_in_view, source_mask_rgb};
pub use overlay::{game_over_overlay, source_message};
pub use primitives::rect;
pub(crate) use primitives::{Panel, translate_quads};
use primitives::{Sprites, WHITE};

fn interpolated(previous: Vec2, current: Vec2, alpha: f64) -> Vec2 {
    // Normal teleports reset previous positions in core. This also protects
    // imported snapshots and abrupt camera/level resets from sweeping the view.
    if previous.distance(current) > 64.0 {
        current
    } else {
        previous.lerp(current, alpha)
    }
}

fn interpolated_angle(previous: f64, current: f64, alpha: f64) -> f64 {
    if !previous.is_finite() || !current.is_finite() || !alpha.is_finite() {
        return current;
    }
    let delta = (current - previous + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
        - std::f64::consts::PI;
    previous + delta * alpha.clamp(0.0, 1.0)
}

pub(crate) fn interpolated_move_to(previous: Vec2, current: Vec2, alpha: f64) -> Vec2 {
    // Classic moveTo resolves horizontal motion before vertical motion.
    // Follow that same L-shaped route between simulation ticks so high-refresh
    // presentation cannot cut a collision-safe corner.
    if previous.distance(current) > 64.0 || !alpha.is_finite() {
        return current;
    }
    let alpha = alpha.clamp(0.0, 1.0);
    let dx = current.x - previous.x;
    let dy = current.y - previous.y;
    let horizontal = dx.abs();
    let vertical = dy.abs();
    let distance = (horizontal + vertical) * alpha;
    if distance <= horizontal && horizontal > 0.0 {
        Vec2::new(previous.x + dx.signum() * distance, previous.y)
    } else if vertical > 0.0 {
        Vec2::new(
            current.x,
            previous.y + dy.signum() * (distance - horizontal).clamp(0.0, vertical),
        )
    } else {
        current
    }
}

fn screen_position(point: Vec2, camera: Vec2, pixel_snap: bool) -> [f32; 2] {
    let position = [(point.x - camera.x) as f32, (point.y - camera.y) as f32];
    if pixel_snap {
        position.map(f32::round)
    } else {
        position
    }
}

fn actor_sprite<'a>(
    game: &Game,
    atlas: &'a Atlas,
    entity: &'a Entity,
) -> Option<(&'a str, &'a [AtlasFrame], i32)> {
    if entity.object == "oTerrainMetadata" || entity.value("hidden") == 1.0 {
        return None;
    }
    let definition = catalog::object(&entity.object);
    let default_visible = definition.is_none_or(|def| def.visible);
    if entity.value_or("visible", f64::from(default_visible)) == 0.0 {
        return None;
    }
    let (name, frames) = if let Some(frames @ [_, ..]) = atlas.frames(&entity.sprite) {
        (entity.sprite.as_str(), frames)
    } else {
        // A named fallback can still draw its attachments without body artwork.
        let name = definition?.sprite_name()?;
        (name, atlas.frames(name).unwrap_or_default())
    };
    let depth = if let Some(&depth) = entity.data.get("depth") {
        depth as i32
    } else if entity.object == "oGenerationDecoration" {
        match name {
            "bgKaliBody" => 10001,
            "bgLadyXoc" => 99,
            "bgDiceSign" => 9004,
            _ => 9005,
        }
    } else if game.generation_revision == GenerationRevision::SourceClassicV2
        && catalog::is_a(&entity.object, "oItem")
    {
        if game.player.has("Spectacles") {
            51
        } else {
            101
        }
    } else {
        definition.map_or(60, |def| def.depth)
    };
    Some((name, frames, depth))
}

fn entity_position(game: &Game, entity: &Entity, alpha: f64) -> Vec2 {
    let grabbed_monkey = entity.object == "oMonkey" && entity.state == 7;
    let attached = (entity.held && game.player.held == Some(entity.id))
        || matches!(
            entity.object.as_str(),
            "oWhip" | "oWhipPre" | "oMachetePre" | "oMattockPre" | "oSlash" | "oMattockHit"
        )
        || grabbed_monkey;
    if attached {
        // Source Step events attach these objects to the character, including
        // their very first frame. GRAB monkeys also set their position directly
        // from the Player each Step. Interpolating their independent previous
        // positions detaches attacks and makes monkeys cut across the owner's
        // collision-resolved path; only the owner's motion is continuous.
        let owner = interpolated_move_to(game.player.previous_pos, game.player.pos, alpha);
        Vec2::new(
            owner.x + entity.pos.x - game.player.pos.x,
            owner.y + entity.pos.y - game.player.pos.y,
        )
    } else if entity.object == "oDamsel"
        && matches!(entity.sprite.as_str(), "sDamselExit2" | "sPExit")
    {
        // oDamsel snaps to the exit door after inherited oItem movement. That
        // coordinate change is a source teleport, not a path through the room.
        entity.pos
    } else if source_uses_axis_resolved_motion(&entity.object) {
        // These source Step families resolve horizontal motion before vertical
        // motion through moveTo. Keep high-refresh interpolation on that same
        // collision-safe path rather than cutting a diagonal through corners.
        interpolated_move_to(entity.previous_pos, entity.pos, alpha)
    } else {
        interpolated(entity.previous_pos, entity.pos, alpha)
    }
}

fn source_uses_axis_resolved_motion(object: &str) -> bool {
    // The source oItem, oEnemy, oTreasure, and oDetritus Step bodies all call
    // moveTo; their descendants inherit or invoke that path. oBoulder has its
    // own Step that calls moveTo while inheriting from oMovingSolid.
    catalog::is_any_a(object, &["oItem", "oEnemy", "oTreasure", "oDetritus"])
        || object == "oBoulder"
}

fn presented_entity_position(game: &Game, entity: &Entity, alpha: f64, frozen: bool) -> Vec2 {
    if frozen {
        entity.pos
    } else {
        entity_position(game, entity, alpha)
    }
}

fn entity_sprite_placement(entity: &Entity, x: f32) -> (f32, bool) {
    let object = entity.object.as_str();
    // These bosses draw directional sprites without the inherited flip.
    if matches!(object, "oJaws" | "oYetiKing" | "oTombLord") {
        return (x, false);
    }
    let enemy = catalog::is_a(object, "oEnemy");
    let mirrored = match object {
        "oPDummy6" => true,
        "oPDummy" | "oPDummy2" | "oPDummy3" => entity.facing > 0,
        _ if enemy => spelunky_core::enemies::source_facing(entity) > 0,
        // Ordinary instances retain their image_xscale. Their direction or
        // chosen sprite (for example, a left muzzle flash) doesn't set it.
        _ => entity.value("image_xscale") < 0.0,
    };
    // Inherited oEnemy Draw compensates for the origin flip by exactly 16 pixels.
    let draw_x = if mirrored && enemy { x + 16.0 } else { x };
    (draw_x, mirrored)
}

fn entity_opacity(game: &Game, entity: &Entity, alpha: f64) -> f32 {
    let current = entity.value_or("image_alpha", 1.0).clamp(0.0, 1.0);
    if entity.object != "oWeb" {
        return current as f32;
    }
    let previous = game
        .render_history
        .web_alpha
        .get(&entity.id)
        .map_or(current, |sample| sample.clamp(0.0, 1.0));
    match alpha {
        _ if !previous.is_finite() || !current.is_finite() => current as f32,
        0.0 => previous as f32,
        1.0 => current as f32,
        _ => (previous + (current - previous) * alpha).clamp(0.0, 1.0) as f32,
    }
}

fn entity_rotation(game: &Game, entity: &Entity, alpha: f64) -> f64 {
    // Fish Bone inherits oItem Draw's zero angle while its collision mask rotates.
    if entity.object == "oFishBone" {
        return 0.0;
    }
    let current = entity.value("rotation");
    if entity.object != "oArrow" {
        return current;
    }
    let history = &game.render_history;
    let key = (entity.id, entity.creation_serial);
    let previous = if game.level_tick == history.arrow_level_tick.saturating_add(1)
        && let Some(&angle) = history.arrow_rotation.get(&key)
    {
        angle
    } else {
        current
    };
    interpolated_angle(previous, current, alpha)
}

impl Sprites<'_> {
    fn player(&self, layer: &mut Vec<DrawQuad>, game: &Game, [x, y]: [f32; 2], alpha: f64) -> i32 {
        let player = &game.player;
        let jetpack = player.has("Jetpack") || player.has("jetpack");
        let climbing = spelunky_core::player::source_climbing(game) || player.is_exiting();
        // characterDrawEvent's early back-jetpack branch bypasses redColor.
        // Whipping uses the ordinary tinted character and side jetpack instead.
        let back_jetpack = jetpack && climbing && player.attack_timer == 0;
        if jetpack && !back_jetpack {
            let (pack, offset) = if player.facing > 0 {
                ("sJetpackRight", 4.0)
            } else {
                ("sJetpackLeft", -4.0)
            };
            self.draw(layer, pack, 0.0, [x - offset, y - 1.0]);
        }
        let frame = self
            .atlas
            .sprite(&player.sprite, player.animation)
            .or_else(|| self.atlas.sprite("sStandLeft", player.animation));
        if let Some(frame) = frame {
            let color = if back_jetpack {
                WHITE
            } else {
                player_color(game, alpha as f32)
            };
            self.draw_frame(layer, &frame, [x, y], player.facing > 0, color);
        }
        if back_jetpack {
            // characterDrawEvent draws the back-facing jetpack immediately
            // after the character, before its held-arrow decoration.
            self.draw(layer, "sJetpackBack", 0.0, [x, y]);
        }
        let held_arrow = player.value("hold_arrow");
        if held_arrow > 0.0 {
            let bomb = held_arrow == 2.0;
            let (name, dx, dy) = match (bomb, player.facing > 0) {
                (false, false) => ("sArrowLeft", -4.0, 1.0),
                (false, true) => ("sArrowRight", 4.0, 1.0),
                (true, false) => ("sBombArrowLeft", -4.0, 2.0),
                (true, true) => ("sBombArrowRight", 4.0, 2.0),
            };
            let frame = f64::from(bomb && player.value("bow_arrow_toggle") == 0.0);
            self.draw(layer, name, frame, [x + dx, y + dy]);
        }
        match player.data.get("depth") {
            Some(&depth) => depth as i32,
            None if player.value("burning") > 0.0 => 999,
            None => 50,
        }
    }

    /// Draw equipment behind the actor and return the foreground sprite, if any.
    fn prepare_attachments(
        &self,
        layer: &mut Vec<DrawQuad>,
        game: &Game,
        actor: &Entity,
        [x, y]: [f32; 2],
    ) -> Option<(&'static str, f64, [f32; 2])> {
        Some(match actor.object.as_str() {
            "oJaws" => {
                let (parts, offset) = match actor.sprite.as_str() {
                    "sJawsLeft" => (["sJawsBody1L", "sJawsBody2L", "sJawsBody3L"], 16.0),
                    "sJawsRight" => (["sJawsBody1R", "sJawsBody2R", "sJawsBody3R"], -48.0),
                    _ => return None, // The turn animation already contains the body.
                };
                let damage = match actor.health {
                    ..10 => 2,
                    10..20 => 1,
                    _ => 0,
                };
                (parts[damage], 0.0, [x + offset, y])
            }
            "oShopkeeper" | "oShopkeeper2"
                if actor.value("has_gun") > 0.0 && !matches!(actor.state, 0 | 5) =>
            {
                let (gun, offset) = if actor.facing > 0 {
                    ("sShotgunRight", 10.0)
                } else {
                    ("sShotgunLeft", 6.0)
                };
                (gun, 0.0, [x + offset, y + 10.0])
            }
            "oDice" if actor.value("rolled") == 0.0 && game.player.value("bet") > 0.0 => {
                ("sRedArrowDown", 0.0, [x, y - 12.0])
            }
            "oPDummy" | "oPDummy2" => {
                // Cinematic equipment follows the dummy, not the frozen gameplay character.
                let jetpack = game.player.has("Jetpack");
                if matches!(
                    actor.sprite.as_str(),
                    "sPExit" | "sDamselExit" | "sTunnelExit"
                ) {
                    return jetpack.then_some(("sJetpackBack", 0.0, [x, y]));
                }
                if jetpack {
                    self.draw(layer, "sJetpackRight", 0.0, [x - 4.0, y - 1.0]);
                }
                // The old held instance ID can point at an unrelated actor in the new room.
                let held = items::carried_object(actor.text.get("pickup_item")?)?;
                (catalog::sprite(held)?, actor.animation, [x + 4.0, y + 2.0])
            }
            object if items::draws_price_marker(object) && actor.value("cost") > 0.0 => {
                let history = &game.render_history;
                let key = (actor.id, actor.creation_serial);
                let frame = if history.price_marker_tick == Some(game.tick)
                    && let Some(&drawn) = history.price_marker_frames.get(&key)
                {
                    drawn
                } else {
                    actor.value("cimg")
                };
                ("sSmallCollect", frame, [x, y - 12.0])
            }
            _ => return None,
        })
    }
}

fn decoration_frame(
    entity: &Entity,
    atlas: &Atlas,
    name: &str,
    frames: &[AtlasFrame],
) -> Option<AtlasFrame> {
    let frame = *frames.first()?;
    if entity.data.contains_key("source_x") || entity.data.contains_key("source_y") {
        let crop = [
            entity.value("source_x"),
            entity.value("source_y"),
            entity.value_or("source_w", 16.0),
            entity.value_or("source_h", 16.0),
        ];
        if crop.iter().any(|&value| !value.is_finite() || value < 0.0) {
            return None;
        }
        return atlas.crop(frame, crop.map(|v| v as u32));
    }
    if name == "bgAlienShip" {
        let x = if entity.value("variant") > 0.0 { 32 } else { 0 };
        return atlas.crop(frame, [x, 0, 32, 64]);
    }
    Some(frame)
}

/// Unsupported generated graphic crops stay in the model and skip atlas drawing.
fn generated_graphic_quad(
    graphic: &spelunky_core::GeneratedGraphicTileSpec,
    atlas: &Atlas,
    camera: Vec2,
    pixel_snap: bool,
) -> Option<DrawQuad> {
    let source = graphic.source.map(|value| value as u32);
    if !graphic.visible
        || !graphic.depth.is_finite()
        || !graphic.alpha.is_finite()
        || source.map(f64::from) != graphic.source
    {
        return None;
    }
    let frame = atlas.region(&graphic.background, source)?;
    let position = graphic.position.lerp(graphic.position, 1.0);
    let [x, y] = screen_position(position, camera, pixel_snap);
    let width = (f64::from(frame.size[0]) * graphic.scale.x) as f32;
    let height = (f64::from(frame.size[1]) * graphic.scale.y) as f32;
    let rect = [x, y, width, height];
    if !rect.into_iter().all(f32::is_finite) {
        return None;
    }
    let [r, g, b, _] = graphic.color.to_le_bytes();
    let [r, g, b] = [r, g, b].map(|value| f32::from(value) / 255.0);
    Some(frame.quad(rect, [r, g, b, graphic.alpha.clamp(0.0, 1.0) as f32]))
}

#[cfg(test)]
pub fn game_scene(game: &Game, alpha: f64, pixel_snap: bool, atlas: &Atlas) -> Vec<DrawQuad> {
    game_scene_in_view(game, alpha, pixel_snap, atlas, Viewport::canonical())
}

fn active_entities(game: &Game) -> impl Iterator<Item = &Entity> + Clone {
    game.world
        .entities
        .iter()
        .filter(|entity| entity.alive && entity.engine_active)
}

fn frozen_instances<'a>(
    game: &'a Game,
    view: Viewport,
    visible_ids: &'a mut FxHashSet<u64>,
) -> (
    impl Iterator<Item = &'a Entity> + Clone,
    impl Iterator<Item = (usize, &'a Tile)>,
) {
    let dispatcher = &game.dispatcher;
    let (actors, tiles) = if view.has_canonical_extent() {
        Default::default()
    } else {
        (dispatcher.hidden_entities(), dispatcher.hidden_tiles())
    };
    if !actors.is_empty() {
        visible_ids.clear();
        visible_ids.extend(game.world.entities.iter().map(|entity| entity.id));
    }
    let visible_ids = &*visible_ids;
    let actors = actors
        .iter()
        .filter(move |actor| actor.alive && !visible_ids.contains(&actor.id));
    let tiles = tiles.iter().filter_map(|(index, tile)| {
        let cell = game.world.tiles.get(*index)?;
        cell.object.is_empty().then_some((*index, tile))
    });
    (actors, tiles)
}

fn tile_origin(index: usize, width: usize) -> Vec2 {
    Vec2::new((index % width) as f64 * 16.0, (index / width) as f64 * 16.0)
}

fn active_tiles(game: &Game) -> impl Iterator<Item = (usize, &Tile)> {
    game.world
        .tiles
        .iter()
        .enumerate()
        .filter(|(_, tile)| tile.engine_active)
}

fn embedded_sprite(game: &Game, metadata: &Entity) -> Option<(&'static str, Vec2, i32)> {
    if metadata.value("frozen_caveman") != 0.0 {
        // oIce places its caveman at the tile origin, in front of the depth-110 ice.
        let origin = metadata.pos + Vec2::new(-8.0, -8.0);
        return Some(("sFrozenCaveman", origin, 100));
    }
    if metadata.value("embedded_treasure") == 0.0 {
        return None;
    }
    let object = embedded_treasure_object(metadata.text.get("treasure")?);
    let treasure = catalog::is_a(object, "oTreasure");
    if !(game.player.has("Spectacles") || treasure && game.player.has("UdjatEye")) {
        return None;
    }
    let offset = Vec2::new(metadata.value("treasure_dx"), metadata.value("treasure_dy"));
    let depth = if treasure { 0 } else { 51 };
    Some((catalog::sprite(object)?, metadata.pos + offset, depth))
}

/// Host-owned output and scratch buffers reused between frames.
#[derive(Default)]
pub struct SceneBuffers {
    pub quads: Vec<DrawQuad>,
    layers: SceneLayers,
    visible_ids: FxHashSet<u64>,
}

#[cfg(test)]
pub fn game_scene_in_view(
    game: &Game,
    alpha: f64,
    pixel_snap: bool,
    atlas: &Atlas,
    view: Viewport,
) -> Vec<DrawQuad> {
    let mut buffers = SceneBuffers::default();
    game_scene_in_view_into(game, alpha, pixel_snap, atlas, view, &mut buffers);
    buffers.quads
}

pub fn game_scene_in_view_into(
    game: &Game,
    alpha: f64,
    pixel_snap: bool,
    atlas: &Atlas,
    view: Viewport,
    buffers: &mut SceneBuffers,
) {
    let SceneBuffers {
        quads,
        layers,
        visible_ids,
    } = buffers;
    quads.clear();
    let game = game.presentation();
    layers.begin(game);
    let discontinuity = game.flags.contains("render_discontinuity");
    let alpha = if !discontinuity && alpha.is_finite() {
        alpha.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let rotation_alpha = if discontinuity { 0.0 } else { alpha };
    // Keep camera follow phase-aligned with actors between fixed ticks. The
    // source moves actors on X and then Y; using the same path prevents a
    // tracked player from visibly drifting against a diagonally interpolated
    // viewport at high refresh rates.
    let canonical_camera = interpolated_move_to(game.previous_camera, game.camera, alpha);
    let camera = view.camera(
        canonical_camera,
        game.world.width as f64 * 16.0,
        game.world.height as f64 * 16.0,
    );
    let sprites = Sprites { atlas, view };
    // Preserve the source sample's signed-zero and nonfinite arithmetic.
    let draw_position =
        |position: Vec2| screen_position(position.lerp(position, alpha), camera, pixel_snap);
    let (hidden_entities, hidden_tiles) = frozen_instances(game, view, visible_ids);
    let active = active_entities(game);
    let entities = active
        .clone()
        .map(|entity| (false, entity))
        .chain(hidden_entities.clone().map(|entity| (true, entity)));
    let tiles = active_tiles(game)
        .chain(hidden_tiles)
        .filter(|(_, tile)| !tile.object.is_empty());
    // A cinematic uses the authored room's world, but its actors and Draw
    // controller replace the gameplay character, HUD and lighting pass.
    let cinematic = game
        .ending
        .as_ref()
        .filter(|ending| ending.stage != spelunky_core::ending::EndingStage::Exit);
    background_in_view(quads, game, camera, pixel_snap, atlas, view);
    let width = game.world.width.max(1);
    let mut terrain_overrides = vec![None; game.world.tiles.len()];
    // Active metadata takes precedence over borrowed inactive metadata.
    for entity in hidden_entities.chain(active) {
        if entity.object == "oTerrainMetadata"
            && entity.pos.x >= 0.0
            && entity.pos.y >= 0.0
            && entity.text.contains_key("terrain_sprite")
        {
            let x = (entity.pos.x / 16.0).floor() as usize;
            let y = (entity.pos.y / 16.0).floor() as usize;
            if let Some(cell) = terrain_overrides
                .chunks_mut(width)
                .nth(y)
                .and_then(|row| row.get_mut(x))
            {
                *cell = Some(entity);
            }
        }
    }
    let solid_sprite = match game.world.area {
        Area::Mines => "sBrick",
        Area::Jungle => "sLush",
        Area::Ice => "sDark",
        Area::Temple | Area::Boss => "sTemple",
    };
    for (index, tile) in tiles {
        let definition = catalog::object(&tile.object);
        if definition.is_some_and(|def| !def.visible) {
            continue;
        }
        let base_depth = definition.map_or(100, |def| def.depth);
        let (name, animation, depth) = if let Some(metadata) = terrain_overrides[index] {
            let name = metadata.text["terrain_sprite"].as_str();
            let depth = metadata.data.get("depth").map_or(base_depth, |&d| d as i32);
            (name, metadata.animation, depth)
        } else if let Some(name) = definition.and_then(catalog::ObjectDef::sprite_name) {
            (name, 0.0, base_depth)
        } else if tile.object == "oSolid" {
            (solid_sprite, 0.0, base_depth)
        } else {
            continue;
        };
        let position = screen_position(tile_origin(index, width), camera, pixel_snap);
        sprites.draw(&mut layers.sprites, name, animation, position);
        layers.finish(depth, LayerSource::Terrain(index, tile));
    }
    for (_, metadata) in entities
        .clone()
        .filter(|(_, entity)| entity.object == "oTerrainMetadata")
    {
        let Some((name, position, depth)) = embedded_sprite(game, metadata) else {
            continue;
        };
        sprites.draw(&mut layers.sprites, name, 0.0, draw_position(position));
        layers.finish(depth, LayerSource::Entity(metadata));
    }
    for (frozen, entity) in entities {
        let Some((name, frames, depth)) = actor_sprite(game, atlas, entity) else {
            continue;
        };
        // Hidden actors retain stale previous_pos while source simulation is frozen.
        let position = presented_entity_position(game, entity, alpha, frozen);
        let [x, y] = draw_position(position);
        let layer = &mut layers.sprites;
        let actor_start = layer.len();
        if entity.object == "oHintHand" && (game.player.pos.x - (entity.pos.x + 8.0)).abs() < 8.0 {
            // oHintHand Draw uses room coordinates, centered in the right
            // 320-pixel title view. Camera translation keeps the text attached
            // to that source view while walking between the title screens.
            let message = "PRESS UP TO ENTER!";
            let text_x = 320.0 + f64::from(primitives::centered_text_x(message.len()));
            let position = screen_position(Vec2::new(text_x, 216.0), camera, pixel_snap);
            Panel::new(layer, atlas).label(message, position, WHITE);
        }
        if entity.object == "oGenerationDecoration" {
            let Some(frame) = decoration_frame(entity, atlas, name, frames) else {
                continue;
            };
            let [width, height] = frame.size;
            layer.push(frame.quad([x, y, width, height], WHITE));
            layers.finish(depth, LayerSource::Entity(entity));
            continue;
        }
        let (draw_x, mirror) = entity_sprite_placement(entity, x);
        let foreground = sprites.prepare_attachments(layer, game, entity, [x, y]);
        if let Some(frame) = subimage(frames, entity.animation) {
            let opacity = entity_opacity(game, entity, alpha);
            sprites.draw_frame(layer, frame, [draw_x, y], mirror, [1.0, 1.0, 1.0, opacity]);
        }
        if let Some(quad) = layer[actor_start..].last_mut() {
            let rotation = entity_rotation(game, entity, rotation_alpha);
            if rotation.is_finite() {
                // Core velocity.atan2 uses screen-space y-down coordinates,
                // already the renderer's positive clockwise convention.
                quad.rotation = rotation as f32;
                quad.pivot = [draw_x - quad.rect[0], y - quad.rect[1]];
            }
        }
        if let Some((name, frame, position)) = foreground {
            sprites.draw(layer, name, frame, position);
        }
        if game.world.name == "rLevelEditor"
            && matches!(entity.object.as_str(), "oEntrance" | "oExit")
            && let Some(target) = entity.text.get("leadsTo")
            && !target.is_empty()
        {
            Panel::new(layer, atlas).label(target, [x, y], WHITE);
        }
        layers.finish(depth, LayerSource::Entity(entity));
    }
    let player = &game.player;
    if cinematic.is_none()
        && player.data.get("visible") != Some(&0.0)
        && player.value("hidden") != 1.0
        && player.value("blink_toggle") != 1.0
    {
        let position = interpolated_move_to(player.previous_pos, player.pos, alpha);
        let [x, y] = screen_position(position, camera, pixel_snap);
        if player.value("parachute_open") > 0.0
            && !active_entities(game).any(|entity| entity.object == "oParachute")
        {
            sprites.draw(&mut layers.sprites, "sParachute", 0.0, [x - 8.0, y - 16.0]);
            layers.finish(900, LayerSource::Parachute);
        }
        let depth = sprites.player(&mut layers.sprites, game, [x, y], alpha);
        layers.finish(depth, LayerSource::Player);
    }
    for tile in &game.world.generated_graphic_tiles {
        if let Some(quad) = generated_graphic_quad(&tile.graphic, atlas, camera, pixel_snap) {
            layers.sprites.push(quad);
            layers.finish(tile.graphic.depth, LayerSource::GeneratedGraphic);
        }
    }
    layers.append_to(quads);
    if cinematic.is_none() && darkness_enabled(game) {
        darkness_in_view(quads, game, camera, alpha, view);
    }
    overlay::draw(quads, game, cinematic, alpha, camera, atlas, view);
}

#[cfg(test)]
fn background(
    quads: &mut Vec<DrawQuad>,
    game: &Game,
    camera: Vec2,
    pixel_snap: bool,
    atlas: &Atlas,
) {
    background_in_view(
        quads,
        game,
        camera,
        pixel_snap,
        atlas,
        Viewport::canonical(),
    );
}

fn background_in_view(
    quads: &mut Vec<DrawQuad>,
    game: &Game,
    camera: Vec2,
    pixel_snap: bool,
    atlas: &Atlas,
    view: Viewport,
) {
    let sprites = Sprites { atlas, view };
    let canonical = view.has_canonical_extent();
    let (name, tiled) = match game.world.name.as_str() {
        "rEnd" | "rEndCustom" | "rTransition1" | "rTransition1x" | "rTransition2"
        | "rTransition2x" | "rTransition3" | "rTransition3x" => ("bgCave", true),
        "rTransition4" => ("bgTemple", true),
        "rEnd3" | "rCredits2" => ("bgClouds", false),
        "rIntro" | "rCredits1" => ("backgroundNight", true),
        // Preserve its authored center panel; repeat the existing background
        // beyond that panel only when the display reveals additional world.
        "rEnd2" if !canonical => ("sEnd2BG", true),
        "rEnd2" => return,
        _ if matches!(game.world.area, Area::Temple | Area::Boss) => ("bgTemple", true),
        _ => ("bgCave", true),
    };
    let Some(frame) = atlas.sprite(name, 0.0) else {
        return;
    };
    let mut draw =
        |frame: &AtlasFrame, position| sprites.draw_frame(quads, frame, position, false, WHITE);
    let [width, height] = frame.size;
    if !tiled && canonical {
        draw(&frame, [-camera.x as f32, -camera.y as f32]);
        return;
    }
    let mut start_x = -(camera.x as f32).rem_euclid(width);
    let mut start_y = -(camera.y as f32).rem_euclid(height);
    if pixel_snap {
        start_x = start_x.round();
        start_y = start_y.round();
    }
    let mut y = start_y;
    while y < view.height {
        let mut x = start_x;
        while x < view.width {
            draw(&frame, [x, y]);
            x += width;
        }
        y += height;
    }

    // rLevel2.xml authors these two full-width scenery rows at the bottom of
    // the Ice room. They sit behind the open abyss and fade the tiled cave
    // background to black; the source objects are static oMenu descendants.
    // Custom editor rooms use rLoadLevel and do not inherit these room objects.
    if game.world.area == Area::Ice && !game.flags.contains("custom") {
        // Greater GameMaker depths draw first, so preserve the oBlackBG then
        // oBlackFadeUp ordering where their one-pixel overlap is visible.
        for (sprite_name, world_y) in [("sBlack", 592.0_f32), ("sBlackFadeUp", 576.0_f32)] {
            let Some(frame) = atlas.sprite(sprite_name, 0.0) else {
                continue;
            };
            for x in 0..42 {
                draw(
                    &frame,
                    [x as f32 * 16.0 - camera.x as f32, world_y - camera.y as f32],
                );
            }
        }
    }
}

fn player_tint(red: f64) -> [f32; 4] {
    if red > 0.0 {
        let [r, g, b] = source_mask_rgb(200.0 + red, 0.0, 0.0);
        [r as f32, g as f32, b as f32, 1.0]
    } else {
        WHITE
    }
}

fn player_color(game: &Game, alpha: f32) -> [f32; 4] {
    let previous = player_tint(game.render_history.player_red_color);
    let current = player_tint(game.player.value("red_color"));
    match alpha {
        0.0 => previous,
        1.0 => current,
        _ => std::array::from_fn(|i| previous[i] + (current[i] - previous[i]) * alpha),
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "inherited_enemy_draw_tests.rs"]
mod inherited_enemy_draw_tests;

#[cfg(test)]
#[path = "ghost_player_visibility_draw_tests.rs"]
mod ghost_player_visibility_draw_tests;

#[cfg(test)]
#[path = "configured_whip_draw_tests.rs"]
mod configured_whip_draw_tests;

#[cfg(test)]
#[path = "hawkman_worship_draw_tests.rs"]
mod hawkman_worship_draw_tests;

#[cfg(test)]
#[path = "weapon_default_draw_tests.rs"]
mod weapon_default_draw_tests;

#[cfg(test)]
#[path = "source_red_lamp_begin_tests.rs"]
mod source_red_lamp_begin_tests;

#[cfg(test)]
#[path = "scene_generated_graphics_tests.rs"]
mod generated_graphics_tests;

#[cfg(test)]
#[path = "scene_draw_order_tests.rs"]
mod draw_order_tests;
