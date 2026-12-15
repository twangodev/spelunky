//! Activation membership and physical storage of inactive instances.
use super::{
    Instance,
    registry::{metadata_index, rebuild_resources, sync_newborns},
};
use crate::{Entity, Game, Rect, Vec2, catalog};
use std::collections::{HashMap, HashSet};

pub(super) fn stored_entity(game: &Game, id: u64) -> Option<&Entity> {
    game.world
        .entities
        .iter()
        .chain(game.dispatcher.hidden_entities.iter())
        .find(|entity| entity.id == id)
}

/// Callback activation may move a still-live Destroy receiver out of World.
pub(crate) fn stored_entity_mut(game: &mut Game, id: u64) -> Option<&mut Entity> {
    game.world
        .entities
        .iter_mut()
        .chain(game.dispatcher.hidden_entities.iter_mut())
        .find(|entity| entity.id == id)
}

pub(crate) fn take_stored_entity(game: &mut Game, id: u64) -> Option<Entity> {
    if let Some(index) = game
        .world
        .entities
        .iter()
        .position(|entity| entity.id == id)
    {
        return Some(game.world.entities.remove(index));
    }
    let index = game
        .dispatcher
        .hidden_entities
        .iter()
        .position(|entity| entity.id == id)?;
    Some(game.dispatcher.hidden_entities.remove(index))
}

/// Retire this identity, preserving a replacement born at the same grid cell.
pub(crate) fn retire_solid_terrain(game: &mut Game, index: usize, serial: u64) {
    let same = game
        .world
        .tiles
        .get(index)
        .is_some_and(|tile| tile.creation_serial == serial);
    let hidden = game
        .dispatcher
        .hidden_tiles
        .iter()
        .position(|(i, tile)| *i == index && tile.creation_serial == serial);
    if let Some(hidden) = hidden {
        game.dispatcher.hidden_tiles.remove(hidden);
    }
    if same || (hidden.is_some() && game.world.tiles[index].object.is_empty()) {
        let water_was_dirty = game.world.fluid_dirty;
        game.world
            .set_tile(index % game.world.width, index / game.world.width, "");
        game.world.fluid_dirty = water_was_dirty;
    }
}

pub(super) fn alive(game: &Game, instance: Instance) -> bool {
    match instance {
        Instance::Player => true,
        Instance::Entity(id) => game.world.entities.iter().any(|e| e.id == id && e.alive),
        Instance::Terrain(i) => game
            .world
            .tiles
            .get(i)
            .is_some_and(|t| !t.object.is_empty()),
    }
}

pub fn is_active(game: &Game, instance: Instance) -> bool {
    match instance {
        Instance::Player => game.player.engine_active,
        Instance::Entity(id) => game
            .world
            .entities
            .iter()
            .any(|e| e.id == id && e.engine_active),
        Instance::Terrain(i) => game
            .world
            .tiles
            .get(i)
            .is_some_and(|t| t.engine_active && !t.object.is_empty()),
    }
}

pub(super) fn can_receive_events(game: &Game, instance: Instance) -> bool {
    let Instance::Entity(id) = instance else {
        return is_active(game, instance);
    };
    // Duplicate entries can satisfy liveness and activity separately.
    let mut any_alive = false;
    let mut any_active = false;
    for entity in game.world.entities.iter().filter(|entity| entity.id == id) {
        any_alive |= entity.alive;
        any_active |= entity.engine_active;
        if any_alive && any_active {
            return true;
        }
    }
    false
}

pub(super) fn restore_hidden(game: &mut Game) {
    for (i, t) in std::mem::take(&mut game.dispatcher.hidden_tiles) {
        if i < game.world.tiles.len() {
            game.world.tiles[i] = t;
        }
    }
    game.world
        .entities
        .append(&mut game.dispatcher.hidden_entities);
}
pub(super) fn partition(game: &mut Game) {
    let mut visible = Vec::with_capacity(game.world.entities.len());
    for e in std::mem::take(&mut game.world.entities) {
        if e.engine_active {
            visible.push(e)
        } else {
            game.dispatcher.hidden_entities.push(e)
        }
    }
    game.world.entities = visible;
    for i in 0..game.world.tiles.len() {
        if !game.world.tiles[i].engine_active && !game.world.tiles[i].object.is_empty() {
            game.dispatcher
                .hidden_tiles
                .push((i, std::mem::take(&mut game.world.tiles[i])));
        }
    }
}
fn update_membership(game: &mut Game) {
    // A membership operation may immediately rebuild source arrays. Resolve
    // identities once from its freshly mutated flags, preserving all list
    // traversal and append/compact order below.
    let active_entities: HashSet<_> = game
        .world
        .entities
        .iter()
        .filter(|e| e.engine_active)
        .map(|e| e.id)
        .collect();
    let player_active = game.player.engine_active;
    let tiles = &game.world.tiles;
    let active_now = |instance: Instance| match instance {
        Instance::Player => player_active,
        Instance::Entity(id) => active_entities.contains(&id),
        Instance::Terrain(i) => tiles
            .get(i)
            .is_some_and(|t| t.engine_active && !t.object.is_empty()),
    };
    let changed = game.dispatcher.active_order.iter().any(|i| !active_now(*i))
        || game
            .dispatcher
            .inactive_order
            .iter()
            .any(|i| active_now(*i));
    if !changed {
        partition(game);
        return;
    }
    let mut active = Vec::new();
    let mut inactive = Vec::new();
    // GM appends reactivated instances before compacting newly deactivated ones.
    for i in std::mem::take(&mut game.dispatcher.active_order) {
        if active_now(i) {
            active.push(i)
        } else {
            inactive.push(i)
        }
    }
    let mut old_inactive = std::mem::take(&mut game.dispatcher.inactive_order);
    old_inactive.retain(|i| {
        if active_now(*i) {
            active.push(*i);
            false
        } else {
            true
        }
    });
    old_inactive.extend(inactive);
    game.dispatcher.active_order = active;
    game.dispatcher.inactive_order = old_inactive;
    rebuild_resources(game);
    partition(game);
}

/// Retire the player instance from the live engine lists while retaining the
/// Player model for host and ending state. `instance_destroy()` is synchronous:
/// the current Player Step can finish, but later phases must not visit it.
pub(crate) fn destroy_player_instance(game: &mut Game) {
    game.player.engine_active = false;
    update_membership(game);
}

fn region_overlaps(region: Rect, bounds: Rect, origin: Vec2) -> bool {
    if bounds.is_valid() {
        crate::activation::source_region_overlaps_bbox(region, bounds)
    } else {
        origin.x >= region.x
            && origin.x <= region.x + region.w
            && origin.y >= region.y
            && origin.y <= region.y + region.h
    }
}

struct RegionHits {
    player: bool,
    tiles: Vec<bool>,
    entities: Vec<bool>,
}

fn classify_region(game: &Game, region: Rect) -> RegionHits {
    let player_hit = region_overlaps(
        region,
        game.player.collision_mask().point_bounds(),
        game.player.pos,
    );
    let mut overrides = vec![None; game.world.tiles.len()];
    for e in &game.world.entities {
        if e.alive {
            if let Some(index) = metadata_index(game, e) {
                if overrides[index].is_none() {
                    if let Some(sprite) = e.text.get("terrain_sprite") {
                        overrides[index] = Some((sprite.as_str(), e.animation));
                    }
                }
            }
        }
    }
    let tile_hit: Vec<_> = game
        .world
        .tiles
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let p = Instance::Terrain(i).position(game);
            let (sprite, frame) =
                overrides[i].unwrap_or_else(|| (catalog::sprite(&t.object).unwrap_or(""), 0.0));
            let bounds = catalog::unit_unrotated_point_bounds(
                &t.object,
                sprite,
                p,
                frame,
                Vec2::new(1.0, 1.0),
            )
            .unwrap_or_else(|| {
                catalog::instance_mask(&t.object, sprite, p, frame, Vec2::new(1.0, 1.0), 0.0)
                    .point_bounds()
            });
            region_overlaps(region, bounds, p)
        })
        .collect();
    let entity_hit: Vec<_> = game
        .world
        .entities
        .iter()
        .map(|e| {
            metadata_index(game, e)
                .map(|i| tile_hit[i])
                .unwrap_or_else(|| region_overlaps(region, e.collision_point_bounds(), e.pos))
        })
        .collect();
    RegionHits {
        player: player_hit,
        tiles: tile_hit,
        entities: entity_hit,
    }
}

#[derive(Clone, Copy)]
enum RegionUpdate {
    ActivateInside,
    DeactivateOutside,
    #[cfg(test)]
    DeactivateInside,
}

impl RegionUpdate {
    fn activity(self, hit: bool) -> Option<bool> {
        match (self, hit) {
            (Self::ActivateInside, true) => Some(true),
            (Self::DeactivateOutside, false) => Some(false),
            #[cfg(test)]
            (Self::DeactivateInside, true) => Some(false),
            _ => None,
        }
    }

    fn entity_activity(self, entity: &Entity, hit: bool, stash: u64) -> Option<bool> {
        self.activity(hit)
            .filter(|_| !(entity.id == stash && entity.held && entity.value("stashed") > 0.0))
    }
}

fn stashed_entity_id(game: &Game) -> u64 {
    game.player.data.get("stash_id").copied().unwrap_or(0.0) as u64
}

fn apply_region_hits(
    game: &mut Game,
    hits: &RegionHits,
    update: RegionUpdate,
    entity_order: Option<&[usize]>,
) {
    if let Some(active) = update.activity(hits.player) {
        game.player.engine_active = active;
    }
    for (index, tile) in game.world.tiles.iter_mut().enumerate() {
        if let Some(active) = update.activity(hits.tiles[index]) {
            tile.engine_active = active;
        }
    }
    let stash = stashed_entity_id(game);
    let update_entity = |entity: &mut Entity, hit: bool| {
        if let Some(active) = update.entity_activity(entity, hit, stash) {
            entity.engine_active = active;
        }
    };
    if let Some(order) = entity_order {
        for (e, &original_index) in game.world.entities.iter_mut().zip(order) {
            update_entity(e, hits.entities[original_index]);
        }
    } else {
        for (e, &hit) in game.world.entities.iter_mut().zip(&hits.entities) {
            update_entity(e, hit);
        }
    }
}

fn restore_and_register(game: &mut Game) {
    restore_hidden(game);
    sync_newborns(game);
}

fn change_region(game: &mut Game, region: Rect, update: RegionUpdate) {
    restore_and_register(game);
    let hits = classify_region(game, region);
    apply_region_hits(game, &hits, update, None);
    update_membership(game);
}

/// Reuse the expensive hit classification for the adjacent source deactivate
/// and activate calls in oLevel Step. Keep both membership updates: the source
/// engine appends reactivated instances and compacts deactivated ones between
/// these calls, which affects later event order.
pub(super) fn level_region_change(game: &mut Game, region: Rect) {
    restore_and_register(game);
    let deactivate = RegionUpdate::DeactivateOutside;
    let activate = RegionUpdate::ActivateInside;

    // Multiple metadata overlays can compete to provide a tile's mask sprite.
    // Partition/restore may reorder those overlays between source calls, so
    // retain the original independent classifications for that edge case.
    let mut metadata_tiles = HashSet::new();
    let single_overlay_per_tile = game.world.entities.iter().all(|entity| {
        metadata_index(game, entity).is_none_or(|index| metadata_tiles.insert(index))
    });
    if !single_overlay_per_tile {
        change_region(game, region, deactivate);
        change_region(game, region, activate);
        return;
    }

    let hits = classify_region(game, region);
    let stash = stashed_entity_id(game);
    let first_active: Vec<_> = game
        .world
        .entities
        .iter()
        .zip(&hits.entities)
        .map(|(entity, &hit)| {
            deactivate
                .entity_activity(entity, hit, stash)
                .unwrap_or(entity.engine_active)
        })
        .collect();
    let mut entity_order = Vec::with_capacity(first_active.len());
    entity_order.extend(
        first_active
            .iter()
            .enumerate()
            .filter_map(|(index, &active)| active.then_some(index)),
    );
    entity_order.extend(
        first_active
            .iter()
            .enumerate()
            .filter_map(|(index, &active)| (!active).then_some(index)),
    );

    apply_region_hits(game, &hits, deactivate, None);
    update_membership(game);
    restore_and_register(game);
    apply_region_hits(game, &hits, activate, Some(&entity_order));
    update_membership(game);
}
pub fn activate_region(game: &mut Game, region: Rect) {
    change_region(game, region, RegionUpdate::ActivateInside)
}

#[cfg(test)]
pub(super) fn deactivate_region_for_test(game: &mut Game, region: Rect) {
    change_region(game, region, RegionUpdate::DeactivateInside);
}

pub fn activate_object(game: &mut Game, object: &str) {
    restore_and_register(game);
    if catalog::is_a("oPlayer1", object) {
        game.player.engine_active = true;
    }
    // The catalog and object names cannot change within these flag-only loops.
    // Resolve each distinct name once without changing either traversal order.
    let mut family_matches: HashMap<&str, bool> = HashMap::new();
    for e in &mut game.world.entities {
        if *family_matches
            .entry(e.object.as_str())
            .or_insert_with(|| catalog::is_a(&e.object, object))
        {
            e.engine_active = true;
        }
    }
    for t in &mut game.world.tiles {
        if *family_matches
            .entry(t.object.as_str())
            .or_insert_with(|| catalog::is_a(&t.object, object))
        {
            t.engine_active = true;
        }
    }
    drop(family_matches);
    update_membership(game);
}
/// Reactivate every room instance, matching GameMaker's `instance_activate_all`.
/// Pause resume calls this before the next Alarm phase; the level controller
/// can cull offscreen instances again later in that same tick.
pub fn activate_all(game: &mut Game) {
    restore_and_register(game);
    game.player.engine_active = true;
    for entity in &mut game.world.entities {
        entity.engine_active = true;
    }
    for tile in &mut game.world.tiles {
        if !tile.object.is_empty() {
            tile.engine_active = true;
        }
    }
    update_membership(game);
}

#[cfg(test)]
mod source_activation_bbox_tests {
    use super::*;
    use crate::dispatcher::level_step;
    use crate::{Area, RulesPreset, World};

    fn activation_fixture(duplicate_metadata: bool) -> Game {
        let mut game = Game::shell(42, RulesPreset::Classic);
        game.world = World::new(80, 40, Area::Mines, 1);
        game.player.pos = Vec2::new(160.0, 120.0);
        game.world.set_tile(6, 10, "oBrick");
        game.world.set_tile(60, 10, "oRock");

        let inside_inactive = game.spawn("oBomb", Vec2::new(96.0, 80.0));
        game.world
            .entity_mut(inside_inactive)
            .unwrap()
            .engine_active = false;
        let outside_active = game.spawn("oRock", Vec2::new(720.0, 80.0));
        let outside_inactive = game.spawn("oBomb", Vec2::new(752.0, 80.0));
        game.world
            .entity_mut(outside_inactive)
            .unwrap()
            .engine_active = false;
        let inside_active = game.spawn("oCrate", Vec2::new(240.0, 80.0));
        let stash = game.spawn("oShotgun", Vec2::new(900.0, 80.0));
        let stored = game.world.entity_mut(stash).unwrap();
        stored.held = true;
        stored.data.insert("stashed".into(), 1.0);
        game.player.data.insert("stash_id".into(), stash as f64);

        let metadata = game.spawn("oTerrainMetadata", Vec2::new(104.0, 168.0));
        let overlay = game.world.entity_mut(metadata).unwrap();
        overlay
            .text
            .insert("terrain_sprite".into(), "sBrick".into());
        overlay.animation = 1.5;
        if duplicate_metadata {
            let duplicate = game.spawn("oTerrainMetadata", Vec2::new(104.0, 168.0));
            let overlay = game.world.entity_mut(duplicate).unwrap();
            overlay.text.insert("terrain_sprite".into(), "sRock".into());
            overlay.animation = 2.5;
        }

        game.world.tiles[10 * game.world.width + 60].engine_active = false;
        assert!(game.world.entity(outside_active).unwrap().engine_active);
        assert!(game.world.entity(inside_active).unwrap().engine_active);
        game
    }

    fn assert_same_activation_state(expected: &Game, actual: &Game) {
        assert_eq!(expected.state_hash(), actual.state_hash());
        assert_eq!(
            expected.dispatcher.active_order,
            actual.dispatcher.active_order
        );
        assert_eq!(
            expected.dispatcher.inactive_order,
            actual.dispatcher.inactive_order
        );
        assert_eq!(
            expected.dispatcher.resource_order,
            actual.dispatcher.resource_order
        );
        assert_eq!(
            expected.dispatcher.registration_order,
            actual.dispatcher.registration_order
        );
        let hidden_entities = |game: &Game| {
            game.dispatcher
                .hidden_entities()
                .iter()
                .map(|e| (e.id, e.object.clone(), e.pos, e.engine_active, e.alive))
                .collect::<Vec<_>>()
        };
        assert_eq!(hidden_entities(expected), hidden_entities(actual));
        let hidden_tiles = |game: &Game| {
            game.dispatcher
                .hidden_tiles()
                .iter()
                .map(|(i, tile)| {
                    (
                        *i,
                        tile.object.clone(),
                        tile.engine_active,
                        tile.creation_serial,
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(hidden_tiles(expected), hidden_tiles(actual));
    }

    #[test]
    fn level_controller_keeps_rounded_cached_bbox_touching_region_edge_active() {
        let mut game = Game::shell(42, RulesPreset::Classic);
        game.world = World::new(42, 34, Area::Mines, 1);
        game.player.pos = Vec2::new(128.0, 128.0);
        game.camera = Vec2::new(0.0, 17.0);
        let id = game.spawn("oPushBlock", Vec2::new(160.0, 352.55));
        let block = game.world.entity(id).unwrap();
        let region = Rect::new(-96.0, -79.0, 512.0, 432.0);

        assert_eq!(region.y + region.h, 353.0);
        assert_eq!(block.sprite_bounds().y, 352.55);
        assert_eq!(block.collision_mask().point_bounds().y, 353.0);
        assert!(region.intersects(block.sprite_bounds()));
        assert!(!region.intersects(block.collision_mask().point_bounds()));
        assert!(
            crate::activation::Regions::for_game(&game).entity_active(block),
            "GM8's cached bbox touches the inclusive region edge"
        );

        level_step(&mut game);

        assert!(game.world.entity(id).is_some());
        assert!(
            !game
                .dispatcher
                .hidden_entities()
                .iter()
                .any(|entity| { entity.id == id && !entity.engine_active })
        );
    }

    #[test]
    fn paired_level_region_cache_matches_two_source_calls_and_keeps_membership_order() {
        for duplicate_metadata in [false, true] {
            let mut expected = activation_fixture(duplicate_metadata);
            let mut actual = expected.clone();
            let region = Rect::new(0.0, 0.0, 320.0, 240.0);

            change_region(&mut expected, region, RegionUpdate::DeactivateOutside);
            change_region(&mut expected, region, RegionUpdate::ActivateInside);
            level_region_change(&mut actual, region);

            assert_same_activation_state(&expected, &actual);
        }
    }

    #[test]
    fn repeating_level_family_activation_preserves_partition_and_hash() {
        let mut game = activation_fixture(false);
        level_step(&mut game);
        let hash = game.state_hash();
        let active = game.dispatcher.active_order.clone();
        let inactive = game.dispatcher.inactive_order.clone();
        let hidden_entities = game
            .dispatcher
            .hidden_entities()
            .iter()
            .map(|entity| (entity.id, entity.object.clone(), entity.engine_active))
            .collect::<Vec<_>>();
        let hidden_tiles = game.dispatcher.hidden_tiles().to_vec();
        for object in [
            "oCharacter",
            "oRope",
            "oRopeThrow",
            "oRopeTop",
            "oGame",
            "oGlobals",
            "oScreen",
            "oGamepad",
            "oExplosion",
            "oGhost",
            "oFinalBoss",
            "oBoulder",
            "oOlmec",
        ] {
            activate_object(&mut game, object);
        }
        assert_eq!(game.state_hash(), hash);
        assert_eq!(game.dispatcher.active_order, active);
        assert_eq!(game.dispatcher.inactive_order, inactive);
        assert_eq!(
            game.dispatcher
                .hidden_entities()
                .iter()
                .map(|entity| (entity.id, entity.object.clone(), entity.engine_active))
                .collect::<Vec<_>>(),
            hidden_entities
        );
        assert_eq!(game.dispatcher.hidden_tiles(), hidden_tiles.as_slice());
    }
}
