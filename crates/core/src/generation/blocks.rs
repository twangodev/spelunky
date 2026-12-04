//! Block replacements in scrEntityGen and scrSetupWalls.
use super::receivers::{self, Activity, Instance, Receiver, Selection};
use crate::{Entity, GenerationRevision, Rng, Vec2, World, catalog};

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
        let origin = receiver.live_origin(world, BLOCK, Activity::All)?;
        Some(Self::capture_live(world, receiver, origin))
    }

    fn capture_live(world: &World, receiver: Receiver, origin: Vec2) -> Self {
        let (source, metadata_id) = match receiver.instance {
            Instance::Tile(_) => {
                let metadata = world.entities.iter().find(|entity| {
                    entity.alive
                        && entity.object == "oTerrainMetadata"
                        && entity.pos == Vec2::new(origin.x + 8.0, origin.y + 8.0)
                });
                let mut source = Entity::new(0, "oBlock", origin);
                source.creation_serial = receiver.serial;
                if let Some(metadata) = metadata {
                    source.data = metadata.data.clone();
                    source.text = metadata.text.clone();
                }
                (source, metadata.map(|entity| entity.id))
            }
            Instance::Entity(id) => (world.entity(id).unwrap().clone(), None),
        };
        Self {
            receiver,
            source,
            metadata_id,
        }
    }

    pub(super) fn mark_clean(&mut self, world: &mut World) {
        self.source.data.insert("cleanDeath".into(), 1.0);
        let id = match self.receiver.instance {
            Instance::Tile(_) => *self.metadata_id.get_or_insert_with(|| {
                let origin = self.source.pos;
                world.spawn(
                    "oTerrainMetadata",
                    Vec2::new(origin.x + 8.0, origin.y + 8.0),
                )
            }),
            Instance::Entity(id) => id,
        };
        if let Some(state) = world.entity_mut(id) {
            state.data.insert("cleanDeath".into(), 1.0);
        }
    }

    pub(super) fn retire(self, world: &mut World, rng: &mut Rng, replacement: BlockReplacement) {
        if !self.receiver.is_live(world, BLOCK, Activity::All) {
            return;
        }
        let city = world.name == "City of Gold";
        // The replacement is already live during the old Block's Destroy.
        match replacement {
            BlockReplacement::PushBlock => {
                crate::items::explosives::destroy_generated_block_literal(
                    world,
                    rng,
                    &self.source,
                    city,
                );
            }
            BlockReplacement::ArrowTrap => {
                // Arrow replacement retains deferred contents from legacy maps.
                crate::items::explosives::destroy_generated_block_own(
                    world,
                    rng,
                    &self.source,
                    city,
                );
            }
        }
        let state_id = match self.receiver.instance {
            Instance::Tile(index) => {
                // oBlock's own Destroy does not schedule a fluid check.
                let was_dirty = world.fluid_dirty;
                world.set_tile(index % world.width, index / world.width, "");
                world.fluid_dirty = was_dirty;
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
        let supported = point(world, below, "oBrick", revision)
            || point(world, below, "oTemple", revision)
            || point(world, below, "oHardBlock", revision);
        let beside_lava = point(
            world,
            Vec2::new(origin.x - 16.0, origin.y),
            "oLava",
            revision,
        ) || point(
            world,
            Vec2::new(origin.x + 16.0, origin.y),
            "oLava",
            revision,
        );
        // Source and/or are eager: every live Block consumes this roll,
        // including unsupported receivers and those beside lava.
        let promotes = rng.range(4) == 0;
        if supported && !beside_lava && promotes {
            let old_block = Block::capture_live(world, block, origin);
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
