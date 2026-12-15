//! The Vine and Tree/TreeBranch passes of scrSetupWalls:438–513.
//! Called only for SourceClassicV2, around the existing Block pass.
use super::receivers::{self, Activity, Instance, Receiver, Selection};
use super::terrain::record_neighbors;
use crate::{Entity, Rng, Vec2, World, catalog};

fn setup_neighbors(world: &mut World, receiver: Receiver, sides: [bool; 4]) -> &mut Entity {
    let id = super::terrain::setup_state_id(world, receiver.instance);
    let state = world.entity_mut(id).expect("live SetupWalls receiver");
    record_neighbors(state, sides);
    state
}

fn set_sprite(entity: &mut Entity, instance: Instance, next: &str) {
    match instance {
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
        let up = world.point_family_active(p.offset(8.0, -8.0), "oLadder");
        let down = world.point_family_active(p.offset(8.0, 16.0), "oLadder");
        let state = setup_neighbors(world, receiver, [up, down, false, false]);
        if !up {
            set_sprite(state, receiver.instance, "sVineSource");
        } else if !down {
            set_sprite(state, receiver.instance, "sVineBottom");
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
        let state = setup_neighbors(world, receiver, sides);
        let [tree_above, ..] = sides;
        if !tree_above {
            set_sprite(
                state,
                receiver.instance,
                if cemetery { "sTreeTopDead" } else { "sTreeTop" },
            );
            state.set_value("depth", 1.0);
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
        let state = setup_neighbors(world, receiver, sides);
        let [leaves_above, _, _, tree_on_right] = sides;
        if leaves_above {
            // Own Destroy runs synchronously, before the later left-sprite
            // assignment. It reads the old sprite; dead branches emit nothing.
            let id = state.id;
            let old_sprite = match receiver.instance {
                Instance::Tile(index) => match state.text.get("terrain_sprite") {
                    Some(sprite) => sprite.as_str(),
                    None => catalog::sprite(&world.tiles[index].object).unwrap_or(""),
                },
                Instance::Entity(_) => state.sprite.as_str(),
            };
            if !matches!(old_sprite, "sTreeBranchDeadL" | "sTreeBranchDeadR") {
                let pos = rng.scatter(p.offset(8.0, 8.0), 9);
                crate::creation::spawn_generated_entity(world, rng, "oLeaf", pos);
            }
            if let Instance::Tile(index) = receiver.instance {
                receivers::clear_tile_without_fluid_check(world, index);
            }
            world.entity_mut(id).unwrap().alive = false;
            // Source continues the script after destruction, but its remaining
            // sprite write targets the deleted receiver and cannot affect queries.
        } else if tree_on_right {
            set_sprite(
                state,
                receiver.instance,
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
