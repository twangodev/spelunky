//! The Vine and Tree/TreeBranch passes of scrSetupWalls:438–513.
//! Called only for SourceClassicV2, around the existing Block pass.
use super::receivers::{self, Activity, Instance, Receiver, Selection};
use crate::{Rng, Vec2, World, catalog};

fn receiver_state_mut(world: &mut World, receiver: Receiver) -> &mut crate::Entity {
    let id = super::terrain::setup_state_id(world, receiver.instance);
    world.entity_mut(id).expect("live SetupWalls receiver")
}

fn record_neighbors(world: &mut World, receiver: Receiver, sides: [bool; 4]) {
    let entity = receiver_state_mut(world, receiver);
    for (name, present) in ["up", "down", "left", "right"].into_iter().zip(sides) {
        entity
            .data
            .insert(name.into(), f64::from(u8::from(present)));
    }
}

fn set_sprite(world: &mut World, receiver: Receiver, next: &str) {
    let entity = receiver_state_mut(world, receiver);
    match receiver.instance {
        Instance::Tile(_) => {
            let current = entity.text.entry("terrain_sprite".into()).or_default();
            crate::animation::assign(current, &mut entity.animation, next);
        }
        Instance::Entity(_) => entity.set_sprite(next),
    }
}

pub(super) fn vines(world: &mut World) {
    let selection = Selection::Family("oVine");
    for receiver in receivers::collect(world, selection, Activity::Active) {
        if !receiver.is_live(world, selection, Activity::Active) {
            continue;
        }
        let p = receiver.origin;
        let up = world.point_family_active(Vec2::new(p.x + 8.0, p.y - 8.0), "oLadder");
        let down = world.point_family_active(Vec2::new(p.x + 8.0, p.y + 16.0), "oLadder");
        record_neighbors(world, receiver, [up, down, false, false]);
        if !up {
            set_sprite(world, receiver, "sVineSource");
        } else if !down {
            set_sprite(world, receiver, "sVineBottom");
        }
    }
}

pub(super) fn trees_and_branches(world: &mut World, rng: &mut Rng, cemetery: bool) {
    let trees = Selection::Family("oTree");
    for receiver in receivers::collect(world, trees, Activity::Active) {
        if !receiver.is_live(world, trees, Activity::Active) {
            continue;
        }
        let p = receiver.origin;
        let sides = [
            world.point_family_active(Vec2::new(p.x, p.y - 16.0), "oTree"),
            world.point_family_active(Vec2::new(p.x, p.y + 16.0), "oTree"),
            world.point_family_active(Vec2::new(p.x - 16.0, p.y), "oTree"),
            world.point_family_active(Vec2::new(p.x + 16.0, p.y), "oTree"),
        ];
        record_neighbors(world, receiver, sides);
        let [tree_above, ..] = sides;
        if !tree_above {
            set_sprite(
                world,
                receiver,
                if cemetery { "sTreeTopDead" } else { "sTreeTop" },
            );
            receiver_state_mut(world, receiver)
                .data
                .insert("depth".into(), 1.0);
        }
    }
    let branches = Selection::Family("oTreeBranch");
    for receiver in receivers::collect(world, branches, Activity::Active) {
        if !receiver.is_live(world, branches, Activity::Active) {
            continue;
        }
        let p = receiver.origin;
        let sides = [
            world.point_family_active(Vec2::new(p.x, p.y - 16.0), "oLeaves"),
            world.point_family_active(Vec2::new(p.x, p.y + 16.0), "oTreeBranch"),
            world.point_family_active(Vec2::new(p.x - 16.0, p.y), "oTreeBranch"),
            world.point_family_active(Vec2::new(p.x + 16.0, p.y), "oTree"),
        ];
        record_neighbors(world, receiver, sides);
        let [leaves_above, _, _, tree_on_right] = sides;
        if leaves_above {
            // Own Destroy runs synchronously, before the later left-sprite
            // assignment. It reads the old sprite; dead branches emit nothing.
            let old_sprite = match receiver.instance {
                Instance::Tile(index) => {
                    let override_sprite = receiver_state_mut(world, receiver)
                        .text
                        .get("terrain_sprite")
                        .cloned();
                    override_sprite.unwrap_or_else(|| {
                        catalog::sprite(&world.tiles[index].object)
                            .unwrap_or("")
                            .into()
                    })
                }
                Instance::Entity(id) => world.entity(id).unwrap().sprite.clone(),
            };
            if !matches!(old_sprite.as_str(), "sTreeBranchDeadL" | "sTreeBranchDeadR") {
                let x = p.x + 8.0 + f64::from(rng.range(9)) - f64::from(rng.range(9));
                let y = p.y + 8.0 + f64::from(rng.range(9)) - f64::from(rng.range(9));
                crate::creation::spawn_generated_entity(world, rng, "oLeaf", Vec2::new(x, y));
            }
            match receiver.instance {
                Instance::Tile(index) => {
                    let id = receiver_state_mut(world, receiver).id;
                    let dirty = world.fluid_dirty;
                    world.set_tile(index % world.width, index / world.width, "");
                    world.fluid_dirty = dirty;
                    world.entity_mut(id).unwrap().alive = false;
                }
                Instance::Entity(id) => world.entity_mut(id).unwrap().alive = false,
            }
            // Source continues the script after destruction, but its remaining
            // sprite write targets the deleted receiver and cannot affect queries.
        } else if tree_on_right {
            set_sprite(
                world,
                receiver,
                if cemetery {
                    "sTreeBranchDeadL"
                } else {
                    "sTreeBranchLeft"
                },
            );
        }
    }
}

#[cfg(test)]
#[path = "canopy_tests.rs"]
mod tests;
