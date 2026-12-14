//! Activation membership and physical storage of inactive instances.
use super::{
    Instance,
    registry::{metadata_index, rebuild_resources, sync_newborns},
};
use crate::{Entity, Game, Rect, Vec2, activation, catalog};
use rustc_hash::{FxHashMap, FxHashSet};

pub(super) fn stored_entity(game: &Game, id: u64) -> Option<&Entity> {
    game.entities_including_hidden()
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
    if let Some(index) = game.world.stored_entity_index(id) {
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
        Instance::Entity(id) => game.world.entity(id).is_some(),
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
    // Different records can satisfy liveness and activation for one ID.
    match instance {
        Instance::Entity(id) => game
            .world
            .entity(id)
            .is_some_and(|actor| actor.engine_active || is_active(game, instance)),
        _ => is_active(game, instance),
    }
}

// A retired record can precede its live replacement. Slots expire at the
// next callback or storage change.
pub(super) struct ActorSlots {
    pub(super) stored: usize,
    pub(super) live: Option<usize>,
    pub(super) any_active: bool,
}

pub(super) fn actor_slots(entities: &[Entity]) -> FxHashMap<u64, ActorSlots> {
    let mut slots = FxHashMap::with_capacity_and_hasher(entities.len(), Default::default());
    for (index, actor) in entities.iter().enumerate() {
        let entry = slots.entry(actor.id).or_insert(ActorSlots {
            stored: index,
            live: None,
            any_active: false,
        });
        if actor.alive {
            entry.live.get_or_insert(index);
        }
        entry.any_active |= actor.engine_active;
    }
    slots
}

pub(super) fn restore_hidden(game: &mut Game) {
    for (index, tile) in game.dispatcher.hidden_tiles.drain(..) {
        if let Some(slot) = game.world.tiles.get_mut(index) {
            *slot = tile;
        }
    }
    game.world
        .entities
        .append(&mut game.dispatcher.hidden_entities);
}
pub(super) fn partition(game: &mut Game) {
    game.dispatcher
        .hidden_entities
        .extend(game.world.entities.extract_if(.., |e| !e.engine_active));
    for (index, tile) in game.world.tiles.iter_mut().enumerate() {
        if !tile.engine_active && !tile.object.is_empty() {
            game.dispatcher
                .hidden_tiles
                .push((index, std::mem::take(tile)));
        }
    }
}
fn update_membership(game: &mut Game) {
    let active_entities: FxHashSet<_> = game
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
    let active = &mut game.dispatcher.active_order;
    let inactive = &mut game.dispatcher.inactive_order;
    let original_count = active.len();
    active.extend(inactive.extract_if(.., |i| active_now(*i)));
    let reactivated = active.len() > original_count;
    inactive.extend(active.extract_if(..original_count, |i| !active_now(*i)));
    if reactivated || active.len() < original_count {
        rebuild_resources(game);
    }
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
        activation::source_region_overlaps_bbox(region, bounds)
    } else {
        activation::region_contains_point(region, origin)
    }
}

struct RegionHits {
    player: bool,
    tiles: Vec<bool>,
    entities: Vec<bool>,
}

impl RegionHits {
    fn follow_partition(&mut self, entities: &[Entity]) {
        let hits_for = |active| {
            entities
                .iter()
                .zip(&self.entities)
                .filter_map(move |(e, &hit)| (e.engine_active == active).then_some(hit))
        };
        let mut ordered = Vec::with_capacity(self.entities.len());
        ordered.extend(hits_for(true));
        ordered.extend(hits_for(false));
        self.entities = ordered;
    }
}

fn classify_region(game: &Game, region: Rect) -> RegionHits {
    let player_hit = region_overlaps(
        region,
        game.player.collision_mask().point_bounds(),
        game.player.pos,
    );
    let cell = |e: &Entity| metadata_index(game, e);
    let tile_hit: Vec<_> = activation::terrain_bounds(&game.world, cell)
        .map(|(_, bounds, origin)| region_overlaps(region, bounds, origin))
        .collect();
    let entity_hit: Vec<_> = game
        .world
        .entities
        .iter()
        .map(|e| {
            cell(e)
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
    game.player.value("stash_id") as u64
}

fn apply_region_hits(game: &mut Game, hits: &RegionHits, update: RegionUpdate) {
    if let Some(active) = update.activity(hits.player) {
        game.player.engine_active = active;
    }
    for (tile, &hit) in game.world.tiles.iter_mut().zip(&hits.tiles) {
        if let Some(active) = update.activity(hit) {
            tile.engine_active = active;
        }
    }
    let stash = stashed_entity_id(game);
    for (entity, &hit) in game.world.entities.iter_mut().zip(&hits.entities) {
        if let Some(active) = update.entity_activity(entity, hit, stash) {
            entity.engine_active = active;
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
    apply_region_hits(game, &hits, update);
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
    let mut metadata_tiles = FxHashSet::default();
    let single_overlay_per_tile = game.world.entities.iter().all(|entity| {
        metadata_index(game, entity).is_none_or(|index| metadata_tiles.insert(index))
    });
    if !single_overlay_per_tile {
        change_region(game, region, deactivate);
        change_region(game, region, activate);
        return;
    }

    let mut hits = classify_region(game, region);
    apply_region_hits(game, &hits, deactivate);
    hits.follow_partition(&game.world.entities);
    update_membership(game);
    restore_and_register(game);
    apply_region_hits(game, &hits, activate);
    update_membership(game);
}
pub fn activate_region(game: &mut Game, region: Rect) {
    change_region(game, region, RegionUpdate::ActivateInside)
}

#[cfg(test)]
pub(super) fn deactivate_region_for_test(game: &mut Game, region: Rect) {
    change_region(game, region, RegionUpdate::DeactivateInside);
}

fn activate_matching(game: &mut Game, included: impl Fn(&str) -> bool) {
    restore_and_register(game);
    game.player.engine_active |= included("oPlayer1");
    for entity in &mut game.world.entities {
        entity.engine_active |= included(&entity.object);
    }
    for tile in &mut game.world.tiles {
        tile.engine_active |= !tile.object.is_empty() && included(&tile.object);
    }
    update_membership(game);
}

pub fn activate_object(game: &mut Game, object: &str) {
    activate_matching(game, |name| catalog::is_a(name, object));
}

/// Reactivate every room instance, matching GameMaker's `instance_activate_all`.
/// Pause resume calls this before the next Alarm phase; the level controller
/// can cull offscreen instances again later in that same tick.
pub fn activate_all(game: &mut Game) {
    activate_matching(game, |_| true);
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
