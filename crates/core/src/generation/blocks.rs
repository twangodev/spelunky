//! Block replacements in scrEntityGen and scrSetupWalls.
use super::receivers::{self, Activity, Instance, Receiver, Selection};
use crate::{Entity, GenerationRevision, Rng, Vec2, World, catalog, items::explosives};

const BLOCK: Selection<'static> = Selection::Exact("oBlock");

pub(super) enum BlockReplacement {
    PushBlock,
    ArrowTrap,
}

pub(super) struct Block {
    receiver: Receiver,
    source: Entity,
    metadata_id: Option<u64>,
}

fn point(world: &World, origin: Vec2, family: &str, revision: GenerationRevision) -> bool {
    if revision == GenerationRevision::SourceClassicV2 {
        world.point_family_active(origin, family)
    } else {
        world.tiles_point(origin, family)
            || world.entities.iter().any(|entity| {
                entity.alive
                    && catalog::is_a(&entity.object, family)
                    && entity.mask_contains(origin, crate::CollisionPrecision::BoundingBox)
            })
    }
}

impl Block {
    pub(super) fn capture(world: &World, receiver: Receiver) -> Option<Self> {
        receiver
            .is_live(world, BLOCK, Activity::All)
            .then(|| Self::capture_live(world, receiver))
    }

    fn capture_live(world: &World, receiver: Receiver) -> Self {
        let (source, metadata) = receiver.capture_parent(world);
        Self {
            receiver,
            source,
            metadata_id: metadata.map(|entity| entity.id),
        }
    }

    pub(super) fn mark_clean(&mut self, world: &mut World) {
        self.source.set_value("cleanDeath", 1.0);
        let id = match self.receiver.instance {
            Instance::Tile(_) => *self.metadata_id.get_or_insert_with(|| {
                let origin = self.source.pos;
                world.spawn("oTerrainMetadata", origin.offset(8.0, 8.0))
            }),
            Instance::Entity(id) => id,
        };
        if let Some(state) = world.entity_mut(id) {
            state.set_value("cleanDeath", 1.0);
        }
    }

    pub(super) fn retire(self, world: &mut World, rng: &mut Rng, replacement: BlockReplacement) {
        if !self.receiver.is_live(world, BLOCK, Activity::All) {
            return;
        }
        let city = world.name == "City of Gold";
        // The replacement is already live during the old Block's Destroy.
        let destroy = match replacement {
            BlockReplacement::PushBlock => explosives::destroy_generated_block_literal,
            // Arrow replacement retains deferred contents from legacy maps.
            BlockReplacement::ArrowTrap => explosives::destroy_generated_block_own,
        };
        destroy(world, rng, &self.source, city);
        let state_id = match self.receiver.instance {
            Instance::Tile(index) => {
                receivers::clear_tile_without_fluid_check(world, index);
                self.metadata_id
            }
            Instance::Entity(id) => Some(id),
        };
        if let Some(id) = state_id
            && let Some(state) = world.entity_mut(id)
        {
            state.alive = false;
        }
    }
}

pub(super) fn setup(world: &mut World, rng: &mut Rng, revision: GenerationRevision) {
    #[cfg(test)]
    let trace = TRACE.with(|trace| {
        trace.borrow().as_ref().map(|_| SetupTrace {
            before: world.clone(),
            rng_before: rng.clone(),
            rng_after: rng.clone(),
        })
    });
    let activity = if revision == GenerationRevision::SourceClassicV2 {
        Activity::Active
    } else {
        Activity::All
    };
    for block in receivers::collect(world, BLOCK, activity) {
        let Some(origin) = block.live_origin(world, BLOCK, Activity::All) else {
            continue;
        };
        let below = Vec2::new(origin.x, origin.y + 16.0);
        let supported = ["oBrick", "oTemple", "oHardBlock"]
            .into_iter()
            .any(|family| point(world, below, family, revision));
        let beside_lava = [origin.x - 16.0, origin.x + 16.0]
            .into_iter()
            .any(|x| point(world, Vec2::new(x, origin.y), "oLava", revision));
        // Source and/or are eager: every live Block consumes this roll,
        // including unsupported receivers and those beside lava.
        let promotes = rng.range(4) == 0;
        if supported && !beside_lava && promotes {
            let old_block = Block::capture_live(world, block);
            crate::creation::spawn_generated_entity(world, rng, "oPushBlock", origin);
            old_block.retire(world, rng, BlockReplacement::PushBlock);
        }
    }
    #[cfg(test)]
    if let Some(mut trace) = trace {
        trace.rng_after = rng.clone();
        TRACE.with(|traces| {
            if let Some(traces) = traces.borrow_mut().as_mut() {
                traces.push(trace);
            }
        });
    }
}

#[cfg(test)]
pub(super) struct SetupTrace {
    pub(super) before: World,
    pub(super) rng_before: Rng,
    pub(super) rng_after: Rng,
}

#[cfg(test)]
thread_local! {
    pub(super) static TRACE: std::cell::RefCell<Option<Vec<SetupTrace>>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
#[path = "blocks_tests.rs"]
pub(super) mod tests;
