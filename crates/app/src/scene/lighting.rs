//! Classic's light emitters and single multiply mask.
use std::collections::HashSet;

use spelunky_core::{Entity, Game, PlayerState, Tile, Vec2};

use crate::{
    renderer::{DrawQuad, QuadBlend},
    viewport::Viewport,
};

use super::{interpolated_move_to, presented_entity_position};

#[derive(Debug)]
pub(super) struct Light {
    pub(super) position: Vec2,
    pub(super) radius: f64,
    pub(super) tint: [f64; 3],
}

impl Light {
    fn from_entity(
        game: &Game,
        entity: &Entity,
        alpha: f64,
        frozen: bool,
        tint: [f64; 3],
    ) -> Option<Self> {
        let (radius, dx, dy) = source_light(&entity.object)?;
        let radius = entity.data.get("light_radius").copied().unwrap_or(radius);
        if !radius.is_finite() || radius <= 0.0 {
            return None;
        }
        let mut position = presented_entity_position(game, entity, alpha, frozen);
        position.x += entity.data.get("light_offset_x").copied().unwrap_or(dx);
        position.y += entity.data.get("light_offset_y").copied().unwrap_or(dy);
        Some(Self {
            position,
            radius,
            tint,
        })
    }

    fn from_tile(tile: &Tile, index: usize, world_width: usize, tint: [f64; 3]) -> Option<Self> {
        let (radius, dx, dy) = source_light(&tile.object)?;
        let position = Vec2::new(
            (index % world_width) as f64 * 16.0 + dx,
            (index / world_width) as f64 * 16.0 + dy,
        );
        Some(Self {
            position,
            radius,
            tint,
        })
    }

    fn intersects_view(&self, camera: Vec2, view: Viewport) -> bool {
        let closest_x = self
            .position
            .x
            .clamp(camera.x, camera.x + f64::from(view.width));
        let closest_y = self
            .position
            .y
            .clamp(camera.y, camera.y + f64::from(view.height));
        let dx = self.position.x - closest_x;
        let dy = self.position.y - closest_y;
        dx * dx + dy * dy <= self.radius * self.radius
    }
}

// Classic 1.1 does not set circle precision; GameMaker 8's default is a
// 24-sided polygon. Keep the source draw-circle geometry instead of treating
// its edge as an analytic circle.
const SOURCE_CIRCLE_SEGMENTS: usize = 24;
type SourceCircleVertices = [[f64; 2]; SOURCE_CIRCLE_SEGMENTS];

fn source_circle_vertices(light: &Light) -> SourceCircleVertices {
    std::array::from_fn(|index| {
        let angle = std::f64::consts::TAU * index as f64 / SOURCE_CIRCLE_SEGMENTS as f64;
        [
            light.position.x + light.radius * angle.cos(),
            light.position.y + light.radius * angle.sin(),
        ]
    })
}

fn source_circle_scanline_span(vertices: &SourceCircleVertices, y: f64) -> Option<(f64, f64)> {
    let mut left = f64::INFINITY;
    let mut right = f64::NEG_INFINITY;
    let mut intersections = 0;
    for index in 0..SOURCE_CIRCLE_SEGMENTS {
        let first = vertices[index];
        let second = vertices[(index + 1) % SOURCE_CIRCLE_SEGMENTS];
        // Half-open vertical edges count a shared vertex once, matching the
        // non-antialiased scan conversion used for the source polygon.
        if (first[1] <= y && y < second[1]) || (second[1] <= y && y < first[1]) {
            let fraction = (y - first[1]) / (second[1] - first[1]);
            let x = first[0] + (second[0] - first[0]) * fraction;
            left = left.min(x);
            right = right.max(x);
            intersections += 1;
        }
    }
    (intersections >= 2).then_some((left, right))
}

pub(super) fn darkness_enabled(game: &Game) -> bool {
    game.world.dark
        && game.player.state != PlayerState::Dead
        && game.state != spelunky_core::RunState::Dead
}

#[cfg(any(test, target_arch = "wasm32"))]
pub(super) fn scene_lights(game: &Game, alpha: f64) -> Vec<Light> {
    scene_lights_in_view(game, alpha, None)
}

pub(super) fn scene_lights_in_view(
    game: &Game,
    alpha: f64,
    presentation_view: Option<(Vec2, Viewport)>,
) -> Vec<Light> {
    let game = game.presentation();
    let presentation_view =
        presentation_view.filter(|(_, view)| view.width != 320.0 || view.height != 240.0);
    let player = interpolated_move_to(game.player.previous_pos, game.player.pos, alpha);
    let darkness = game
        .data
        .get("darkness")
        .copied()
        .filter(|value| value.is_finite())
        .unwrap_or(1.0);
    // GM8 packs rounded components by addition before extracting RGB bytes.
    // Negative explosion darkness therefore carries overflow into other
    // channels instead of clamping to white.
    let channel = 255.0 - 255.0 * darkness;
    let mut tint = source_mask_rgb(channel, channel, 255.0);
    // Source selects the nearest static red lamp, then the nearest carried-lamp
    // class. The latter overrides the former; instance creation order does not.
    for distance in red_lamp_distances(game).into_iter().flatten() {
        if distance <= 96.0 {
            tint = source_mask_rgb(255.0 - distance, 24.0 + distance, 24.0 + distance);
        }
    }
    let mut lights = vec![Light {
        position: player,
        radius: 96.0 - 64.0 * darkness,
        tint,
    }];
    let world_width = game.world.width.max(1);
    lights.extend(
        game.world
            .entities
            .iter()
            .filter(|entity| entity.alive && entity.engine_active)
            .filter_map(|entity| Light::from_entity(game, entity, alpha, false, tint)),
    );
    if let Some((camera, view)) = presentation_view {
        let visible_ids: HashSet<_> = game.world.entities.iter().map(|entity| entity.id).collect();
        lights.extend(
            game.dispatcher
                .hidden_entities()
                .iter()
                .filter(|entity| {
                    entity.alive && !entity.engine_active && !visible_ids.contains(&entity.id)
                })
                .filter_map(|entity| Light::from_entity(game, entity, alpha, true, tint))
                .filter(|light| light.intersects_view(camera, view)),
        );
        lights.extend(
            game.dispatcher
                .hidden_tiles()
                .iter()
                .filter(|(index, tile)| {
                    !tile.engine_active
                        && *index < game.world.tiles.len()
                        && game.world.tiles[*index].object.is_empty()
                })
                .filter_map(|(index, tile)| Light::from_tile(tile, *index, world_width, tint))
                .filter(|light| light.intersects_view(camera, view)),
        );
    }
    lights.extend(
        game.world
            .tiles
            .iter()
            .enumerate()
            .filter(|(_, tile)| tile.engine_active)
            .filter_map(|(index, tile)| Light::from_tile(tile, index, world_width, tint)),
    );
    lights
}

pub(super) fn red_lamp_distances(game: &Game) -> [Option<f64>; 2] {
    spelunky_core::world_events::screen_red_lamp_distances(game.presentation())
}

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) fn lighting_diagnostics(game: &Game, alpha: f64) -> serde_json::Value {
    let game = game.presentation();
    let lights = scene_lights(game, alpha);
    serde_json::json!({
        "active": darkness_enabled(game),
        "final_tint_rgb": lights[0].tint.map(|channel| (channel * 255.0).round() as u8),
        "final_tint": lights[0].tint,
        "red_lamp_distances": red_lamp_distances(game),
        "circles": lights.iter().map(|light| serde_json::json!({
            "x": light.position.x, "y": light.position.y, "radius": light.radius,
        })).collect::<Vec<_>>(),
    })
}

pub(super) fn source_mask_rgb(red: f64, green: f64, blue: f64) -> [f64; 3] {
    // Canonical Spelunky.exe initializes x87 rounding to nearest-even.
    // make_color_rgb at VA 0x55359c rounds to signed 64-bit integers, then
    // adds r + 256*g + 65536*b without per-channel masks. draw_set_color's
    // VA 0x49c813..0x49c833 extracts the three low bytes; alpha is separate.
    // Source mask inputs are finite and small; special/out-of-i64 inputs are
    // outside this narrowly reproduced runtime contract.
    let packed = (red.round_ties_even() as i64)
        .wrapping_add((green.round_ties_even() as i64).wrapping_mul(256))
        .wrapping_add((blue.round_ties_even() as i64).wrapping_mul(65536));
    [0, 8, 16].map(|shift| ((packed >> shift) & 255) as f64 / 255.0)
}

fn source_light(object: &str) -> Option<(f64, f64, f64)> {
    Some(match object {
        "oFlare" | "oFlareCrate" | "oExplosion" => (96.0, 0.0, 0.0),
        // oScreen's `with oLamp` includes its red-lamp child. The carried red
        // lamp has oItem as parent and therefore supplies no separate circle.
        "oLamp" | "oLampRed" => (96.0, 8.0, 8.0),
        "oLampItem" => (96.0, 0.0, -4.0),
        "oArrowTrapLeftLit" | "oArrowTrapRightLit" | "oTikiTorch" | "oFireFrog"
        | "oSpearTrapLit" | "oSmashTrapLit" | "oLava" => (32.0, 8.0, 8.0),
        "oScarab" => (16.0, 8.0, 8.0),
        "oGhost" => (64.0, 16.0, 16.0),
        _ => return None,
    })
}

#[cfg(test)]
pub(super) fn illumination(lights: &[Light], point: Vec2) -> [f64; 3] {
    lights
        .iter()
        .find(|light| light.position.distance(point) <= light.radius)
        .map_or([0.0; 3], |light| light.tint)
}

#[cfg(test)]
pub(super) fn darkness(quads: &mut Vec<DrawQuad>, game: &Game, camera: Vec2, alpha: f64) {
    darkness_in_view(quads, game, camera, alpha, Viewport::canonical());
}

pub(super) fn darkness_in_view(
    quads: &mut Vec<DrawQuad>,
    game: &Game,
    camera: Vec2,
    alpha: f64,
    view: Viewport,
) {
    let columns = view.width.ceil() as i32;
    let rows = view.height.ceil() as i32;
    let lights = scene_lights_in_view(game, alpha, Some((camera, view)));
    let tint = lights[0].tint.map(|channel| channel as f32);
    let mut intervals: Vec<(i32, i32)> = Vec::with_capacity(lights.len());
    let circles: Vec<_> = lights.iter().map(source_circle_vertices).collect();
    // oScreen builds one colored union of filled circles, then multiplies that
    // mask into the scene. Intersections must not multiply the scene twice.
    // Scanline runs retain logical-pixel edges without an offscreen framebuffer
    // or an arbitrary GPU light-count limit. Pixel centers are tested against
    // the default 24-sided GameMaker circle polygon.
    for y in 0..rows {
        intervals.clear();
        let sample_y = camera.y + f64::from(y) + 0.5;
        for vertices in &circles {
            let Some((left, right)) = source_circle_scanline_span(vertices, sample_y) else {
                continue;
            };
            let left = left - camera.x;
            let right = right - camera.x;
            let start = (left - 0.5).ceil().clamp(0.0, f64::from(columns)) as i32;
            let end = (right - 0.5).ceil().clamp(0.0, f64::from(columns)) as i32;
            if start < end {
                intervals.push((start, end));
            }
        }
        intervals.sort_unstable();
        let mut cursor = 0;
        let mut active: Option<(i32, i32)> = None;
        for (start, end) in intervals
            .iter()
            .copied()
            .chain(std::iter::once((columns + 1, columns + 1)))
        {
            if let Some((left, right)) = active {
                if start <= right {
                    active = Some((left, right.max(end)));
                    continue;
                }
                mask_run(quads, cursor, left, y, [0.0; 3]);
                mask_run(quads, left, right, y, tint);
                cursor = right;
            }
            active = (start < columns).then_some((start, end));
        }
        mask_run(quads, cursor, columns, y, [0.0; 3]);
    }
}

fn mask_run(quads: &mut Vec<DrawQuad>, left: i32, right: i32, y: i32, color: [f32; 3]) {
    if right > left {
        quads.push(DrawQuad {
            rect: [left as f32, y as f32, (right - left) as f32, 1.0],
            color: [color[0], color[1], color[2], 1.0],
            blend: QuadBlend::Multiply,
            ..DrawQuad::default()
        });
    }
}
