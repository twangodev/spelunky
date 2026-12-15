//! Source resource dispatch and independent engine activation membership.
use crate::{Entity, Game, InputFrame, Rect, RunStats, Tile, Vec2, World, activation, catalog};
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

mod automatic_collision;
mod collision_events;
mod membership;
mod phases;
mod registry;

pub(crate) use collision_events::owner as collision_owner;
pub use membership::{activate_all, activate_object, activate_region, is_active};
use membership::{alive, level_region_change, partition, restore_hidden, stored_entity};
pub(crate) use membership::{
    destroy_player_instance, retire_solid_terrain, stored_entity_mut, take_stored_entity,
};
#[cfg(test)]
use registry::resource;
pub(crate) use registry::{
    active_descendant_entities, descendant_families, first_active_descendant_position,
    live_entity_source, sync_newborns as register_instances,
};
pub use registry::{changed_instance, descendant_instances};
use registry::{remove_entity_registrations, source_name, sync_newborns};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Instance {
    Player,
    Entity(u64),
    Terrain(usize),
}
impl Instance {
    fn entity_id(self) -> Option<u64> {
        match self {
            Self::Entity(id) => Some(id),
            _ => None,
        }
    }

    pub(crate) fn live_entity(self, world: &World) -> Option<&Entity> {
        world.entity(self.entity_id()?)
    }

    pub(crate) fn live_entity_mut(self, world: &mut World) -> Option<&mut Entity> {
        world.entity_mut(self.entity_id()?)
    }

    pub fn object(self, game: &Game) -> &str {
        match self {
            Self::Player => "oPlayer1",
            Self::Entity(id) => stored_entity(game, id).map_or("", |e| &e.object),
            Self::Terrain(index) => game
                .dispatcher
                .hidden_tiles
                .iter()
                .find(|(i, _)| *i == index)
                .map(|(_, t)| t)
                .or_else(|| game.world.tiles.get(index))
                .map_or("", |t| &t.object),
        }
    }
    pub fn position(self, game: &Game) -> Vec2 {
        match self {
            Self::Player => game.player.pos,
            Self::Entity(id) => stored_entity(game, id).map_or(Vec2::default(), |e| e.pos),
            Self::Terrain(i) => game.world.tile_origin(i),
        }
    }
    pub(crate) fn destroy_solid_self(self, game: &mut Game) {
        use crate::items::explosives::{destroy_solid_self, destroy_terrain_self};
        match self {
            Self::Entity(id) => destroy_solid_self(game, id),
            Self::Terrain(index) => {
                let width = game.world.width;
                destroy_terrain_self(game, index % width, index / width)
            }
            Self::Player => return,
        };
    }

    pub fn alarms_mut(self, game: &mut Game) -> Option<&mut [i32; 12]> {
        match self {
            Self::Player => Some(&mut game.player.alarms),
            Self::Entity(id) => game.world.stored_entity_mut(id).map(|e| &mut e.alarms),
            Self::Terrain(i) => game.world.tiles.get_mut(i).map(|t| &mut t.alarms),
        }
    }
}
pub const fn unset_alarms() -> [i32; 12] {
    [-1; 12]
}

/// Report when a slot reaches zero. A later pass retires zero to -1.
pub(crate) fn advance_alarm(timer: &mut i32) -> bool {
    if *timer < 0 {
        return false;
    }
    *timer -= 1;
    *timer == 0
}

pub const fn initially_active() -> bool {
    true
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    #[default]
    Idle,
    BeginStep,
    Alarm(u8),
    Keyboard,
    NormalStep,
    BuiltinMotion,
    OutsideRoom,
    AutomaticCollision,
    EndStep,
    Draw,
    Animation,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct State {
    pub phase: Phase,
    pub active_order: Vec<Instance>,
    pub inactive_order: Vec<Instance>,
    #[serde(default)]
    pub resource_order: BTreeMap<i32, Vec<Instance>>,
    #[serde(default)]
    pub registration_order: Vec<Instance>,
    #[serde(skip)]
    hidden_entities: Vec<Entity>,
    #[serde(skip)]
    hidden_tiles: Vec<(usize, Tile)>,
    #[serde(skip)]
    storage_order: Vec<u64>,
    #[serde(skip)]
    pub running: bool,
    // Execution guards are distinct from native query-visible retirement.
    #[serde(skip)]
    pub(crate) destroying_solids: BTreeMap<(Instance, u64), u8>,
    #[serde(skip)]
    pub(crate) detached_actor_slots: Vec<(u64, usize)>,
    #[serde(default)]
    known_terrain: Arc<BTreeMap<usize, (u64, String)>>,
    #[serde(skip)]
    synced_revision: Option<(u64, u64, u64)>,
    // Source xprevious is unchanged while inactive, but it must not replay
    // old movement when that actor becomes visible in a fresh Draw snapshot.
    #[serde(skip)]
    interpolation_starts: BTreeMap<u64, Vec2>,
}

/// Each resource visit freezes its receiver order across callbacks.
#[derive(Default)]
struct ResourceSnapshot(Vec<Instance>);

impl ResourceSnapshot {
    fn capture(&mut self, game: &Game, resource: i32) -> &[Instance] {
        self.0.clear();
        if let Some(instances) = game.dispatcher.resource_order.get(&resource) {
            self.0.extend_from_slice(instances);
        }
        &self.0
    }
}

impl State {
    fn managed_instances(&self) -> impl Iterator<Item = Instance> {
        self.active_order
            .iter()
            .chain(&self.inactive_order)
            .copied()
    }

    fn hidden_objects(&self) -> impl Iterator<Item = &str> {
        let entities = self.hidden_entities.iter().map(|e| e.object.as_str());
        let tiles = self.hidden_tiles.iter().map(|(_, t)| t.object.as_str());
        entities.chain(tiles)
    }

    /// Conservatively include inactive storage when ruling out a family query.
    pub(crate) fn has_hidden_family(&self, family: &str) -> bool {
        self.hidden_objects()
            .any(|name| catalog::is_a(name, family))
    }

    #[cfg(test)]
    pub(crate) fn hide_tile_for_query_test(&mut self, index: usize, tile: Tile) {
        self.hidden_tiles.push((index, tile));
    }

    pub(crate) fn prepare_draw_interpolation(&self, entities: &mut [Entity]) {
        if self.phase != Phase::Draw {
            return;
        }
        for entity in entities {
            if let Some(&origin) = self.interpolation_starts.get(&entity.id) {
                entity.previous_pos = origin;
            }
        }
    }

    /// Frozen instances omitted from world storage by source activation.
    /// Presentation callers should read this from `Game::presentation()`;
    /// borrowing the slice does not activate, register, or advance its actors.
    pub fn hidden_entities(&self) -> &[Entity] {
        &self.hidden_entities
    }

    /// Background tiles remain queryable when their instance adapter is hidden.
    pub(crate) fn remove_decoration_at(
        &mut self,
        entities: &mut [Entity],
        depth: f64,
        point: Vec2,
    ) {
        let selected = entities
            .iter()
            .chain(self.hidden_entities.iter())
            .filter(|tile| {
                tile.alive
                    && tile.object == "oGenerationDecoration"
                    && tile.value("depth") == depth
                    && Rect::new(
                        tile.pos.x,
                        tile.pos.y,
                        tile.value_or("source_w", 16.0),
                        tile.value_or("source_h", 16.0),
                    )
                    .contains(point)
            })
            .min_by_key(|tile| {
                (
                    self.storage_order
                        .iter()
                        .position(|id| *id == tile.id)
                        .unwrap_or(usize::MAX),
                    tile.creation_serial,
                )
            })
            .map(|tile| tile.id);
        if let Some(id) = selected
            && let Some(tile) = entities
                .iter_mut()
                .chain(self.hidden_entities.iter_mut())
                .find(|tile| tile.id == id)
        {
            tile.alive = false;
        }
    }

    /// Frozen terrain omitted from world storage, paired with its grid index.
    /// Read from `Game::presentation()` alongside that same snapshot's world.
    /// The storage order and identities are preserved without filtering.
    pub fn hidden_tiles(&self) -> &[(usize, Tile)] {
        &self.hidden_tiles
    }
}
#[cfg(test)]
mod presentation_storage_tests {
    use super::*;
    use crate::{Area, PlayerState, RulesPreset, World};

    #[test]
    fn actual_step_exposes_frozen_draw_storage_without_changing_source_state() {
        let mut game = Game::shell(5, RulesPreset::Classic);
        game.world = World::new(80, 40, Area::Mines, 1);
        game.world.name = "presentation storage fixture".into();
        game.player.pos = Vec2::new(40.0, 152.0);
        game.player.state = PlayerState::Standing;
        game.player.grounded = true;
        game.world.set_tile_row(0..80, 10, "oBrick");
        let id = game.world.spawn("oBomb", Vec2::new(600.0, 152.0));
        let bomb = game.world.entity_mut(id).unwrap();
        bomb.data.insert("armed".into(), 1.0);
        bomb.alarms[0] = 5;
        bomb.alarms[1] = -1;
        bomb.age = 7;
        for _ in 0..8 {
            game.step(&InputFrame::default());
        }
        let index = 10 * game.world.width + 37;
        let state = game.state_hash();
        let rng = game.rng.clone().next_u64();
        let camera = (game.previous_camera, game.camera);
        let draw = game.presentation();
        let draw_state = draw.state_hash();
        assert_eq!(draw.dispatcher.phase, Phase::Draw);
        assert!(draw.world.entity(id).is_none());
        assert!(draw.world.tiles[index].object.is_empty());
        let frozen = draw
            .dispatcher
            .hidden_entities()
            .iter()
            .find(|e| e.id == id)
            .unwrap();
        // Source alarms/bookkeeping run once before Level deactivation, then
        // the offcamera bomb freezes. Reading an expanded view must not tick it.
        assert_eq!((frozen.alarms[0], frozen.alarms[1], frozen.age), (4, -1, 8));
        assert!(!frozen.engine_active);
        let terrain = draw
            .dispatcher
            .hidden_tiles()
            .iter()
            .find(|(i, _)| *i == index)
            .unwrap();
        assert_eq!(terrain.1.object, "oBrick");
        assert!(!terrain.1.engine_active);
        assert_eq!(game.world.entity(id).unwrap().alarms[0], frozen.alarms[0]);
        for _ in 0..100 {
            std::hint::black_box(draw.dispatcher.hidden_entities());
            std::hint::black_box(draw.dispatcher.hidden_tiles());
        }
        assert_eq!(draw.state_hash(), draw_state);
        assert_eq!(game.state_hash(), state);
        assert_eq!(game.rng.clone().next_u64(), rng);
        assert_eq!((game.previous_camera, game.camera), camera);
    }
}

fn activate_hidden<const N: usize>(game: &mut Game, families: [&str; N]) {
    debug_assert!(
        game.world
            .entities
            .iter()
            .all(|entity| entity.engine_active)
    );
    debug_assert!(
        game.world
            .tiles
            .iter()
            .all(|tile| tile.engine_active || tile.object.is_empty())
    );
    let player = (!game.player.engine_active).then_some("oPlayer1");
    let names: FxHashSet<_> = game.dispatcher.hidden_objects().chain(player).collect();
    let hidden = families.map(|family| {
        names
            .iter()
            .any(|name| catalog::is_a(name, family))
            .then_some(family)
    });
    for family in hidden.into_iter().flatten() {
        activate_object(game, family);
    }
}

fn level_step(game: &mut Game) {
    crate::progression::level_music_step(game);
    crate::camera_shake::level_step(game);
    level_region_change(game, activation::view_region(game));
    activate_hidden(game, activation::ALWAYS_ACTIVE);
    activate_region(game, activation::player_region(game.player.pos));
    for (object, area) in activation::ACTOR_REGIONS {
        activate_hidden(game, [object]);
        if let Some(region) = activation::actor_region(game, object, area) {
            activate_region(game, region);
        }
    }
    crate::world_events::lighting_tick(game);
}
/// Synchronous source Create dispatch; caller overrides happen after return.
pub(crate) fn create(game: &mut Game, id: u64) {
    #[cfg(test)]
    crate::items::explosives::lifecycle_tests::observe_create(game, id);
    run_create_callbacks(game, id);
    sync_newborns(game);
}

/// Authored rooms run this same chain without registering each receiver.
pub(crate) fn run_create_callbacks(game: &mut Game, id: u64) {
    crate::enemies::create_instance(game, id);
    crate::items::create_instance(game, id);
    crate::world_events::create_instance(game, id);
    crate::traps::create(game, Instance::Entity(id));
}

fn inventory_input(game: &Game, input: InputFrame, container_consumed: bool) -> InputFrame {
    if !game.player.controller_active() {
        return InputFrame::default();
    }
    // DUCKTOHANG and exits skip characterStepEvent. Keep its previous key samples.
    let cached = |name: &str| game.player.value(name) >= 0.5;
    let in_level = game.is_level();
    // Step448–452 suppresses supplies before the later Ankh revival.
    let supplies_disabled = !in_level || game.player.health <= 0.0;
    InputFrame {
        attack: cached("source_k_attack"),
        attack_pressed: !container_consumed && cached("source_k_attack_pressed"),
        attack_released: cached("source_k_attack_released"),
        cycle_pressed: in_level && cached("source_k_item_pressed"),
        down: cached("source_k_down"),
        up: cached("source_k_up"),
        bomb_pressed: !supplies_disabled && input.bomb_pressed,
        rope_pressed: !supplies_disabled && input.rope_pressed,
        ..input
    }
}

fn player_step(game: &mut Game, input: &InputFrame) {
    game.player.health = game.player.health.min(99.0);
    game.player.bombs = game.player.bombs.min(99.0);
    game.player.ropes = game.player.ropes.min(99.0);
    // oPlayer1 Step creates its independent Cape actor before the controller
    // runs. Its resource (741) follows Player (319), so the newborn receives
    // its own Step later in this same resource-ordered pass.
    if (game.player.has("Cape") || game.player.has("cape")) && !game.world.has_live("oCape") {
        game.spawn("oCape", game.player.pos);
    }
    crate::items::pre_player_tick(game);
    crate::world_events::sample_light_distances(game);
    crate::items::player_balance_step(game);
    crate::items::weapons::firing_tick(game);
    crate::hub::begin_title_exit(game);
    crate::player::tick_with_normalized_input(game, input);
    crate::items::player_attack_step(game, input);
    crate::economy::player_held_step(game);
    let container_consumed = crate::items::player_containers(game, input);
    // Classic resolves held-item theft and chest/crate interaction at the
    // Player's current origin before its oXStart portal branch snaps the actor
    // into the exit animation. Keep the authored hub/tutorial portal after
    // those source actions, just like the ordinary oExit branch below.
    crate::hub::player_portal_actions(game);
    // Game Over reads the physical edge independently of the consumed cached
    // action key. Containers execute before its possible room transition.
    crate::progression::player_actions(game, input);
    if matches!(
        game.state,
        crate::RunState::Transition | crate::RunState::Won
    ) {
        return;
    }
    let item_input = inventory_input(game, *input, container_consumed);
    if crate::items::player_actions_before_pay(game, &item_input) {
        // Classic's Player Step is one code action. A runtime error in the
        // pickup branch aborts the rest of that event, while the dispatcher
        // still advances later object resources in the outer engine tick.
        return;
    }
    crate::economy::player_pay_step(game, input);
    crate::items::player_step_after_pay(game, &item_input);
    crate::traps::player_health_prelude(game);
    if crate::traps::player_hurt_enabled(game) {
        crate::traps::player_crush(game);
        crate::items::player_hurt(game);
        crate::enemies::player_hurt(game);
        crate::items::explosives::player_explosion_hurt(game);
        crate::traps::player_spears(game);
        crate::traps::player_moving_hurt(game);
        crate::traps::player_spikes(game);
    }
    crate::items::player_after_hurt(game);
    crate::player::late_hurt_step(game);
    crate::progression::player_revival(game);
    let protected = game.flags.contains("hub_title") || game.flags.contains("hub_scores");
    if game.player.health < 1.0 && !protected {
        let first = game.state != crate::RunState::Dead;
        if first {
            game.player.health = 0.0;
            crate::hub::player_death_step(game);
            game.death_stats_snapshot = Some(RunStats::capture(game));
        }
        crate::player::enter_dead(game);
        game.state = crate::RunState::Dead;
        if first {
            game.set_value("death_ticks", 0.0);
            game.events.push(crate::GameEvent::Died);
            game.sound("sndDie", game.player.pos);
        }
    }
    if game.state == crate::RunState::Dead
        && (game.is_level() || matches!(game.world.name.as_str(), "rSun" | "rMoon" | "rStars"))
    {
        crate::music::stop_all(game);
    }
    crate::player::finish_step(game);
    crate::items::player_collectibles(game);
    crate::progression::player_deposits(game);
}
enum EntityHandler {
    Enemy,
    Item,
    Trap,
    World,
}

impl EntityHandler {
    fn for_object(object: &str) -> Self {
        if crate::enemies::handles(object) {
            Self::Enemy
        } else if crate::traps::handles(object) {
            Self::Trap
        } else if crate::items::handles(object) {
            Self::Item
        } else {
            Self::World
        }
    }
}

fn normal_instance(game: &mut Game, i: Instance, input: &InputFrame) {
    match i {
        Instance::Player => player_step(game, input),
        Instance::Entity(id) => {
            let object = source_name(game, i);
            let final_boss = object == "oFinalBoss";
            let tunnel_man = object == "oTunnelMan";
            match EntityHandler::for_object(object) {
                EntityHandler::Enemy => crate::enemies::step_instance(game, id),
                EntityHandler::Trap => crate::traps::step_instance(game, i),
                EntityHandler::Item => crate::items::step_instance(game, id),
                EntityHandler::World if crate::world_events::handles(object) => {
                    crate::world_events::step_instance(game, id);
                }
                EntityHandler::World => {}
            }
            if final_boss {
                crate::progression::final_boss_step(game, Some(id));
            }
            if tunnel_man {
                crate::progression::tunnel_step(game, input);
            }
        }
        Instance::Terrain(_) => {
            if crate::traps::handles(i.object(game)) {
                crate::traps::step_instance(game, i);
            }
        }
    }
}
fn outside_room(game: &mut Game, instance: Instance) {
    let Instance::Entity(id) = instance else {
        return;
    };
    let Some(entity) = game.world.stored_entity(id) else {
        return;
    };
    let width = game.world.width as f64 * crate::TILE_SIZE;
    let height = game.world.height as f64 * crate::TILE_SIZE;
    let bounds = entity.sprite_bounds();
    let outside = if bounds.is_valid() {
        bounds.x + bounds.w <= 0.0
            || bounds.x > width
            || bounds.y + bounds.h <= 0.0
            || bounds.y > height
    } else {
        let Vec2 { x, y } = entity.pos;
        x < 0.0 || x > width || y < 0.0 || y > height
    };
    if outside && membership::can_receive_events(game, instance) {
        match EntityHandler::for_object(source_name(game, instance)) {
            EntityHandler::Enemy => crate::enemies::outside_room(game, id),
            EntityHandler::Trap => crate::traps::outside_room(game, instance),
            EntityHandler::Item => crate::items::outside_room(game, id),
            EntityHandler::World => crate::world_events::outside_room(game, id),
        }
    }
}

fn advance_one(game: &mut Game, i: Instance) {
    match i {
        Instance::Player => {
            let speed = game.player.image_speed();
            let count = catalog::sprite_frame_count(&game.player.sprite);
            if crate::animation::advance(&mut game.player.animation, speed, count) {
                crate::player::animation_end(game);
            }
        }
        Instance::Entity(id) => {
            let Some(e) = game.world.stored_entity_mut(id) else {
                return;
            };
            let sprite = e.text.get("terrain_sprite").unwrap_or(&e.sprite);
            let frames = catalog::sprite_frame_count(sprite);
            let speed = e.image_speed();
            if !crate::animation::advance(&mut e.animation, speed, frames) {
                return;
            }
            match EntityHandler::for_object(source_name(game, i)) {
                EntityHandler::Enemy => crate::enemies::animation_end(game, id),
                EntityHandler::Item => crate::items::animation_end(game, id),
                EntityHandler::Trap => crate::traps::animation_end(game, i),
                EntityHandler::World => crate::world_events::animation_end(game, id),
            }
        }
        Instance::Terrain(_) => {}
    }
}
struct DrawOrder {
    actors: FxHashMap<u64, membership::ActorSlots>,
    by_depth: Vec<(Instance, f64)>,
}
fn sort_draw_order(game: &mut Game) -> DrawOrder {
    // Classic sorts the global active list in place before Draw. Object event
    // arrays remain independent until an activation change rebuilds them from
    // this newly sorted global order.
    let entities = &game.world.entities;
    let actors = membership::actor_slots(entities);
    let terrain = registry::terrain_names(&game.world, &game.dispatcher.hidden_tiles);
    let default = |object: &str| catalog::object(object).map_or(0.0, |o| f64::from(o.depth));
    let depth = |instance| {
        let (object, data) = match instance {
            Instance::Player => ("oPlayer1", &game.player.data),
            Instance::Terrain(index) => return default(terrain(index)),
            Instance::Entity(id) => {
                let Some(slot) = actors.get(&id) else {
                    return default(instance.object(game));
                };
                let actor = &entities[slot.stored];
                (actor.object.as_str(), &actor.data)
            }
        };
        data.get("depth")
            .copied()
            .unwrap_or_else(|| default(object))
    };
    let mut by_depth: Vec<_> = game
        .dispatcher
        .active_order
        .iter()
        .map(|&instance| (instance, depth(instance)))
        .collect();
    by_depth.sort_by(|(_, a), (_, b)| b.total_cmp(a));
    for (slot, &(instance, _)) in game.dispatcher.active_order.iter_mut().zip(&by_depth) {
        *slot = instance;
    }
    DrawOrder { actors, by_depth }
}

pub fn animate_entities(game: &mut Game) {
    let mut removed: FxHashSet<_> = game
        .dispatcher
        .managed_instances()
        .filter_map(Instance::entity_id)
        .collect();
    for entity in game.world.entities.iter().filter(|e| e.alive) {
        removed.remove(&entity.id);
    }
    remove_entity_registrations(game, &removed);
    sync_newborns(game);
    // Opening callers normally discard dead storage before reaching Draw, but
    // keep this boundary correct for any instance already registered as dead.
    remove_entity_registrations(game, &removed);
    for (i, _) in sort_draw_order(game).by_depth {
        if matches!(i, Instance::Entity(_)) {
            advance_one(game, i);
        }
    }
}
fn visit_active_actors(game: &mut Game, mut visit: impl FnMut(&mut Entity)) {
    let slots = membership::actor_slots(&game.world.entities);
    for instance in &game.dispatcher.active_order {
        if let Instance::Entity(id) = instance
            && let Some(index) = slots.get(id).and_then(|actor| actor.live)
        {
            visit(&mut game.world.entities[index]);
        }
    }
}

fn finish_storage(game: &mut Game) {
    restore_hidden(game);
    activation::restore_entity_order(&mut game.world.entities, &game.dispatcher.storage_order);
    game.dispatcher.running = false;
    game.dispatcher.phase = Phase::Idle;
}
/// The room's source phases. Storage order remains independent of engine lists.
pub(crate) fn step(game: &mut Game, input: &InputFrame) {
    crate::world_events::prepare_tick(game);
    crate::progression::initialize_level(game);
    if game.level_tick == 0 {
        crate::traps::initialize_level(game);
    }
    // Membership is read-only while this grid-ordered birth list is collected.
    // Use exact terrain identities; no index survives Create callbacks below.
    for instance in registry::unregistered_terrain(game) {
        crate::traps::create(game, instance);
    }
    // Generation/import uses World::spawn for fixed Create defaults. Complete
    // context-dependent Create before the first alarm pass, retaining explicit
    // producer overrides through each family's idempotent Create markers.
    let mut raw_creates: Vec<_> = game
        .world
        .entities
        .iter()
        .filter(|e| {
            (crate::traps::handles(&e.object) && e.value("traps_create_initialized") == 0.0)
                || (crate::enemies::handles(&e.object) && e.value("enemy_context_created") == 0.0)
        })
        .map(|e| (e.creation_serial, e.id))
        .collect();
    raw_creates.sort_by_key(|&(serial, _)| serial);
    for (_, id) in raw_creates {
        crate::enemies::create_instance(game, id);
        crate::traps::create(game, Instance::Entity(id));
    }
    sync_newborns(game);
    game.dispatcher.interpolation_starts = game
        .world
        .entities
        .iter()
        .filter(|entity| !entity.engine_active && entity.previous_pos != entity.pos)
        .map(|entity| (entity.id, entity.pos))
        .collect();
    game.dispatcher.storage_order = game.world.entities.iter().map(|e| e.id).collect();
    game.dispatcher.running = true;
    partition(game);
    if game.dispatcher.active_order.contains(&Instance::Player) {
        game.player.previous_pos = game.player.pos;
    }
    visit_active_actors(game, |actor| {
        actor.previous_pos = actor.pos;
        actor.age = actor.age.saturating_add(1);
    });
    game.previous_camera = game.camera;
    game.tick += 1;
    game.level_tick += 1;
    game.dispatcher.phase = Phase::BeginStep;
    let message_begin_timer = crate::world_events::begin_step(game);
    phases::alarms(game);
    game.dispatcher.phase = Phase::Keyboard;
    if input.music_pressed {
        crate::music::key_pressed(game);
    }
    if phases::normal_step(game, input).is_break() {
        finish_storage(game);
        return;
    }
    crate::hub::tick(game, input);
    crate::ending::live_exit_step(game);
    game.dispatcher.phase = Phase::BuiltinMotion;
    sync_newborns(game);
    visit_active_actors(game, |actor| {
        actor.pos.x += actor.value("hspeed");
        actor.pos.y += actor.value("vspeed");
    });
    game.dispatcher.phase = Phase::OutsideRoom;
    phases::visit_resources(game, outside_room);
    game.dispatcher.phase = Phase::AutomaticCollision;
    automatic_collision::run(game);
    game.dispatcher.phase = Phase::EndStep;
    let end_step_items = game.world.snapshot_entity_ids(crate::items::has_end_step);
    phases::visit_resources(game, |game, i| match i {
        Instance::Player if game.player.engine_active => crate::player::end_step(game),
        Instance::Entity(id) if end_step_items.contains(&id) && is_active(game, i) => {
            crate::items::end_instance(game, id)
        }
        _ => {}
    });
    crate::enemies::finish_destroy_events(game);
    let destroyed = game
        .world
        .entities
        .extract_if(.., |e| !e.alive)
        .map(|e| e.id)
        .collect();
    remove_entity_registrations(game, &destroyed);
    sync_newborns(game);
    let order = sort_draw_order(game);
    game.dispatcher.phase = Phase::Draw;
    for &i in &game.dispatcher.active_order {
        if i == Instance::Player && game.player.is_visible() {
            crate::player::draw_event(&mut game.player);
        }
        if let Instance::Entity(id) = i
            && let Some(slot) = order.actors.get(&id)
            && let entity = &mut game.world.entities[slot.stored]
            && entity.alive
            && entity.is_visible()
        {
            crate::items::draw_price_marker(entity, &mut game.render_history, game.tick);
            crate::enemies::draw_instance(entity);
        }
    }
    let message_draw_timer = crate::world_events::message_draw(game);
    game.capture_draw_view();
    // Presentation-only phase records preserve timer1's final visible frame.
    // The authoritative global already contains both callback decrements.
    if let Some(view) = game.draw_view.as_mut() {
        view.set_value("source_message_begin_timer", message_begin_timer);
        view.set_value("source_message_draw_timer", message_draw_timer);
    }
    game.dispatcher.phase = Phase::Animation;
    let room_tick = game.level_tick;
    // A callback can remove later receivers from the depth-sorted draw order.
    for (index, (instance, _)) in order.by_depth.into_iter().enumerate() {
        let active = &game.dispatcher.active_order;
        if matches!(instance, Instance::Terrain(_))
            || (active.get(index) != Some(&instance) && !active.contains(&instance))
        {
            continue;
        }
        advance_one(game, instance);
        if game.level_tick != room_tick {
            break;
        }
    }
    if game.level_tick == room_tick {
        finish_storage(game);
    } else {
        game.dispatcher = Default::default();
        game.draw_view = None;
    }
}

#[test]
fn item_and_trap_event_handlers_are_disjoint() {
    for object in catalog::object_names() {
        assert!(
            !(crate::items::handles(object) && crate::traps::handles(object)),
            "{object} needs phase-specific event routing"
        );
    }
}

#[cfg(test)]
mod skeleton_player_create_tests;

#[cfg(test)]
mod pause_resume_activation_tests {
    use super::*;
    use crate::{Area, PlayerState, RulesPreset, World};

    #[test]
    fn resumed_offscreen_spider_runs_its_due_alarm_before_level_reculls_it() {
        let mut game = Game::shell(42, RulesPreset::Classic);
        game.world = World::new(80, 34, Area::Mines, 1);
        game.world.name = "rLevel".into();
        game.player.pos = Vec2::new(200.0, 120.0);
        game.player.state = PlayerState::Standing;
        game.camera = Vec2::default();
        game.set_simulation_view_extent(320.0, 240.0).unwrap();

        let spider = game.spawn("oSpider", Vec2::new(1000.0, 120.0));
        let entity = game.world.entity_mut(spider).unwrap();
        entity.state = 2;
        entity.alarms[0] = 1;

        // The level controller culls the distant actor after its Alarm phase.
        // The due alarm is one frame away, as if the player paused after that
        // tick's Alarm phase and Level controller cull.
        level_step(&mut game);
        let frozen = game
            .dispatcher
            .hidden_entities()
            .iter()
            .find(|entity| entity.id == spider)
            .expect("offscreen spider should be stored as inactive");
        assert!(!frozen.engine_active);
        assert_eq!(frozen.alarms[0], 1);

        activate_all(&mut game);
        assert!(is_active(&game, Instance::Entity(spider)));

        game.step(&InputFrame::default());

        // Spider Alarm 0 sets state 1 before its ordinary Step, then the
        // later level resource deactivates it again because it is still far.
        let resumed = game
            .world
            .entity(spider)
            .or_else(|| {
                game.dispatcher
                    .hidden_entities()
                    .iter()
                    .find(|entity| entity.id == spider)
            })
            .expect("spider remains present after the resumed tick");
        assert_eq!(resumed.state, 1);
        assert_eq!(resumed.alarms[0], 0);
        assert!(!resumed.engine_active);
    }
}

#[cfg(test)]
mod destroyed_resource_order_tests {
    use super::*;
    use crate::{Area, RulesPreset, World};

    fn depth_sorted_scarabs() -> (Game, u64, u64, u64, i32) {
        let mut game = Game::shell(31, RulesPreset::Classic);
        game.world = World::new(42, 34, Area::Mines, 1);
        game.player.pos = Vec2::new(320.0, 240.0);
        let first = game.spawn("oScarab", Vec2::new(352.0, 240.0));
        let second = game.spawn("oScarab", Vec2::new(384.0, 240.0));
        let unrelated = game.spawn("oBackdrop", Vec2::new(416.0, 240.0));
        game.world
            .entity_mut(first)
            .unwrap()
            .data
            .insert("depth".into(), 10.0);
        game.world
            .entity_mut(second)
            .unwrap()
            .data
            .insert("depth".into(), 100.0);
        let resource = resource(&game, Instance::Entity(first));

        game.step(&InputFrame::default());
        assert_eq!(
            game.dispatcher.resource_order[&resource],
            vec![Instance::Entity(first), Instance::Entity(second)],
            "depth sorting must not reorder the source oScarab resource list"
        );
        (game, first, second, unrelated, resource)
    }

    fn assert_scarab_order(game: &Game, first: u64, second: u64, resource: i32) {
        assert_eq!(
            game.dispatcher.resource_order[&resource],
            vec![Instance::Entity(first), Instance::Entity(second)]
        );
    }

    #[test]
    fn unrelated_destroy_prunes_only_that_identity_from_resource_events() {
        let (mut game, first, second, unrelated, resource) = depth_sorted_scarabs();
        game.world.entity_mut(unrelated).unwrap().alive = false;

        game.step(&InputFrame::default());

        assert_scarab_order(&game, first, second, resource);
    }

    #[test]
    fn animation_cleanup_prunes_dead_identity_without_rebuilding_resource_order() {
        let (mut game, first, second, unrelated, resource) = depth_sorted_scarabs();
        game.world.entities.retain(|entity| entity.id != unrelated);

        animate_entities(&mut game);

        assert_scarab_order(&game, first, second, resource);
    }
}

#[cfg(test)]
mod animation_end_order_tests {
    use super::*;
    use crate::{Area, RulesPreset, World};

    #[test]
    fn animation_end_callbacks_spawn_in_the_source_depth_sorted_order() {
        let mut game = Game::shell(38, RulesPreset::Classic);
        game.world = World::new(42, 34, Area::Mines, 1);
        game.world.name = "rLevel".into();
        game.state = crate::RunState::Playing;
        game.player.pos = Vec2::new(160.0, 160.0);

        // Register the Web Ball first, but give the Fake Bones the higher
        // depth so Classic's in-place active-list sort visits it first.
        let web_ball = game.spawn("oWebBall", Vec2::new(96.0, 160.0));
        let fake_bones = game.spawn("oFakeBones", Vec2::new(80.0, 160.0));
        for (id, sprite, depth) in [
            (web_ball, "sWebCreate", 0.0),
            (fake_bones, "sSkeletonCreateL", 100.0),
        ] {
            let entity = game.world.entity_mut(id).unwrap();
            entity.set_sprite(sprite);
            entity.animation = crate::catalog::sprite_frame_count(sprite) as f64 - 1.0;
            entity.set_image_speed(1.0);
            entity.data.insert("depth".into(), depth);
        }
        game.world
            .entity_mut(web_ball)
            .unwrap()
            .data
            .insert("life".into(), 100.0);

        game.step(&crate::InputFrame::default());

        let spawned_after_callbacks: Vec<_> = game
            .world
            .entities
            .iter()
            .filter(|entity| matches!(entity.object.as_str(), "oSkeleton" | "oWeb"))
            .map(|entity| (entity.creation_serial, entity.object.as_str()))
            .collect();
        assert_eq!(
            spawned_after_callbacks
                .iter()
                .map(|(_, object)| *object)
                .collect::<Vec<_>>(),
            ["oSkeleton", "oWeb"]
        );
        assert!(spawned_after_callbacks[0].0 < spawned_after_callbacks[1].0);
    }
}

#[cfg(test)]
mod source_action_abort_dispatch_tests {
    use super::*;
    use crate::{Area, PlayerState, RulesPreset, World};

    #[test]
    fn temple_idol_missing_door_aborts_the_remaining_player_step_event() {
        let mut game = Game::shell(41, RulesPreset::Classic);
        game.world = World::new(42, 34, Area::Temple, 1);
        game.world.name = "rLevel".into();
        game.world.set_tile_row(0..10, 5, "oBlock");
        game.player.place_at(Vec2::new(80.0, 72.0));
        game.player.state = PlayerState::Ducking;
        game.player.set_sprite("sDuckLeft");
        game.player.grounded = true;
        game.player.money = 5000;
        let ceiling = game.spawn("oCeilingTrap", Vec2::new(96.0, 64.0));
        let keeper = game.spawn("oShopkeeper", game.player.pos);
        game.world
            .entity_mut(keeper)
            .unwrap()
            .text
            .insert("style".into(), "Craps".into());
        let idol = game.spawn("oGoldIdol", game.player.pos);
        let nugget = game.spawn("oGoldNugget", game.player.pos);

        let input = game.normalize_input_edges(&frame!(down, attack, attack_pressed, pay_pressed));
        player_step(&mut game, &input);

        assert_eq!(game.player.held, Some(idol));
        assert_eq!(game.world.entity(idol).unwrap().value("trigger"), 1.0);
        assert_eq!(game.data["idols_grabbed"], 1.0);
        assert_eq!(game.world.entity(ceiling).unwrap().state, 1);
        assert_eq!(game.world.entity(ceiling).unwrap().vel.y, 0.5);
        assert_eq!(game.data["shake"], 20.0);
        assert_eq!(game.data["source_runtime_errors"], 1.0);
        assert_eq!(
            game.player.money, 5000,
            "the same Action's pay tail is skipped"
        );
        assert_eq!(game.player.data.get("bet").copied().unwrap_or(0.0), 0.0);
        assert!(
            game.world.entity(nugget).is_some(),
            "the later Player Step collectible action is skipped"
        );
        assert_eq!(game.data.get("nuggets").copied().unwrap_or(0.0), 0.0);
    }
}

#[cfg(test)]
mod source_price_marker_draw_tests {
    use super::*;
    use crate::{Area, Game, RulesPreset, Vec2, World};

    fn priced_game() -> (Game, u64) {
        let mut game = Game::shell(1, RulesPreset::Classic);
        game.world = World::new(40, 20, Area::Mines, 1);
        game.world.name = "rLevel".into();
        game.world.set_tile_row(0..game.world.width, 10, "oBrick");
        game.player.place_at(Vec2::new(32.0, 152.0));
        game.spawn("oShopkeeper", Vec2::new(280.0, 144.0));
        let id = game.spawn("oBombBag", Vec2::new(120.0, 144.0));
        game.world
            .entity_mut(id)
            .unwrap()
            .data
            .insert("cost".into(), 5000.0);
        (game, id)
    }

    #[test]
    fn paid_item_source_draw_samples_before_advancing_once_per_fixed_tick() {
        let (mut game, id) = priced_game();
        let key = {
            let item = game.world.entity(id).unwrap();
            (item.id, item.creation_serial)
        };

        for tick in 1..=30 {
            game.step(&InputFrame::default());
            let item = game
                .world
                .entity(id)
                .expect("shop stock remains in the room");
            assert_eq!(game.tick, tick);
            assert_eq!(item.value("cost"), 5000.0);
            assert_eq!(item.value("cimg"), (tick % 10) as f64);
            assert_eq!(
                game.presentation().render_history.price_marker_frames[&key],
                ((tick - 1) % 10) as f64,
                "Draw displays cimg before incrementing it"
            );
            assert_eq!(
                game.presentation().render_history.price_marker_tick,
                Some(tick)
            );
        }
    }

    #[test]
    fn newly_created_paid_item_draws_frame_zero_in_its_first_source_draw() {
        let (mut game, _) = priced_game();
        game.step(&InputFrame::default());
        let id = game.spawn("oBombBag", Vec2::new(152.0, 144.0));
        game.world
            .entity_mut(id)
            .unwrap()
            .data
            .insert("cost".into(), 5000.0);
        let key = {
            let item = game.world.entity(id).unwrap();
            (item.id, item.creation_serial)
        };
        assert_eq!(game.world.entity(id).unwrap().value("cimg"), 0.0);

        game.step(&InputFrame::default());

        assert_eq!(game.world.entity(id).unwrap().value("cimg"), 1.0);
        assert_eq!(
            game.presentation().render_history.price_marker_frames[&key],
            0.0,
            "a newborn paid item starts at Create's cimg=0"
        );
        assert_eq!(
            game.presentation().render_history.price_marker_tick,
            Some(2)
        );
    }
}
