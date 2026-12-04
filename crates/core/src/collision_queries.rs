use crate::catalog::{self, CollisionMask};
use crate::dispatcher::{Instance, descendant_instances};
use crate::{CollisionPrecision, Entity, Game, Vec2};

pub(crate) fn ordered_family_candidates(game: &Game, family: &str) -> Vec<Instance> {
    let mut candidates = descendant_instances(game, family);
    if !game.dispatcher.running {
        // Compatibility callers can see unregistered World births without
        // running Create. Registered identities come first, then raw storage.
        for entity in &game.world.entities {
            let instance = Instance::Entity(entity.id);
            if catalog::is_a(&entity.object, family) && !candidates.contains(&instance) {
                candidates.push(instance);
            }
        }
        for (index, tile) in game.world.tiles.iter().enumerate() {
            let instance = Instance::Terrain(index);
            if catalog::is_a(&tile.object, family) && !candidates.contains(&instance) {
                candidates.push(instance);
            }
        }
    }
    candidates
}

/// Query active family tiles and entities with precision and caller exclusion
/// disabled. The source compares both flags against 0.5 at 0x55C044, so
/// FlareCrate's -1/-1 uses this query too.
pub(crate) fn source_point_bbox(game: &Game, point: Vec2, family: &str) -> bool {
    any_active_family_mask(game, family, |mask| {
        mask.contains(point, CollisionPrecision::BoundingBox)
    })
}

pub(crate) fn any_active_family_mask(
    game: &Game,
    family: &str,
    matches: impl FnMut(CollisionMask) -> bool,
) -> bool {
    let world = &game.world;
    ordered_family_candidates(game, family)
        .into_iter()
        .filter_map(|instance| match instance {
            Instance::Entity(id) => world
                .entity(id)
                .filter(|entity| entity.engine_active)
                .map(Entity::collision_mask),
            Instance::Terrain(index) => {
                world
                    .tiles
                    .get(index)
                    .filter(|tile| tile.engine_active && !tile.object.is_empty())?;
                Some(world.tile_collision_mask(
                    (index % world.width) as i32,
                    (index / world.width) as i32,
                ))
            }
            Instance::Player => None,
        })
        .any(matches)
}
