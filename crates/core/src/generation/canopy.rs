//! The Vine and Tree/TreeBranch passes of scrSetupWalls:438–513.
//! Called only for SourceClassicV2, around the existing Block pass.
use super::receivers::{self, Instance, Receiver, Selection};
use super::terrain::record_neighbors;
use crate::{Entity, Rng, Vec2, World, catalog};

fn setup_neighbors(world: &mut World, receiver: Receiver, sides: [bool; 4]) -> &mut Entity {
    let state = receiver.instance.setup_state(world);
    record_neighbors(state, sides);
    state
}

fn tree_neighbors(world: &World, p: Vec2, [up, down, left, right]: [&str; 4]) -> [bool; 4] {
    [
        world.point_family_active(Vec2::new(p.x, p.y - 16.0), up),
        world.point_family_active(Vec2::new(p.x, p.y + 16.0), down),
        world.point_family_active(Vec2::new(p.x - 16.0, p.y), left),
        world.point_family_active(Vec2::new(p.x + 16.0, p.y), right),
    ]
}

pub(super) fn vines(world: &mut World) {
    Selection::Family("oVine").visit_active(world, |world, receiver, _| {
        let p = receiver.origin;
        let up = world.point_family_active(p.offset(8.0, -8.0), "oLadder");
        let down = world.point_family_active(p.offset(8.0, 16.0), "oLadder");
        let state = setup_neighbors(world, receiver, [up, down, false, false]);
        if !up {
            "sVineSource".clone_into(receiver.instance.sprite_mut(state));
        } else if !down {
            "sVineBottom".clone_into(receiver.instance.sprite_mut(state));
        }
    });
}

pub(super) fn trees_and_branches(world: &mut World, rng: &mut Rng, cemetery: bool) {
    let top = if cemetery { "sTreeTopDead" } else { "sTreeTop" };
    Selection::Family("oTree").visit_active(world, |world, receiver, _| {
        let sides @ [tree_above, ..] = tree_neighbors(world, receiver.origin, ["oTree"; 4]);
        let state = setup_neighbors(world, receiver, sides);
        if !tree_above {
            top.clone_into(receiver.instance.sprite_mut(state));
            state.set_value("depth", 1.0);
        }
    });
    let left = if cemetery {
        "sTreeBranchDeadL"
    } else {
        "sTreeBranchLeft"
    };
    Selection::Family("oTreeBranch").visit_active(world, |world, receiver, _| {
        let sides @ [leaves_above, _, _, tree_on_right] = tree_neighbors(
            world,
            receiver.origin,
            ["oLeaves", "oTreeBranch", "oTreeBranch", "oTree"],
        );
        let state = setup_neighbors(world, receiver, sides);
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
                let pos = rng.scatter(receiver.origin.offset(8.0, 8.0), 9);
                world.spawn_generated(rng, "oLeaf", pos);
            }
            if let Instance::Tile(index) = receiver.instance {
                receivers::clear_tile_without_fluid_check(world, index);
            }
            world.entity_mut(id).unwrap().alive = false;
            // Source continues the script after destruction, but its remaining
            // sprite write targets the deleted receiver and cannot affect queries.
        } else if tree_on_right {
            left.clone_into(receiver.instance.sprite_mut(state));
        }
    });
}

#[cfg(test)]
#[path = "canopy_tests.rs"]
mod tests;
