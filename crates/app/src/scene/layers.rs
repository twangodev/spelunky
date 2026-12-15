use rustc_hash::FxHashMap;
use std::ops::Range;

use spelunky_core::{Entity, Game, Tile, dispatcher::Instance};

use crate::renderer::DrawQuad;

pub(super) enum LayerSource<'a> {
    Terrain(usize, &'a Tile),
    Entity(&'a Entity),
    Player,
    Parachute,
    GeneratedGraphic,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum LayerOrder {
    Instance(u64),
    GeneratedGraphic,
}

struct Layer {
    depth: f64,
    order: LayerOrder,
    quads: Range<usize>,
}

#[derive(Default)]
pub(super) struct SceneLayers {
    pub(super) sprites: Vec<DrawQuad>,
    layers: Vec<Layer>,
    ranks: FxHashMap<Instance, u64>,
    player: u64,
    unregistered_start: u64,
}

impl SceneLayers {
    pub(super) fn begin(&mut self, game: &Game) {
        self.sprites.clear();
        self.layers.clear();
        self.ranks.clear();
        self.player = 0;
        let active = &game.dispatcher.active_order;
        let inactive = &game.dispatcher.inactive_order;
        for (rank, &instance) in active.iter().chain(inactive).enumerate() {
            if instance == Instance::Player {
                self.player = rank as u64;
            } else {
                self.ranks.entry(instance).or_insert(rank as u64);
            }
        }
        self.unregistered_start = (active.len() + inactive.len()) as u64 + 1;
    }

    pub(super) fn finish(&mut self, depth: impl Into<f64>, source: LayerSource<'_>) {
        let start = self.layers.last().map_or(0, |layer| layer.quads.end);
        let quads = start..self.sprites.len();
        if quads.is_empty() {
            return;
        }
        let instance_order = |instance, serial| {
            let rank = self
                .ranks
                .get(&instance)
                .copied()
                .unwrap_or_else(|| self.unregistered_start.saturating_add(serial));
            LayerOrder::Instance(rank)
        };
        let order = match source {
            LayerSource::Terrain(index, tile) => {
                instance_order(Instance::Terrain(index), tile.creation_serial)
            }
            LayerSource::Entity(entity) => {
                instance_order(Instance::Entity(entity.id), entity.creation_serial)
            }
            LayerSource::Player => LayerOrder::Instance(self.player),
            LayerSource::Parachute => LayerOrder::Instance(u64::MAX - 2),
            LayerSource::GeneratedGraphic => LayerOrder::GeneratedGraphic,
        };
        self.layers.push(Layer {
            depth: depth.into(),
            order,
            quads,
        });
    }

    pub(super) fn append_to(&mut self, quads: &mut Vec<DrawQuad>) {
        // Equal depths include signed zero. The first quad breaks ties in submission order.
        self.layers.sort_unstable_by(|a, b| {
            b.depth
                .partial_cmp(&a.depth)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.order.cmp(&b.order))
                .then(a.quads.start.cmp(&b.quads.start))
        });
        for layer in &self.layers {
            quads.extend_from_slice(&self.sprites[layer.quads.clone()]);
        }
    }
}
