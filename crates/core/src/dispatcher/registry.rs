//! Source resource arrays, ordered registration, and identity queries.
use super::membership::{ActorSlots, actor_slots};
use super::{Instance, State};
use crate::{Entity, Game, catalog};
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::Arc;

pub(super) fn source_name(game: &Game, instance: Instance) -> &str {
    instance
        .entity_id()
        .and_then(|id| live_entity_source(game, id))
        .map_or_else(|| instance.object(game), |(_, name)| name)
}

pub(crate) fn live_entity_source(game: &Game, id: u64) -> Option<(usize, &str)> {
    let slot = game.world.live_entity_index(id)?;
    Some((slot, entity_source_name(game, &game.world.entities[slot])?))
}

pub(super) fn resource(game: &Game, instance: Instance) -> i32 {
    catalog::resource_order_key(source_name(game, instance))
}
pub(super) fn metadata_index(game: &Game, e: &Entity) -> Option<usize> {
    if e.object != "oTerrainMetadata" {
        return None;
    }
    let x = (e.pos.x / 16.0).floor() as i32;
    let y = (e.pos.y / 16.0).floor() as i32;
    (x >= 0 && y >= 0 && (x as usize) < game.world.width && (y as usize) < game.world.height)
        .then(|| y as usize * game.world.width + x as usize)
}

fn entity_source_name<'a>(game: &'a Game, entity: &'a Entity) -> Option<&'a str> {
    if entity.object != "oTerrainMetadata" {
        return Some(&entity.object);
    }
    let tile = game.world.tiles.get(metadata_index(game, entity)?)?;
    matches!(tile.object.as_str(), "oTree" | "oLava").then_some(tile.object.as_str())
}

pub(super) fn rebuild_resources(game: &mut Game) {
    // Activation rebuilds from the last stored record for each ID.
    let actor_resource = |e: &Entity| {
        let object = if e.alive {
            entity_source_name(game, e).unwrap_or(&e.object)
        } else {
            &e.object
        };
        (e.id, catalog::resource_order_key(object))
    };
    let entity_resources: FxHashMap<_, _> =
        game.world.entities.iter().map(actor_resource).collect();
    let mut resources = std::mem::take(&mut game.dispatcher.resource_order);
    resources.values_mut().for_each(Vec::clear);
    for &instance in &game.dispatcher.active_order {
        let key = instance
            .entity_id()
            .and_then(|id| entity_resources.get(&id).copied())
            .unwrap_or_else(|| resource(game, instance));
        resources.entry(key).or_default().push(instance);
    }
    resources.retain(|_, entries| !entries.is_empty());
    let state = &mut game.dispatcher;
    state.resource_order = resources;
    state.registration_order.clone_from(&state.active_order);
}
fn retain_registrations(state: &mut State, mut keep: impl FnMut(&Instance) -> bool) {
    state.active_order.retain(&mut keep);
    state.inactive_order.retain(&mut keep);
    state.registration_order.retain(&mut keep);
    for instances in state.resource_order.values_mut() {
        instances.retain(&mut keep);
    }
}

pub(super) fn remove_entity_registrations(game: &mut Game, ids: &FxHashSet<u64>) {
    if !ids.is_empty() {
        retain_registrations(
            &mut game.dispatcher,
            |entry| !matches!(entry, Instance::Entity(id) if ids.contains(id)),
        );
    }
}
pub(super) fn registration_revision(game: &Game) -> (u64, u64, u64) {
    (
        game.world.next_id,
        game.world.tile_revision,
        game.level_tick,
    )
}

/// Register births without rebuilding or reordering existing source arrays.
pub(crate) fn sync_newborns(game: &mut Game) {
    let revision = registration_revision(game);
    if game.dispatcher.synced_revision == Some(revision) {
        return;
    }
    game.dispatcher.synced_revision = Some(revision);
    unregister_replaced_terrain(game);
    register_births(game);
    move_changed_instances(game);
}

fn unregister_replaced_terrain(game: &mut Game) {
    let state = &mut game.dispatcher;
    let hidden: FxHashSet<_> = state.hidden_tiles.iter().map(|(i, _)| *i).collect();
    let changes: FxHashSet<_> = state
        .known_terrain
        .iter()
        .filter_map(|(&i, (serial, object))| {
            let replaced = game.world.tiles.get(i).is_none_or(|tile| {
                tile.object.is_empty() || tile.creation_serial != *serial || tile.object != *object
            });
            (replaced && !hidden.contains(&i)).then_some(i)
        })
        .collect();
    if changes.is_empty() {
        return;
    }
    retain_registrations(
        state,
        |entry| !matches!(entry, Instance::Terrain(index) if changes.contains(index)),
    );
    Arc::make_mut(&mut state.known_terrain).retain(|index, _| !changes.contains(index));
    let changed_keys: FxHashSet<_> = changes.into_iter().map(|index| index.to_string()).collect();
    game.data.retain(|key, _| {
        let index = key.strip_prefix("traps_create_terrain:").or_else(|| {
            let (index, _) = key.strip_prefix("hazard:")?.split_once(':')?;
            Some(index)
        });
        !index.is_some_and(|index| changed_keys.contains(index))
    });
}

fn terrain_births<'a>(
    game: &'a Game,
    known: &'a FxHashSet<Instance>,
) -> impl Iterator<Item = (u64, Instance)> + 'a {
    game.world
        .tiles
        .iter()
        .enumerate()
        .filter_map(|(index, tile)| {
            let instance = Instance::Terrain(index);
            (!tile.object.is_empty() && !known.contains(&instance))
                .then_some((tile.creation_serial, instance))
        })
}

pub(super) fn unregistered_terrain(game: &Game) -> Vec<Instance> {
    let known = game.dispatcher.managed_instances().collect();
    terrain_births(game, &known)
        .map(|(_, instance)| instance)
        .collect()
}

fn register_births(game: &mut Game) {
    let mut known = game.dispatcher.managed_instances().collect();
    let mut births: Vec<_> = terrain_births(game, &known).collect();
    if !known.contains(&Instance::Player) {
        births.push((0, Instance::Player));
    }
    for e in &game.world.entities {
        if !known.contains(&Instance::Entity(e.id)) {
            births.push((e.creation_serial, Instance::Entity(e.id)));
        }
    }
    births.sort_by_key(|(serial, _)| *serial);
    for (_, instance) in births {
        if !known.insert(instance) {
            continue;
        }
        let key = resource(game, instance);
        let state = &mut game.dispatcher;
        state.active_order.push(instance);
        state.registration_order.push(instance);
        state.resource_order.entry(key).or_default().push(instance);
        if let Instance::Terrain(i) = instance {
            let t = &game.world.tiles[i];
            Arc::make_mut(&mut state.known_terrain)
                .insert(i, (t.creation_serial, t.object.clone()));
            // Terrain Create initializes local source fields and alarms.
            crate::traps::create(game, instance);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum SourceQuery {
    ResourceChanges,
    Descendants,
}

impl SourceQuery {
    fn actor_name<'a>(self, game: &'a Game, slot: &ActorSlots) -> Option<&'a str> {
        let actors = &game.world.entities;
        let stored = &actors[slot.stored].object;
        if self == Self::Descendants && stored == "oTerrainMetadata" {
            return None;
        }
        let live = slot.live.and_then(|i| entity_source_name(game, &actors[i]));
        Some(live.unwrap_or(stored))
    }
}

fn indexed_sources<'a>(game: &'a Game, query: SourceQuery) -> impl Fn(Instance) -> Option<&'a str> {
    let slots = actor_slots(&game.world.entities);
    let mut hidden = FxHashMap::default();
    if query == SourceQuery::Descendants {
        hidden.reserve(game.dispatcher.hidden_entities.len());
        for actor in &game.dispatcher.hidden_entities {
            hidden.entry(actor.id).or_insert(actor.object.as_str());
        }
    }
    let terrain = terrain_names(&game.world, &game.dispatcher.hidden_tiles);
    move |instance| match instance {
        Instance::Entity(id) => match slots.get(&id) {
            Some(slot) => query.actor_name(game, slot),
            None => hidden.get(&id).copied(),
        },
        Instance::Terrain(index) => Some(terrain(index)),
        Instance::Player => Some(instance.object(game)),
    }
}

pub(super) fn terrain_names<'a>(
    world: &'a crate::World,
    hidden: &'a [(usize, crate::Tile)],
) -> impl Fn(usize) -> &'a str {
    // The first hidden overlay shadows replacements at that cell.
    let mut overlays = FxHashMap::with_capacity_and_hasher(hidden.len(), Default::default());
    for (index, tile) in hidden {
        overlays.entry(*index).or_insert(tile.object.as_str());
    }
    move |index| {
        overlays
            .get(&index)
            .copied()
            .or_else(|| world.tiles.get(index).map(|tile| tile.object.as_str()))
            .unwrap_or("")
    }
}

fn move_changed_instances(game: &mut Game) {
    // instance_change moves the existing identity into its new resource list.
    let source = indexed_sources(game, SourceQuery::ResourceChanges);
    let migrations: Vec<_> = game
        .dispatcher
        .resource_order
        .iter()
        .flat_map(|(&key, list)| list.iter().map(move |&instance| (key, instance)))
        .filter_map(move |(old, instance)| {
            let new = catalog::resource_order_key(source(instance)?);
            (new != old).then_some((old, new, instance))
        })
        .collect();
    let resources = &mut game.dispatcher.resource_order;
    for (old, new, instance) in migrations {
        if let Some(list) = resources.get_mut(&old) {
            list.retain(|entry| *entry != instance);
        }
        resources.entry(new).or_default().push(instance);
    }
}
/// Notify the dispatcher of an explicit instance_change without a birth.
pub fn changed_instance(game: &mut Game) {
    game.dispatcher.synced_revision = None;
}

pub fn descendant_instances(game: &Game, parent: &str) -> Vec<Instance> {
    let [matches] = descendant_families(game, [parent]);
    matches
}

fn active_actor_lookup<'a>(
    game: &'a Game,
    family: &str,
) -> impl Fn(&Instance) -> Option<&'a Entity> {
    let slots = actor_slots(&game.world.entities);
    move |instance| {
        let slot = slots.get(&instance.entity_id()?)?;
        let actor = &game.world.entities[slot.live?];
        let name = SourceQuery::Descendants.actor_name(game, slot)?;
        (actor.engine_active && catalog::is_a(name, family)).then_some(actor)
    }
}

/// A detached receiver keeps its registration slot until its callback completes.
pub(crate) fn first_active_descendant_position(
    game: &Game,
    family: &str,
    receiver: Option<&Entity>,
) -> Option<crate::Vec2> {
    let actor = active_actor_lookup(game, family);
    let terrain = terrain_names(&game.world, &game.dispatcher.hidden_tiles);
    let receiver = receiver.filter(|e| e.is_active_member_of(family));
    let position = |instance: &Instance| match *instance {
        Instance::Entity(id) => actor(instance)
            .or_else(|| receiver.filter(|e| id == e.id))
            .map(|e| e.pos),
        Instance::Terrain(i) if game.world.tiles.get(i)?.engine_active => {
            catalog::is_a(terrain(i), family).then(|| game.world.tile_origin(i))
        }
        Instance::Player if game.player.engine_active => {
            catalog::is_a(instance.object(game), family).then_some(game.player.pos)
        }
        _ => None,
    };
    game.dispatcher.registration_order.iter().find_map(position)
}

pub(crate) fn active_descendant_entities<'a>(
    game: &'a Game,
    parent: &str,
) -> impl Iterator<Item = &'a Entity> {
    let actor = active_actor_lookup(game, parent);
    game.dispatcher.registration_order.iter().filter_map(actor)
}

pub(crate) fn descendant_families<const N: usize>(
    game: &Game,
    parents: [&str; N],
) -> [Vec<Instance>; N] {
    let source = indexed_sources(game, SourceQuery::Descendants);
    let mut families = std::array::from_fn(|_| Vec::new());
    for &instance in &game.dispatcher.registration_order {
        if let Some(ancestors) = source(instance).and_then(catalog::object_ancestors) {
            for (parent, members) in parents.iter().zip(&mut families) {
                if ancestors.contains(parent) {
                    members.push(instance);
                }
            }
        }
    }
    families
}
#[cfg(test)]
mod descendant_query_tests {
    use super::*;
    use crate::{Area, RulesPreset, Vec2, World};

    // Retain the pre-index lookup as an independent ordering/identity oracle.
    fn original(game: &Game, parent: &str) -> Vec<Instance> {
        game.dispatcher
            .registration_order
            .iter()
            .copied()
            .filter(|i| {
                !matches!(i, Instance::Entity(id) if i.object(game) == "oTerrainMetadata"
                && game.world.entities.iter().any(|e| e.id == *id))
                    && catalog::is_a(source_name(game, *i), parent)
            })
            .collect()
    }

    #[test]
    fn indexed_family_queries_preserve_order_hidden_storage_and_duplicate_identities() {
        let mut game = Game::shell(7, RulesPreset::Classic);
        game.world = World::new(16, 12, Area::Mines, 1);
        game.world.set_tile(2, 3, "oLava");
        game.world.set_tile(3, 3, "oTree");
        game.world.entities = vec![
            Entity::new(1, "oBomb", Vec2::new(40.0, 56.0)),
            Entity::new(2, "oTerrainMetadata", Vec2::new(40.0, 56.0)),
            Entity::new(3, "oRock", Vec2::default()),
            Entity::new(3, "oTerrainMetadata", Vec2::new(56.0, 56.0)),
            Entity::new(4, "oSnake", Vec2::default()),
            Entity::new(4, "oBat", Vec2::new(19.0, 2.0)),
        ];
        game.world.entities[2].alive = false;
        game.world.entities[4].engine_active = false;
        game.dispatcher.hidden_entities = vec![
            Entity::new(1, "oSnake", Vec2::default()),
            Entity::new(5, "oTerrainMetadata", Vec2::default()),
            Entity::new(6, "oBomb", Vec2::default()),
        ];
        game.dispatcher.hidden_tiles = vec![
            (1000, crate::Tile::new("oTree")),
            (50, crate::Tile::new("oRock")),
            (50, crate::Tile::new("oLava")),
        ];
        game.dispatcher.registration_order = vec![
            Instance::Terrain(1000),
            Instance::Entity(6),
            Instance::Player,
            Instance::Entity(3),
            Instance::Terrain(50),
            Instance::Entity(2),
            Instance::Entity(1),
            Instance::Entity(4),
            Instance::Entity(5),
            Instance::Entity(999),
            Instance::Entity(1),
        ];
        for reversed in [false, true] {
            if reversed {
                game.world.entities.reverse();
            }
            let parents = [
                "oItem",
                "oEnemy",
                "oSolid",
                "oTree",
                "oLava",
                "oTerrainMetadata",
                "oPlayer1",
                "",
                "unknown",
            ];
            for (parent, members) in parents.into_iter().zip(descendant_families(&game, parents)) {
                assert_eq!(members, original(&game, parent));
                let expected = members
                    .iter()
                    .filter_map(|i| i.live_entity(&game.world))
                    .filter(|e| e.engine_active);
                assert!(
                    active_descendant_entities(&game, parent)
                        .map(std::ptr::from_ref)
                        .eq(expected.map(std::ptr::from_ref)),
                    "active family={parent}, reversed={reversed}"
                );
                assert_eq!(
                    descendant_instances(&game, parent),
                    original(&game, parent),
                    "family={parent}, reversed={reversed}"
                );
            }
        }
    }
}
