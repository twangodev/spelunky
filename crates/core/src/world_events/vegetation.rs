//! Tree terrain metadata and the Tree, Leaves and Branch callbacks.
use crate::{Entity, Game, Vec2};

use super::{point_family, spawn_runtime_object, world_point_family};

pub(super) fn register_raw_trees(game: &mut Game) {
    // Generated/imported producers register these at Create time. A stable
    // grid-order fallback also supports raw World::set_tile fixtures/authors.
    let mut registered_trees = vec![false; game.world.tiles.len()];
    for e in &game.world.entities {
        if e.alive && e.object == "oTerrainMetadata" && e.value("tree_initialized") != 0.0 {
            let x = (e.pos.x / 16.0).floor() as usize;
            let y = (e.pos.y / 16.0).floor() as usize;
            if x < game.world.width && y < game.world.height {
                registered_trees[y * game.world.width + x] = true;
            }
        }
    }
    let raw_trees: Vec<_> = game
        .world
        .tiles
        .iter()
        .enumerate()
        .filter_map(|(i, tile)| {
            if tile.object != "oTree" {
                return None;
            }
            let x = i % game.world.width;
            let y = i / game.world.width;
            (!registered_trees[i]).then_some((x, y))
        })
        .collect();
    for (x, y) in raw_trees {
        initialize_tree(&mut game.world, x, y);
    }
}

pub(super) fn canopy_tick(game: &mut Game, count: usize) {
    // Classic's Step dispatcher iterates object resources first, then each
    // object's instances in creation order: Tree 585, Leaves 586, Branch 587.
    // Stored Tree metadata occupies that instance's producer creation slot.
    for object in ["oTree", "oLeaves", "oTreeBranch"] {
        for index in 0..count {
            let e = &game.world.entities[index];
            let stored_tree = e.object == "oTerrainMetadata" && e.value("tree_initialized") != 0.0;
            if !e.alive || (e.object != object && !(object == "oTree" && stored_tree)) {
                continue;
            }
            if object == "oLeaves" && e.value("leaves_initialized") == 0.0 {
                let id = e.id;
                let cemetery = game.flags.contains("cemetery") || game.flags.contains("cemetary");
                initialize_leaves(&mut game.world, id, cemetery);
            }
            let mut e = game.world.entities[index].clone();
            if object == "oTree" {
                tree(game, &mut e, stored_tree);
            } else {
                canopy(game, &mut e);
            }
            game.world.entities[index] = e;
        }
    }
}

/// Keep a stored Tree's Step at its source creation position among the room's
/// instances. Reusing metadata preserves its stable id and cell-local fields.
pub(crate) fn initialize_tree(world: &mut crate::World, x: usize, y: usize) -> u64 {
    let pos = Vec2::new(x as f64 * 16.0 + 8.0, y as f64 * 16.0 + 8.0);
    if let Some(index) = world.entities.iter().position(|e| {
        e.alive
            && e.object == "oTerrainMetadata"
            && (e.pos.x / 16.0).floor() as usize == x
            && (e.pos.y / 16.0).floor() as usize == y
    }) {
        if world.entities[index].value("tree_initialized") != 0.0 {
            return world.entities[index].id;
        }
        let mut metadata = world.entities.remove(index);
        metadata.pos = pos;
        metadata.previous_pos = pos;
        initialize_tree_source_fields(&mut metadata);
        let id = metadata.id;
        world.entities.push(metadata);
        return id;
    }
    let id = world.spawn("oTerrainMetadata", pos);
    let metadata = world.entity_mut(id).unwrap();
    metadata.sprite.clear();
    initialize_tree_source_fields(metadata);
    id
}

fn initialize_tree_source_fields(entity: &mut Entity) {
    entity.text.insert("type".into(), "Tree".into());
    entity.data.insert("burning".into(), 0.0);
    entity.data.insert("tree_initialized".into(), 1.0);
}

pub(super) fn tree(game: &mut Game, e: &mut Entity, metadata: bool) {
    let view = game.simulation_view_rect();
    let pos = if metadata {
        Vec2::new(e.pos.x - 8.0, e.pos.y - 8.0)
    } else {
        e.pos
    };
    if pos.x <= view.x - 16.0
        || pos.x >= view.x + view.w + 16.0
        || pos.y <= view.y - 16.0
        || pos.y >= view.y + view.h + 16.0
        || point_family(game, Vec2::new(pos.x, pos.y + 16.0), "oSolid")
    {
        return;
    }
    let destroyed = if metadata {
        crate::items::explosives::destroy_unsupported_tree_tile(
            game,
            (pos.x / 16.0).floor() as usize,
            (pos.y / 16.0).floor() as usize,
        )
    } else {
        crate::items::explosives::destroy_unsupported_tree_instance(game, e.id)
    };
    if destroyed {
        // Preserve the canonical callback's bookkeeping when the dispatcher
        // writes its local clone back to storage.
        if let Some(updated) = game.world.entities.iter().find(|other| other.id == e.id) {
            *e = updated.clone();
        }
        e.alive = false;
    }
}

/// Source Leaves Create runs synchronously in the tree generator. The runtime
/// fallback also supports instances authored outside that producer.
pub(crate) fn initialize_leaves(world: &mut crate::World, id: u64, cemetery: bool) {
    let Some(e) = world.entity(id) else { return };
    if e.value("leaves_initialized") != 0.0 {
        return;
    }
    let left = Vec2::new(e.pos.x - 16.0, e.pos.y);
    let right_sprite =
        world_point_family(world, left, "oTree") || world_point_family(world, left, "oLeaves");
    let sprite = match (cemetery, right_sprite) {
        (false, false) => "sLeaves",
        (false, true) => "sLeavesRight",
        (true, false) => "sLeavesDead",
        (true, true) => "sLeavesDeadR",
    };
    let e = world.entity_mut(id).unwrap();
    e.sprite = sprite.into();
    e.data.insert("sprite_set".into(), 0.0);
    e.data.insert("leaves_initialized".into(), 1.0);
}

pub(super) fn canopy(game: &mut Game, e: &mut Entity) {
    let view = game.simulation_view_rect();
    let branch = e.object == "oTreeBranch";
    let support = |x| {
        let point = Vec2::new(x, e.pos.y);
        point_family(game, point, "oTree") || (!branch && point_family(game, point, "oLeaves"))
    };
    let left = support(e.pos.x - 16.0);
    let right = support(e.pos.x + 16.0);
    // The source never changes spriteSet after Create.
    if !branch && e.value("sprite_set") == 0.0 && left && right {
        e.set_sprite("sLeavesTop");
    }
    let inside_view = e.pos.x > view.x - 16.0
        && e.pos.x < view.x + view.w + 16.0
        && e.pos.y > view.y - 16.0
        && e.pos.y < view.y + view.h + 16.0;
    if !inside_view {
        return;
    }
    let unsupported = if branch {
        !left && !right
    } else {
        match e.sprite.as_str() {
            "sLeavesTop" => !left || !right,
            "sLeaves" | "sLeavesDead" => !right,
            "sLeavesRight" | "sLeavesDeadR" => !left,
            _ => false,
        }
    };
    if !unsupported {
        return;
    }
    e.alive = false;
    if matches!(
        e.sprite.as_str(),
        "sLeavesDead" | "sLeavesDeadR" | "sTreeBranchDeadL" | "sTreeBranchDeadR"
    ) {
        return;
    }
    for _ in 0..if branch { 1 } else { 2 } {
        let x = e.pos.x + 8.0 + f64::from(game.rng.range(9)) - f64::from(game.rng.range(9));
        let y = e.pos.y + 8.0 + f64::from(game.rng.range(9)) - f64::from(game.rng.range(9));
        spawn_runtime_object(game, "oLeaf", Vec2::new(x, y));
    }
}
