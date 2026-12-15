use crate::catalog::{self, CollisionMask};
use crate::dispatcher::{Instance, descendant_instances, register_instances};
use crate::{CollisionPrecision, Entity, Game, Rect, Vec2, World};

/// Ladder insets can reverse the corners or leave both endpoints equal.
pub(crate) fn ladder_contact(world: &World, bounds: Rect, excluded: Option<u64>) -> bool {
    let first = Vec2::new(bounds.x + 8.0, bounds.y + 8.0);
    let last = Vec2::new(bounds.x + bounds.w - 8.0, bounds.y + bounds.h - 8.0);
    ["oLadderTop", "oLadder"].into_iter().any(|family| {
        world.rectangle_family_except(first, last, family, excluded, CollisionPrecision::Precise)
    })
}

pub(crate) fn solid_mask(world: &World, r: Rect, excluded: u64) -> bool {
    // Round complete endpoints independently. Held solids remain eligible.
    world.solid_line_except(
        Vec2::new(r.x.round_ties_even(), r.y.round_ties_even()),
        Vec2::new(
            (r.x + r.w - 1.0).round_ties_even(),
            (r.y + r.h - 1.0).round_ties_even(),
        ),
        excluded,
    )
}

pub(crate) struct RegisteredMask {
    pub(crate) instance: Instance,
    pub(crate) origin: Vec2,
    pub(crate) mask: CollisionMask,
}

fn receiver_mask(
    world: &World,
    instance: Instance,
    accepts: impl FnOnce(bool, &str) -> bool,
) -> Option<RegisteredMask> {
    let (origin, mask) = match instance {
        Instance::Terrain(index) => {
            world
                .tiles
                .get(index)
                .filter(|tile| accepts(tile.engine_active, &tile.object))?;
            (world.tile_origin(index), world.tile_mask_at_index(index))
        }
        Instance::Entity(id) => {
            let entity = world
                .entity(id)
                .filter(|entity| accepts(entity.engine_active, &entity.object))?;
            (entity.pos, entity.collision_mask())
        }
        Instance::Player => return None,
    };
    Some(RegisteredMask {
        instance,
        origin,
        mask,
    })
}

/// The first live slot must itself be active, even when another slot shares its ID.
pub(crate) fn active_receiver(
    world: &World,
    instance: Instance,
    family: Option<&str>,
) -> Option<RegisteredMask> {
    receiver_mask(world, instance, |active, object| {
        active && family.is_none_or(|group| catalog::is_a(object, group))
    })
}

/// Registration can resolve a hidden tile to an empty visible cell.
fn occupied_mask(
    world: &World,
    instance: Instance,
    accepts: impl FnOnce(bool) -> bool,
) -> Option<RegisteredMask> {
    receiver_mask(world, instance, |active, object| {
        (!matches!(instance, Instance::Terrain(_)) || !object.is_empty()) && accepts(active)
    })
}

/// Activity can come from any slot with the ID. Geometry and position
/// always use the first live slot, including when that slot is inactive.
fn registered_mask(game: &Game, instance: Instance) -> Option<RegisteredMask> {
    occupied_mask(&game.world, instance, |active| {
        active || crate::dispatcher::is_active(game, instance)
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

/// The mattock checks every registered support, including inactive instances.
pub(crate) fn registered_solid_at(game: &Game, point: Vec2) -> bool {
    descendant_instances(game, "oSolid")
        .into_iter()
        .filter_map(|instance| occupied_mask(&game.world, instance, |_| true))
        .any(|solid| solid.mask.contains(point, CollisionPrecision::BoundingBox))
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

/// One overlap admits every candidate, including non-overlapping receivers.
pub(crate) fn family_after_contact<'a>(
    members: impl Iterator<Item = &'a Entity>,
    corners: [Vec2; 2],
) -> Option<Vec<&'a Entity>> {
    let family: Vec<_> = members.collect();
    let contact = family
        .iter()
        .any(|entity| entity.mask_bbox_overlaps(corners));
    contact.then_some(family)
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

/// Seed with the first receiver, even if its distance is non-finite.
/// Only a strictly closer candidate can replace it.
pub(crate) fn nearest_in_order<'a>(
    candidates: impl IntoIterator<Item = &'a Entity>,
    distance: impl Fn(&Entity) -> f64,
) -> Option<&'a Entity> {
    let mut candidates = candidates.into_iter();
    let first = candidates.next()?;
    nearest_below(candidates, distance(first), distance).or(Some(first))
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
        entity.pos.distance_squared(origin)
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
    let corners = pos.square_corners(8.0);
    let active = || game.world.active_family_entities(family, None);
    if !active().any(|entity| entity.mask_bbox_overlaps(corners)) {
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

/// Direct calls see raw births after registrations, without running Create.
fn candidates_with_raw_entities(game: &Game, family: &str) -> Vec<Instance> {
    let mut candidates = descendant_instances(game, family);
    if !game.dispatcher.running {
        for entity in &game.world.entities {
            let instance = Instance::Entity(entity.id);
            if catalog::is_a(&entity.object, family) && !candidates.contains(&instance) {
                candidates.push(instance);
            }
        }
    }
    candidates
}

pub(crate) fn active_targets<'a>(game: &'a Game, family: &str) -> impl Iterator<Item = &'a Entity> {
    candidates_with_raw_entities(game, family)
        .into_iter()
        .filter_map(|instance| instance.live_entity(&game.world))
        .filter(|target| target.engine_active)
}

pub(crate) fn ordered_family_candidates(game: &Game, family: &str) -> Vec<Instance> {
    let mut candidates = candidates_with_raw_entities(game, family);
    if !game.dispatcher.running {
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
    ordered_family_candidates(game, family)
        .into_iter()
        .filter_map(|instance| occupied_mask(&game.world, instance, |active| active))
        .map(|receiver| receiver.mask)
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
    fn first_receiver_and_fixed_initial_distance_differ_on_invalid_positions() {
        let origin = Vec2::default();
        let invalid = Entity::new(1, "oRope", Vec2::new(f64::NAN, 0.0));
        let left = Entity::new(2, "oRope", Vec2::new(-1.0, 0.0));
        let right = Entity::new(3, "oRope", Vec2::new(1.0, 0.0));
        let distance = |e: &Entity| e.pos.distance(origin);
        let receivers = [&invalid, &left, &right];
        assert_eq!(
            nearest_in_order(receivers, distance).unwrap().id,
            invalid.id
        );
        assert_eq!(nearest_by_origin(origin, receivers).unwrap().id, left.id);
        assert_eq!(
            nearest_in_order([&right, &left], distance).unwrap().id,
            right.id
        );
    }

    #[test]
    fn active_targets_keep_registered_duplicates_then_unique_raw_births_off_dispatch() {
        let mut game = Game::shell(7, RulesPreset::Classic);
        game.world = World::new(8, 8, Area::Mines, 1);
        game.world.set_tile(0, 0, "oRock");
        for id in [1, 2, 1, 3, 3, 4] {
            game.world
                .entities
                .push(Entity::new(id, "oRock", Vec2::default()));
        }
        game.world.entities[3].engine_active = false;
        game.dispatcher.registration_order = vec![
            Instance::Entity(2),
            Instance::Terrain(0),
            Instance::Entity(2),
        ];
        let ids = |game: &Game| {
            active_targets(game, "oRock")
                .map(|e| e.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&game), [2, 2, 1, 4]);
        game.dispatcher.running = true;
        assert_eq!(ids(&game), [2, 2]);
    }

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
    fn registered_support_includes_inactive_solids_and_excludes_unregistered_births() {
        let mut game = Game::shell(7, RulesPreset::Classic);
        game.world = World::new(8, 8, Area::Mines, 1);
        let actor = Vec2::new(32.0, 48.0);
        let tile = Vec2::new(64.0, 48.0);
        let id = game.world.spawn("oBlock", actor);
        game.world.set_tile(4, 3, "oBrick");
        for point in [actor, tile] {
            assert!(game.world.point_family_active(point, "oSolid"));
            assert!(!registered_solid_at(&game, point));
        }

        game.dispatcher.registration_order = vec![Instance::Entity(id), Instance::Terrain(28)];
        game.world.entity_mut(id).unwrap().engine_active = false;
        game.world.tiles[28].engine_active = false;
        for point in [actor, tile] {
            assert!(registered_solid_at(&game, point));
            assert!(!game.world.point_family_active(point, "oSolid"));
        }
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
