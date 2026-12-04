use std::{collections::HashMap, ops::Range};

use spelunky_core::{Entity, Game, Tile, dispatcher::Instance};

use crate::renderer::DrawQuad;

#[derive(Default)]
pub(super) struct InstanceDrawOrder {
    entities: HashMap<u64, u64>,
    terrain: HashMap<usize, u64>,
    player: Option<u64>,
    unregistered_start: u64,
}

impl InstanceDrawOrder {
    pub(super) fn read_dispatcher(&mut self, game: &Game) {
        self.entities.clear();
        self.terrain.clear();
        self.player = None;

        // Equal depths retain the source instance-list order, including
        // instances appended when a region reactivates.
        let mut rank = 0_u64;
        for instance in game
            .dispatcher
            .active_order
            .iter()
            .chain(&game.dispatcher.inactive_order)
        {
            match instance {
                Instance::Player => self.player = Some(rank),
                Instance::Entity(id) => {
                    self.entities.entry(*id).or_insert(rank);
                }
                Instance::Terrain(index) => {
                    self.terrain.entry(*index).or_insert(rank);
                }
            }
            rank = rank.saturating_add(1);
        }
        self.unregistered_start = rank.saturating_add(1);
    }

    pub(super) fn entity(&self, entity: &Entity) -> u64 {
        self.entities.get(&entity.id).copied().unwrap_or_else(|| {
            self.unregistered_start
                .saturating_add(entity.creation_serial)
        })
    }

    pub(super) fn terrain(&self, index: usize, tile: &Tile) -> u64 {
        self.terrain
            .get(&index)
            .copied()
            .unwrap_or_else(|| self.unregistered_start.saturating_add(tile.creation_serial))
    }

    pub(super) fn player(&self) -> u64 {
        // Before registration, the player precedes terrain and actors.
        self.player.unwrap_or(0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum LayerKind {
    Instance,
    GeneratedGraphic,
}

struct Layer {
    depth: f64,
    kind: LayerKind,
    order: u64,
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
        self.layers.push(Layer {
            depth: f64::from(depth),
            kind: LayerKind::Instance,
            order,
            quads: start..self.sprites.len(),
        });
    }

    pub(super) fn push_generated_graphic(&mut self, quad: DrawQuad, depth: f64, index: usize) {
        let start = self.sprites.len();
        self.sprites.push(quad);
        self.layers.push(Layer {
            depth,
            kind: LayerKind::GeneratedGraphic,
            order: index as u64,
            quads: start..self.sprites.len(),
        });
    }

    pub(super) fn append_to(&mut self, quads: &mut Vec<DrawQuad>) {
        // Stable descending depth sort. Treat signed zero depths as equal,
        // then order instances before graphics and keep each layer's quads together.
        self.layers.sort_by(|a, b| {
            b.depth
                .partial_cmp(&a.depth)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.kind.cmp(&b.kind))
                .then(a.order.cmp(&b.order))
        });
        for layer in &self.layers {
            quads.extend_from_slice(&self.sprites[layer.quads.clone()]);
        }
    }
}
