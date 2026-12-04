//! Builds a presentation snapshot without advancing simulation or animation.
#[cfg(test)]
use spelunky_core::PlayerState;
use spelunky_core::{Area, Entity, Game, Player, Vec2, catalog};
use std::collections::{HashMap, HashSet};

#[cfg(test)]
use crate::renderer::QuadBlend;
use crate::{atlas::Atlas, renderer::DrawQuad, viewport::Viewport};

mod carried_item;
mod hud;
mod layers;
mod lighting;
mod overlay;
mod primitives;

use carried_item::CarriedItemArt;
use layers::{InstanceDrawOrder, SceneLayers};
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use lighting::lighting_diagnostics;
#[cfg(test)]
use lighting::{darkness, illumination, red_lamp_distances, scene_lights};
use lighting::{darkness_enabled, darkness_in_view, source_mask_rgb};
pub use overlay::{game_over_overlay, source_message};
#[cfg(test)]
use primitives::sprite;
use primitives::{WHITE, sprite_in_view};
pub use primitives::{rect, text};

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

fn screen_player(
    previous: Vec2,
    current: Vec2,
    camera: Vec2,
    alpha: f64,
    pixel_snap: bool,
) -> [f32; 2] {
    let point = interpolated_move_to(previous, current, alpha);
    let mut result = [(point.x - camera.x) as f32, (point.y - camera.y) as f32];
    if pixel_snap {
        result = result.map(f32::round);
    }
    result
}

fn screen(previous: Vec2, current: Vec2, camera: Vec2, alpha: f64, pixel_snap: bool) -> [f32; 2] {
    let point = interpolated(previous, current, alpha);
    let mut result = [(point.x - camera.x) as f32, (point.y - camera.y) as f32];
    if pixel_snap {
        result = result.map(f32::round);
    }
    result
}

pub(crate) fn presentation_entity_animation(
    entity: &Entity,
    current_sprite: Option<&str>,
    _alpha: f64,
) -> f64 {
    if current_sprite == Some(entity.sprite.as_str()) {
        entity.animation
    } else if entity.animation.is_finite() {
        // Animation End runs on the authoritative tick. If it destroys this
        // instance or changes its sprite, retain the last source subimage.
        entity.animation.floor()
    } else {
        entity.animation
    }
}

pub(crate) fn presentation_player_animation(
    player: &Player,
    current_sprite: &str,
    _alpha: f64,
) -> f64 {
    if current_sprite == player.sprite {
        player.animation
    } else if player.animation.is_finite() {
        player.animation.floor()
    } else {
        player.animation
    }
}

fn entity_sprite<'a>(atlas: &Atlas, entity: &'a Entity) -> Option<&'a str> {
    if atlas.sprite(&entity.sprite, entity.animation).is_some() {
        return Some(&entity.sprite);
    }
    catalog::sprite(&entity.object)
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
    catalog::is_a(object, "oItem")
        || catalog::is_a(object, "oEnemy")
        || catalog::is_a(object, "oTreasure")
        || catalog::is_a(object, "oDetritus")
        || object == "oBoulder"
}

fn presented_entity_position(game: &Game, entity: &Entity, alpha: f64, frozen: bool) -> Vec2 {
    if frozen {
        entity.pos
    } else {
        entity_position(game, entity, alpha)
    }
}

fn entity_draw_x(object: &str, x: f32, mirrored: bool) -> f32 {
    // oEnemy's inherited Draw event compensates by exactly 16 original
    // pixels. A raw origin flip would move its top-left-origin sprite into
    // the neighboring tile. Other objects retain their own origin semantics.
    if mirrored && catalog::is_a(object, "oEnemy") {
        x + 16.0
    } else {
        x
    }
}

fn entity_mirrored(entity: &Entity) -> bool {
    match entity.object.as_str() {
        // These bosses draw directional sprites without the inherited flip.
        "oJaws" | "oYetiKing" | "oTombLord" => false,
        "oPDummy6" => true,
        "oPDummy" | "oPDummy2" | "oPDummy3" => entity.facing > 0,
        object if catalog::is_a(object, "oEnemy") => {
            spelunky_core::enemies::source_facing(entity) > 0
        }
        // Ordinary instances retain their image_xscale. Their direction or
        // chosen sprite (for example, a left muzzle flash) doesn't set it.
        _ => entity
            .data
            .get("image_xscale")
            .is_some_and(|scale| *scale < 0.0),
    }
}

fn entity_draw_depth(game: &Game, entity: &Entity, fallback: i32) -> i32 {
    if let Some(depth) = entity.data.get("depth") {
        return *depth as i32;
    }
    if game.generation_revision == spelunky_core::GenerationRevision::SourceClassicV2
        && catalog::is_a(&entity.object, "oItem")
    {
        return if game.player.has("Spectacles") {
            51
        } else {
            101
        };
    }
    fallback
}

fn entity_draw_extras(
    layer: &mut Vec<DrawQuad>,
    game: &Game,
    entity: &Entity,
    current_sprite: Option<&str>,
    price_marker_frame: Option<f64>,
    atlas: &Atlas,
    x: f32,
    y: f32,
    animation_alpha: f64,
    view: Viewport,
) {
    let sprite =
        |quads: &mut Vec<DrawQuad>, atlas: &Atlas, name: &str, frame, x, y, mirrored, color| {
            sprite_in_view(quads, atlas, name, frame, x, y, mirrored, color, view);
        };
    if matches!(entity.object.as_str(), "oPDummy" | "oPDummy2") {
        // These source actors have their own Draw event. Equipment follows the
        // cinematic actor rather than the frozen gameplay character.
        let exiting = matches!(
            entity.sprite.as_str(),
            "sPExit" | "sDamselExit" | "sTunnelExit"
        );
        if game.player.has("Jetpack") && exiting {
            sprite(layer, atlas, "sJetpackBack", 0.0, x, y, false, WHITE);
        }
        if !exiting {
            // The gameplay world has been replaced. Its old held ID must not
            // resolve to an unrelated authored cinematic instance.
            let held_item = entity.text.get("pickup_item").and_then(|name| {
                CarriedItemArt::by_type(name).or_else(|| CarriedItemArt::by_object(name))
            });
            if let Some(item) = held_item {
                sprite(
                    layer,
                    atlas,
                    item.held_sprite,
                    presentation_entity_animation(entity, current_sprite, animation_alpha),
                    x + 4.0,
                    y + 2.0,
                    false,
                    WHITE,
                );
            }
        }
    }
    if entity.object == "oJaws" {
        let damage = if entity.health < 10 {
            3
        } else if entity.health < 20 {
            2
        } else {
            1
        };
        let (side, offset) = match entity.sprite.as_str() {
            "sJawsLeft" => ("L", 16.0),
            "sJawsRight" => ("R", -48.0),
            _ => ("", 0.0), // The turn animation already contains the body.
        };
        if !side.is_empty() {
            sprite(
                layer,
                atlas,
                &format!("sJawsBody{damage}{side}"),
                0.0,
                x + offset,
                y,
                false,
                WHITE,
            );
        }
    }
    if matches!(entity.object.as_str(), "oShopkeeper" | "oShopkeeper2")
        && entity.value("has_gun") > 0.0
        && !matches!(entity.state, 0 | 5)
    {
        let right = entity.facing > 0;
        sprite(
            layer,
            atlas,
            if right {
                "sShotgunRight"
            } else {
                "sShotgunLeft"
            },
            0.0,
            x + if right { 10.0 } else { 6.0 },
            y + 10.0,
            false,
            WHITE,
        );
    }
    if let Some(frame) = price_marker_frame {
        // Classic samples cimg, draws this icon, then advances cimg in its
        // source Draw phase. The scene reuses that sampled frame at any refresh.
        sprite(
            layer,
            atlas,
            "sSmallCollect",
            frame,
            x,
            y - 12.0,
            false,
            WHITE,
        );
    }
    if entity.object == "oDice"
        && entity.value("rolled") == 0.0
        && game.player.data.get("bet").copied().unwrap_or(0.0) > 0.0
    {
        sprite(
            layer,
            atlas,
            "sRedArrowDown",
            0.0,
            x,
            y - 12.0,
            false,
            WHITE,
        );
    }
}

/// Default Scene's atlas-backed generated graphic projection. This is a
/// presentation adapter, not a native tile raster/culling or conversion proof.
/// Unsupported nonfinite/fractional/negative crop data stays in model storage
/// and does not produce a guessed atlas rectangle.
fn generated_graphic_quad(
    graphic: &spelunky_core::GeneratedGraphicTileSpec,
    atlas: &Atlas,
    camera: Vec2,
    pixel_snap: bool,
) -> Option<DrawQuad> {
    if !graphic.visible
        || !graphic.depth.is_finite()
        || !graphic.position.x.is_finite()
        || !graphic.position.y.is_finite()
        || !graphic.scale.x.is_finite()
        || !graphic.scale.y.is_finite()
        || !graphic.alpha.is_finite()
        || graphic
            .source
            .iter()
            .any(|v| !v.is_finite() || *v < 0.0 || *v > f64::from(u32::MAX) || v.fract() != 0.0)
    {
        return None;
    }
    let frame = atlas.region(&graphic.background, graphic.source.map(|v| v as u32))?;
    let [x, y] = screen(graphic.position, graphic.position, camera, 1.0, pixel_snap);
    let width = (f64::from(frame.size[0]) * graphic.scale.x) as f32;
    let height = (f64::from(frame.size[1]) * graphic.scale.y) as f32;
    if ![x, y, width, height].iter().all(|v| v.is_finite()) {
        return None;
    }
    Some(DrawQuad {
        rect: [x, y, width, height],
        uv: frame.uv,
        color: [
            (graphic.color & 255) as f32 / 255.0,
            ((graphic.color >> 8) & 255) as f32 / 255.0,
            ((graphic.color >> 16) & 255) as f32 / 255.0,
            graphic.alpha.clamp(0.0, 1.0) as f32,
        ],
        ..DrawQuad::default()
    })
}

#[cfg(test)]
pub fn game_scene(game: &Game, alpha: f64, pixel_snap: bool, atlas: &Atlas) -> Vec<DrawQuad> {
    game_scene_in_view(game, alpha, pixel_snap, atlas, Viewport::canonical())
}

#[derive(Clone, Copy)]
enum EntityLocation {
    World(usize),
    Hidden(usize),
}

impl EntityLocation {
    fn entity(self, game: &Game) -> &Entity {
        match self {
            Self::World(index) => &game.world.entities[index],
            Self::Hidden(index) => &game.dispatcher.hidden_entities()[index],
        }
    }
}

/// Host-owned output and scratch buffers reused between frames.
#[derive(Default)]
pub struct SceneBuffers {
    pub quads: Vec<DrawQuad>,
    layers: SceneLayers,
    draw_order: InstanceDrawOrder,
    current_entities: HashMap<u64, EntityLocation>,
    visible_ids: HashSet<u64>,
    hidden_ids: HashSet<u64>,
    hidden_indices: Vec<usize>,
    terrain_sprite_metadata: HashMap<(usize, usize), EntityLocation>,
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
        draw_order,
        current_entities,
        visible_ids,
        hidden_ids,
        hidden_indices,
        terrain_sprite_metadata,
    } = buffers;
    quads.clear();
    layers.clear();
    current_entities.clear();
    visible_ids.clear();
    hidden_ids.clear();
    hidden_indices.clear();
    terrain_sprite_metadata.clear();
    let current_game = game;
    let game = current_game.presentation();
    let has_previous_arrow_draw =
        game.level_tick == game.render_history.arrow_level_tick.saturating_add(1);
    for (index, entity) in current_game.world.entities.iter().enumerate() {
        if entity.alive {
            current_entities.insert(entity.id, EntityLocation::World(index));
        }
    }
    for (index, entity) in current_game.dispatcher.hidden_entities().iter().enumerate() {
        if entity.alive {
            current_entities.insert(entity.id, EntityLocation::Hidden(index));
        }
    }
    draw_order.read_dispatcher(game);
    let discontinuity = game.flags.contains("render_discontinuity");
    let alpha = if !discontinuity && alpha.is_finite() {
        alpha.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let animation_alpha = if discontinuity { 0.0 } else { alpha };
    // Keep camera follow phase-aligned with actors between fixed ticks. The
    // source moves actors on X and then Y; using the same path prevents a
    // tracked player from visibly drifting against a diagonally interpolated
    // viewport at high refresh rates.
    let canonical_camera = interpolated_move_to(game.previous_camera, game.camera, alpha);
    let expanded = view.width != 320.0 || view.height != 240.0;
    let camera = view.camera(
        canonical_camera,
        game.world.width as f64 * 16.0,
        game.world.height as f64 * 16.0,
    );
    let sprite =
        |quads: &mut Vec<DrawQuad>, atlas: &Atlas, name: &str, frame, x, y, mirrored, color| {
            sprite_in_view(quads, atlas, name, frame, x, y, mirrored, color, view);
        };
    if expanded {
        visible_ids.extend(game.world.entities.iter().map(|entity| entity.id));
        for (index, entity) in game.dispatcher.hidden_entities().iter().enumerate() {
            if !visible_ids.contains(&entity.id) {
                hidden_indices.push(index);
                hidden_ids.insert(entity.id);
            }
        }
    }
    let hidden = hidden_indices
        .iter()
        .map(|&i| &game.dispatcher.hidden_entities()[i]);
    let entities = game
        .world
        .entities
        .iter()
        .filter(|entity| entity.engine_active)
        .chain(hidden.clone());
    // Keep visible grid traversal first; hidden storage is borrowed, never activated.
    let hidden_tile_storage = if expanded {
        game.dispatcher.hidden_tiles()
    } else {
        &[]
    };
    let hidden_tiles = hidden_tile_storage
        .iter()
        .filter(|(index, _)| {
            *index < game.world.tiles.len() && game.world.tiles[*index].object.is_empty()
        })
        .map(|(index, tile)| (*index, tile));
    let tiles = game
        .world
        .tiles
        .iter()
        .enumerate()
        .filter(|(_, tile)| !tile.object.is_empty() && tile.engine_active)
        .chain(hidden_tiles);
    // A cinematic uses the authored room's world, but its actors and Draw
    // controller replace the gameplay character, HUD and lighting pass.
    let cinematic = game
        .ending
        .as_ref()
        .filter(|ending| ending.stage != spelunky_core::ending::EndingStage::Exit);
    background_in_view(quads, game, camera, pixel_snap, atlas, view);
    // Active metadata takes precedence over borrowed inactive metadata.
    for (location, entity) in hidden_indices
        .iter()
        .map(|&i| {
            let location = EntityLocation::Hidden(i);
            (location, location.entity(game))
        })
        .chain(
            game.world
                .entities
                .iter()
                .enumerate()
                .filter(|(_, e)| e.engine_active)
                .map(|(i, e)| (EntityLocation::World(i), e)),
        )
    {
        if entity.alive
            && entity.object == "oTerrainMetadata"
            && entity.pos.x >= 0.0
            && entity.pos.y >= 0.0
            && entity.text.contains_key("terrain_sprite")
        {
            terrain_sprite_metadata.insert(
                (
                    (entity.pos.x / 16.0).floor() as usize,
                    (entity.pos.y / 16.0).floor() as usize,
                ),
                location,
            );
        }
    }
    for (index, tile) in tiles {
        if tile.object.is_empty() {
            continue;
        }
        let tile_x = index % game.world.width.max(1);
        let tile_y = index / game.world.width.max(1);
        let override_sprite = terrain_sprite_metadata
            .get(&(tile_x, tile_y))
            .map(|location| {
                let entity = location.entity(game);
                (
                    entity.text["terrain_sprite"].as_str(),
                    entity.animation,
                    entity.data.get("depth").map(|depth| *depth as i32),
                )
            });
        let Some(name) = override_sprite
            .map(|(name, _, _)| name)
            .or_else(|| catalog::sprite(&tile.object))
            .or_else(|| {
                (tile.object == "oSolid").then_some(match game.world.area {
                    Area::Mines => "sBrick",
                    Area::Jungle => "sLush",
                    Area::Ice => "sDark",
                    Area::Temple | Area::Boss => "sTemple",
                })
            })
        else {
            continue;
        };
        let position = Vec2::new(tile_x as f64 * 16.0, tile_y as f64 * 16.0);
        let [x, y] = screen(position, position, camera, alpha, pixel_snap);
        let definition = catalog::object(&tile.object);
        if definition.is_some_and(|def| !def.visible) {
            continue;
        }
        let layer_start = layers.sprites.len();
        let layer = &mut layers.sprites;
        sprite(
            layer,
            atlas,
            name,
            override_sprite.map_or(0.0, |(_, animation, _)| animation),
            x,
            y,
            false,
            WHITE,
        );
        let depth = override_sprite
            .and_then(|(_, _, depth)| depth)
            .unwrap_or_else(|| definition.map_or(100, |def| def.depth));
        layers.finish_instance(layer_start, depth, draw_order.terrain(index, tile));
    }
    for metadata in entities
        .clone()
        .filter(|entity| entity.alive && entity.object == "oTerrainMetadata")
    {
        let frozen = metadata.value("frozen_caveman") != 0.0;
        let embedded = metadata.value("embedded_treasure") != 0.0;
        if !frozen && !embedded {
            continue;
        }
        let (name, position, depth) = if frozen {
            // oIce Create places oFrozenCaveman at the tile's top left. Its
            // depth 100 draws it above the translucent ice at depth 110.
            (
                "sFrozenCaveman",
                Vec2::new(metadata.pos.x - 8.0, metadata.pos.y - 8.0),
                100,
            )
        } else {
            let Some(object) = metadata.text.get("treasure") else {
                continue;
            };
            let object = match object.as_str() {
                "Big Ruby" => "oRubyBig",
                "Big Sapphire" => "oSapphireBig",
                "Big Emerald" => "oEmeraldBig",
                "Ruby" => "oRuby",
                "Sapphire" => "oSapphire",
                "Emerald" => "oEmerald",
                "Diamond" => "oDiamond",
                name => name,
            };
            let treasure = catalog::is_a(object, "oTreasure");
            let spectacles = game.player.has("Spectacles");
            if !spectacles && !(treasure && game.player.has("UdjatEye")) {
                continue;
            }
            let Some(name) = catalog::sprite(object) else {
                continue;
            };
            (
                name,
                Vec2::new(
                    metadata.pos.x + metadata.value("treasure_dx"),
                    metadata.pos.y + metadata.value("treasure_dy"),
                ),
                if treasure { 0 } else { 51 },
            )
        };
        let [x, y] = screen(position, position, camera, alpha, pixel_snap);
        let layer_start = layers.sprites.len();
        let layer = &mut layers.sprites;
        sprite(layer, atlas, name, 0.0, x, y, false, WHITE);
        layers.finish_instance(layer_start, depth, draw_order.entity(metadata));
    }
    for entity in entities.clone().filter(|entity| entity.alive) {
        if entity.data.get("visible") == Some(&0.0)
            || entity.data.get("hidden") == Some(&1.0)
            || entity.object == "oTerrainMetadata"
        {
            continue;
        }
        let definition = catalog::object(&entity.object);
        if definition.is_some_and(|def| !def.visible) && !entity.data.contains_key("visible") {
            continue;
        }
        let Some(name) = entity_sprite(atlas, entity) else {
            continue;
        };
        // Hidden actors retain stale previous_pos while source simulation is frozen.
        let position =
            presented_entity_position(game, entity, alpha, hidden_ids.contains(&entity.id));
        let [x, y] = screen(position, position, camera, alpha, pixel_snap);
        let layer_start = layers.sprites.len();
        let layer = &mut layers.sprites;
        if entity.object == "oHintHand" && (game.player.pos.x - (entity.pos.x + 8.0)).abs() < 8.0 {
            // oHintHand Draw uses room coordinates, centered in the right
            // 320-pixel title view. Camera translation keeps the text attached
            // to that source view while walking between the title screens.
            let message = "PRESS UP TO ENTER!";
            let text_x = 320.0 + ((320.0 - message.len() as f64 * 8.0) / 2.0).ceil();
            let [text_x, text_y] = screen(
                Vec2::new(text_x, 216.0),
                Vec2::new(text_x, 216.0),
                camera,
                alpha,
                pixel_snap,
            );
            text(layer, atlas, message, text_x, text_y, 1.0, WHITE);
        }
        if entity.object == "oGenerationDecoration" {
            let region =
                if entity.data.contains_key("source_x") || entity.data.contains_key("source_y") {
                    let crop = [
                        entity.value("source_x"),
                        entity.value("source_y"),
                        entity.data.get("source_w").copied().unwrap_or(16.0),
                        entity.data.get("source_h").copied().unwrap_or(16.0),
                    ];
                    if crop.iter().all(|value| value.is_finite() && *value >= 0.0) {
                        atlas.region(name, crop.map(|value| value as u32))
                    } else {
                        None
                    }
                } else if name == "bgAlienShip" {
                    atlas.region(
                        name,
                        [
                            if entity.value("variant") > 0.0 { 32 } else { 0 },
                            0,
                            32,
                            64,
                        ],
                    )
                } else {
                    atlas.sprite(name, 0.0)
                };
            if let Some(frame) = region {
                layer.push(DrawQuad {
                    rect: [x, y, frame.size[0], frame.size[1]],
                    uv: frame.uv,
                    color: WHITE,
                    ..DrawQuad::default()
                });
                let depth = entity
                    .data
                    .get("depth")
                    .copied()
                    .unwrap_or(if name == "bgKaliBody" {
                        10001.0
                    } else if name == "bgLadyXoc" {
                        99.0
                    } else if name == "bgDiceSign" {
                        9004.0
                    } else {
                        9005.0
                    }) as i32;
                layers.finish_instance(layer_start, depth, draw_order.entity(entity));
            }
            continue;
        }
        let mirror = entity_mirrored(entity);
        let source_alpha = entity
            .data
            .get("image_alpha")
            .copied()
            .unwrap_or(1.0)
            .clamp(0.0, 1.0);
        let alpha = if entity.object == "oWeb" {
            let previous_alpha = game
                .render_history
                .web_alpha
                .get(&entity.id)
                .copied()
                .unwrap_or(source_alpha)
                .clamp(0.0, 1.0);
            interpolate_effect(previous_alpha, source_alpha, alpha).clamp(0.0, 1.0) as f32
        } else {
            source_alpha as f32
        };
        let current_sprite = current_entities
            .get(&entity.id)
            .map(|location| location.entity(current_game).sprite.as_str());
        let entity_animation =
            presentation_entity_animation(entity, current_sprite, animation_alpha);
        if matches!(entity.object.as_str(), "oPDummy" | "oPDummy2")
            && game.player.has("Jetpack")
            && !matches!(
                entity.sprite.as_str(),
                "sPExit" | "sDamselExit" | "sTunnelExit"
            )
        {
            sprite(
                layer,
                atlas,
                "sJetpackRight",
                0.0,
                x - 4.0,
                y - 1.0,
                false,
                WHITE,
            );
        }
        sprite(
            layer,
            atlas,
            name,
            entity_animation,
            entity_draw_x(&entity.object, x, mirror),
            y,
            mirror,
            [1.0, 1.0, 1.0, alpha],
        );
        if let Some(quad) = layer[layer_start..].last_mut() {
            // Fish Bone inherits oItem Draw's literal zero angle while its
            // collision angle stays in Game. Arrow owns Draw; smooth its
            // previous/current image_angle samples only in presentation.
            let current_rotation = entity.value("rotation");
            let rotation = match entity.object.as_str() {
                "oFishBone" => 0.0,
                "oArrow" => {
                    let previous_rotation = if has_previous_arrow_draw {
                        game.render_history
                            .arrow_rotation
                            .get(&(entity.id, entity.creation_serial))
                            .copied()
                            .unwrap_or(current_rotation)
                    } else {
                        current_rotation
                    };
                    interpolated_angle(previous_rotation, current_rotation, animation_alpha)
                }
                _ => current_rotation,
            };
            if rotation.is_finite() {
                // Core velocity.atan2 uses screen-space y-down coordinates,
                // already the renderer's positive clockwise convention.
                quad.rotation = rotation as f32;
                quad.pivot = [
                    entity_draw_x(&entity.object, x, mirror) - quad.rect[0],
                    y - quad.rect[1],
                ];
            }
        }
        if game.world.name == "rLevelEditor"
            && matches!(entity.object.as_str(), "oEntrance" | "oExit")
        {
            if let Some(target) = entity
                .text
                .get("leadsTo")
                .filter(|target| !target.is_empty())
            {
                text(layer, atlas, target, x, y, 1.0, WHITE);
            }
        }
        let price_marker_frame = if spelunky_core::items::draws_price_marker(&entity.object)
            && entity.value("cost") > 0.0
        {
            let key = (entity.id, entity.creation_serial);
            Some(
                if game.render_history.price_marker_tick == Some(game.tick) {
                    game.render_history
                        .price_marker_frames
                        .get(&key)
                        .copied()
                        .unwrap_or_else(|| entity.value("cimg"))
                } else {
                    entity.value("cimg")
                },
            )
        } else {
            None
        };
        entity_draw_extras(
            layer,
            game,
            entity,
            current_sprite,
            price_marker_frame,
            atlas,
            x,
            y,
            animation_alpha,
            view,
        );
        let depth = entity_draw_depth(game, entity, definition.map_or(60, |def| def.depth));
        layers.finish_instance(layer_start, depth, draw_order.entity(entity));
    }
    let player = &game.player;
    if cinematic.is_none()
        && player.data.get("visible") != Some(&0.0)
        && player.data.get("hidden") != Some(&1.0)
        && player.data.get("blink_toggle") != Some(&1.0)
    {
        let [x, y] = screen_player(player.previous_pos, player.pos, camera, alpha, pixel_snap);
        let jetpack = player.has("Jetpack") || player.has("jetpack");
        let climbing = spelunky_core::player::source_climbing(game)
            || matches!(
                player.sprite.as_str(),
                "sPExit" | "sDamselExit" | "sTunnelExit"
            );
        // characterDrawEvent's early back-jetpack branch bypasses redColor.
        // Whipping uses the ordinary tinted character and side jetpack instead.
        let back_jetpack = jetpack && climbing && player.attack_timer == 0;
        if player.data.get("parachute_open").copied().unwrap_or(0.0) > 0.0
            && !game
                .world
                .entities
                .iter()
                .any(|entity| entity.alive && entity.engine_active && entity.object == "oParachute")
        {
            let canopy_start = layers.sprites.len();
            let canopy = &mut layers.sprites;
            sprite(
                canopy,
                atlas,
                "sParachute",
                0.0,
                x - 8.0,
                y - 16.0,
                false,
                WHITE,
            );
            layers.finish_instance(canopy_start, 900, u64::MAX - 2);
        }
        let layer_start = layers.sprites.len();
        let layer = &mut layers.sprites;
        if jetpack && !back_jetpack {
            sprite(
                layer,
                atlas,
                if player.facing > 0 {
                    "sJetpackRight"
                } else {
                    "sJetpackLeft"
                },
                0.0,
                x - if player.facing > 0 { 4.0 } else { -4.0 },
                y - 1.0,
                false,
                WHITE,
            );
        }
        let name = if atlas.sprite(&player.sprite, player.animation).is_some() {
            player.sprite.as_str()
        } else {
            "sStandLeft"
        };
        let red = player.data.get("red_color").copied().unwrap_or(0.0);
        let color = if back_jetpack {
            WHITE
        } else {
            let previous = player_tint(game.render_history.player_red_color);
            let current = player_tint(red);
            interpolate_color(previous, current, alpha)
        };
        sprite(
            layer,
            atlas,
            name,
            presentation_player_animation(player, &current_game.player.sprite, animation_alpha),
            x,
            y,
            player.facing > 0,
            color,
        );
        if back_jetpack {
            // characterDrawEvent draws the back-facing jetpack immediately
            // after the character, before its held-arrow decoration.
            sprite(layer, atlas, "sJetpackBack", 0.0, x, y, false, WHITE);
        }
        let held_arrow = player.data.get("hold_arrow").copied().unwrap_or(0.0);
        if held_arrow > 0.0 {
            let bomb = held_arrow == 2.0;
            let right = player.facing > 0;
            let name = match (bomb, right) {
                (false, false) => "sArrowLeft",
                (false, true) => "sArrowRight",
                (true, false) => "sBombArrowLeft",
                (true, true) => "sBombArrowRight",
            };
            sprite(
                layer,
                atlas,
                name,
                if bomb && player.data.get("bow_arrow_toggle").copied().unwrap_or(0.0) == 0.0 {
                    1.0
                } else {
                    0.0
                },
                x + if right { 4.0 } else { -4.0 },
                y + if bomb { 2.0 } else { 1.0 },
                false,
                WHITE,
            );
        }
        let depth = player.data.get("depth").copied().unwrap_or_else(|| {
            if player.data.get("burning").copied().unwrap_or(0.0) > 0.0 {
                999.0
            } else {
                50.0
            }
        }) as i32;
        layers.finish_instance(layer_start, depth, draw_order.player());
    }
    for (index, tile) in game.world.generated_graphic_tiles.iter().enumerate() {
        if let Some(quad) = generated_graphic_quad(&tile.graphic, atlas, camera, pixel_snap) {
            layers.push_generated_graphic(quad, tile.graphic.depth, index);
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
    let sprite =
        |quads: &mut Vec<DrawQuad>, atlas: &Atlas, name: &str, frame, x, y, mirrored, color| {
            sprite_in_view(quads, atlas, name, frame, x, y, mirrored, color, view);
        };
    let (name, tiled) = match game.world.name.as_str() {
        "rEnd" | "rEndCustom" | "rTransition1" | "rTransition1x" | "rTransition2"
        | "rTransition2x" | "rTransition3" | "rTransition3x" => ("bgCave", true),
        "rTransition4" => ("bgTemple", true),
        "rEnd3" | "rCredits2" => ("bgClouds", false),
        "rIntro" | "rCredits1" => ("backgroundNight", true),
        // Preserve its authored center panel; repeat the existing background
        // beyond that panel only when the display reveals additional world.
        "rEnd2" if view.width != 320.0 || view.height != 240.0 => ("sEnd2BG", true),
        "rEnd2" => return,
        _ => (
            match game.world.area {
                Area::Mines | Area::Jungle | Area::Ice => "bgCave",
                Area::Temple | Area::Boss => "bgTemple",
            },
            true,
        ),
    };
    let Some(frame) = atlas.sprite(name, 0.0) else {
        return;
    };
    let [width, height] = frame.size;
    if !tiled && view.width == 320.0 && view.height == 240.0 {
        sprite(
            quads,
            atlas,
            name,
            0.0,
            -camera.x as f32,
            -camera.y as f32,
            false,
            WHITE,
        );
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
            sprite(quads, atlas, name, 0.0, x, y, false, WHITE);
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
            for x in 0..42 {
                sprite(
                    quads,
                    atlas,
                    sprite_name,
                    0.0,
                    x as f32 * 16.0 - camera.x as f32,
                    world_y - camera.y as f32,
                    false,
                    WHITE,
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

fn interpolate_color(previous: [f32; 4], current: [f32; 4], alpha: f64) -> [f32; 4] {
    let alpha = if alpha.is_finite() {
        alpha.clamp(0.0, 1.0) as f32
    } else {
        1.0
    };
    if alpha == 0.0 {
        return previous;
    }
    if alpha == 1.0 {
        return current;
    }
    std::array::from_fn(|channel| {
        previous[channel] + (current[channel] - previous[channel]) * alpha
    })
}

fn interpolate_effect(previous: f64, current: f64, alpha: f64) -> f64 {
    if !previous.is_finite() || !current.is_finite() || !alpha.is_finite() {
        return current;
    }
    match alpha.clamp(0.0, 1.0) {
        0.0 => previous,
        1.0 => current,
        alpha => previous + (current - previous) * alpha,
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
