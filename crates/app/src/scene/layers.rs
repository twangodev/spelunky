use rustc_hash::FxHashMap;
use std::ops::Range;

use spelunky_core::{Entity, Game, Tile, dispatcher::Instance};

use crate::renderer::DrawQuad;

#[derive(Default)]
pub(super) struct InstanceDrawOrder {
    ranks: FxHashMap<Instance, u64>,
    pub(super) player: u64,
    unregistered_start: u64,
}

impl InstanceDrawOrder {
    pub(super) fn read_dispatcher(&mut self, game: &Game) {
        self.ranks.clear();
        self.player = 0;
        let dispatcher = &game.dispatcher;
        let mut rank = 0_u64;
        for &instance in dispatcher
            .active_order
            .iter()
            .chain(&dispatcher.inactive_order)
        {
            if instance == Instance::Player {
                self.player = rank;
            } else {
                self.ranks.entry(instance).or_insert(rank);
            }
            rank = rank.saturating_add(1);
        }
        self.unregistered_start = rank.saturating_add(1);
    }

    fn order(&self, instance: Instance, serial: u64) -> u64 {
        self.ranks
            .get(&instance)
            .copied()
            .unwrap_or_else(|| self.unregistered_start.saturating_add(serial))
    }

    pub(super) fn entity(&self, entity: &Entity) -> u64 {
        self.order(Instance::Entity(entity.id), entity.creation_serial)
    }

    pub(super) fn terrain(&self, index: usize, tile: &Tile) -> u64 {
        self.order(Instance::Terrain(index), tile.creation_serial)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum LayerOrder {
    Instance(u64),
    GeneratedGraphic(usize),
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
}

impl SceneLayers {
    pub(super) fn clear(&mut self) {
        self.sprites.clear();
        self.layers.clear();
    }

    pub(super) fn finish_instance(&mut self, start: usize, depth: i32, order: u64) {
        if start == self.sprites.len() {
            return;
        }
        self.layers.push(Layer {
            depth: f64::from(depth),
            order: LayerOrder::Instance(order),
            quads: start..self.sprites.len(),
        });
    }

    pub(super) fn push_generated_graphic(&mut self, quad: DrawQuad, depth: f64, index: usize) {
        let start = self.sprites.len();
        self.sprites.push(quad);
        self.layers.push(Layer {
            depth,
            order: LayerOrder::GeneratedGraphic(index),
            quads: start..self.sprites.len(),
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
