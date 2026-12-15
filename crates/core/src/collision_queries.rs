use crate::catalog::{self, CollisionMask};
use crate::dispatcher::{Instance, descendant_instances, register_instances};
use crate::{CollisionPrecision, Entity, Game, Vec2};

pub(crate) struct RegisteredMask {
    pub(crate) instance: Instance,
    pub(crate) origin: Vec2,
    pub(crate) mask: CollisionMask,
}

/// Activity can come from any slot with the ID. Geometry and position
/// always use the first live slot, including when that slot is inactive.
fn registered_mask(game: &Game, instance: Instance) -> Option<RegisteredMask> {
    if !crate::dispatcher::is_active(game, instance) {
        return None;
    }
    let world = &game.world;
    let (origin, mask) = match instance {
        Instance::Entity(id) => {
            let entity = world.entity(id)?;
            (entity.pos, entity.collision_mask())
        }
        Instance::Terrain(index) => (instance.position(game), world.tile_mask_at_index(index)),
        Instance::Player => return None,
    };
    Some(RegisteredMask {
        instance,
        origin,
        mask,
    })
}

/// Registered terrain and actors only. No Create or compatibility births.
pub(crate) fn registered_family_masks(
    game: &Game,
    family: &str,
) -> impl Iterator<Item = RegisteredMask> {
    descendant_instances(game, family)
        .into_iter()
        .filter_map(move |instance| registered_mask(game, instance))
}

pub(crate) fn first_registered_point(game: &Game, family: &str, point: Vec2) -> Option<Instance> {
    registered_family_masks(game, family)
        .find(|target| target.mask.contains(point, CollisionPrecision::BoundingBox))
        .map(|target| target.instance)
}

/// The point gate and first overlapping receiver can be different instances.
/// Excluding a caller affects only the overlap, never the point gate.
pub(crate) fn gated_registered_overlap(
    game: &Game,
    family: &str,
    gate: Vec2,
    source: &Entity,
    position: Vec2,
    excluded: Option<Instance>,
) -> Option<RegisteredMask> {
    let targets = descendant_instances(game, family);
    let masks = || {
        targets
            .iter()
            .filter_map(|&instance| registered_mask(game, instance))
    };
    if !masks().any(|target| target.mask.contains(gate, CollisionPrecision::BoundingBox)) {
        return None;
    }
    let source_mask = source.collision_mask_at(position);
    masks().find(|target| {
        Some(target.instance) != excluded && source_mask.intersects_mask(&target.mask)
    })
}

fn nearest_below<'a>(
    candidates: impl IntoIterator<Item = &'a Entity>,
    mut limit: f64,
    distance: impl Fn(&Entity) -> f64,
) -> Option<&'a Entity> {
    let mut nearest = None;
    for entity in candidates {
        let candidate = distance(entity);
        if candidate < limit {
            nearest = Some(entity);
            limit = candidate;
        }
    }
    nearest
}

pub(crate) fn nearest_by_origin<'a>(
    origin: Vec2,
    candidates: impl IntoIterator<Item = &'a Entity>,
) -> Option<&'a Entity> {
    nearest_below(candidates, f64::INFINITY, |entity| {
        entity.pos.distance(origin)
    })
}

pub(crate) fn source_instance_nearest<'a>(
    origin: Vec2,
    candidates: impl IntoIterator<Item = &'a Entity>,
) -> Option<u64> {
    const INITIAL_SQUARED_DISTANCE: f64 = 10_000_000_000.0;
    nearest_below(candidates, INITIAL_SQUARED_DISTANCE, |entity| {
        let dx = entity.pos.x - origin.x;
        let dy = entity.pos.y - origin.y;
        dx * dx + dy * dy
    })
    .map(|entity| entity.id)
}

/// Registered actors lead pending births, with storage order breaking equal ranks.
pub(crate) fn family_rank(game: &Game, family: &str) -> impl Fn(&Entity) -> (bool, u64) + use<> {
    let registered = descendant_instances(game, family);
    move |entity| match registered
        .iter()
        .position(|&id| id == Instance::Entity(entity.id))
    {
        Some(rank) => (false, rank as u64),
        None => (true, entity.creation_serial),
    }
}

pub(crate) fn first_active_family_entity<'a>(
    game: &'a Game,
    family: &'a str,
) -> Option<&'a Entity> {
    let rank = family_rank(game, family);
    game.world
        .active_family_entities(family, None)
        .min_by_key(|entity| rank(entity))
}

/// An overlap enables the hit. The nearest actor in the entire family delivers it.
pub(crate) fn nearest_player_hazard<'a>(game: &'a Game, family: &'a str) -> Option<&'a Entity> {
    let pos = game.player.pos;
    let first = pos.offset(-8.0, -8.0);
    let second = pos.offset(8.0, 8.0);
    let active = || game.world.active_family_entities(family, None);
    if !active().any(|entity| {
        entity
            .collision_mask()
            .intersects_rectangle_bbox(first, second)
    }) {
        return None;
    }
    let rank = family_rank(game, family);
    active().min_by(|a, b| {
        a.pos
            .distance(pos)
            .total_cmp(&b.pos.distance(pos))
            .then_with(|| rank(a).cmp(&rank(b)))
    })
}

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
                Some(world.tile_mask_at_index(index))
            }
            Instance::Player => None,
        })
        .any(matches)
}

pub(crate) struct PlayerContact<'a> {
    candidates: Vec<&'a Entity>,
    pub(crate) origin: Vec2,
    pub(crate) receiver: Option<&'a Entity>,
}

impl PlayerContact<'_> {
    pub(crate) fn contains_subtype(&self, point: Vec2, object: &str) -> bool {
        self.candidates.iter().any(|entity| {
            entity.object == object && entity.mask_contains(point, CollisionPrecision::BoundingBox)
        })
    }
}

/// The origin-point gate and full-mask receiver are independent source queries.
/// Both see the active registered family in order, before any player snap.
pub(crate) fn player_door_contact<'a>(
    game: &'a mut Game,
    family: &str,
) -> Option<PlayerContact<'a>> {
    register_instances(game);
    registered_player_contact(game, family)
}

pub(crate) fn registered_player_contact<'a>(
    game: &'a Game,
    family: &str,
) -> Option<PlayerContact<'a>> {
    let candidates: Vec<_> = crate::dispatcher::active_descendant_entities(game, family).collect();
    let origin = game.player.pos;
    if !candidates
        .iter()
        .any(|entity| entity.mask_contains(origin, CollisionPrecision::BoundingBox))
    {
        return None;
    }
    let player_mask = game.player.collision_mask();
    let receiver = candidates
        .iter()
        .copied()
        .find(|entity| player_mask.intersects_mask(&entity.collision_mask()));
    Some(PlayerContact {
        candidates,
        origin,
        receiver,
    })
}

#[cfg(test)]
mod registered_mask_tests {
    use super::*;
    use crate::{Area, RulesPreset, World};

    #[test]
    fn registration_activity_and_live_geometry_can_come_from_different_slots() {
        let mut game = Game::shell(7, RulesPreset::Classic);
        game.world = World::new(8, 8, Area::Mines, 1);
        let active = Vec2::new(48.0, 56.0);
        let mut retired = Entity::new(1, "oRock", Vec2::default());
        retired.alive = false;
        let mut live = Entity::new(1, "oRock", active);
        live.engine_active = false;
        game.world.entities = vec![retired, live, Entity::new(2, "oRock", active)];
        game.world.set_tile(2, 3, "oRock");
        game.dispatcher.registration_order = vec![
            Instance::Entity(1),
            Instance::Terrain(26),
            Instance::Entity(1),
            Instance::Player,
        ];
        let hits = |g: &Game| {
            registered_family_masks(g, "oRock")
                .map(|target| (target.instance, target.origin))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            hits(&game),
            vec![
                (Instance::Entity(1), active),
                (Instance::Terrain(26), Vec2::new(32.0, 48.0)),
                (Instance::Entity(1), active),
            ]
        );
        game.world.entities[0].engine_active = false;
        game.world.tiles[26].engine_active = false;
        assert!(hits(&game).is_empty());
    }

    #[test]
    fn point_gate_can_be_an_excluded_caller_while_a_different_target_receives_overlap() {
        let mut game = Game::shell(7, RulesPreset::Classic);
        game.world = World::new(16, 12, Area::Mines, 1);
        let here = Vec2::new(64.0, 64.0);
        let there = Vec2::new(160.0, 64.0);
        game.world.entities = vec![
            Entity::new(1, "oRock", here),
            Entity::new(2, "oRock", there),
        ];
        game.dispatcher.registration_order = vec![Instance::Entity(1), Instance::Entity(2)];
        let caller = &game.world.entities[1];
        let gate = caller.collision_mask().point_bounds();
        let point = Vec2::new(gate.x + gate.w / 2.0, gate.y + gate.h / 2.0);
        let hit = |p, id| {
            gated_registered_overlap(&game, "oRock", p, caller, here, Some(Instance::Entity(id)))
                .map(|target| target.instance)
        };
        assert_eq!(hit(point, 2), Some(Instance::Entity(1)));
        assert_eq!(hit(point, 1), None);
        assert_eq!(hit(Vec2::default(), 2), None);
    }
}
