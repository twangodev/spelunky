//! Source resource dispatch and independent engine activation membership.
use crate::{DeathStatsSnapshot, Entity, Game, InputFrame, Rect, Tile, Vec2, catalog};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

mod automatic_collision;
mod collision_events;
mod membership;
mod phases;
mod registry;

pub use membership::{activate_all, activate_object, activate_region, is_active};
use membership::{alive, level_region_change, partition, restore_hidden, stored_entity};
pub(crate) use membership::{
    destroy_player_instance, retire_solid_terrain, stored_entity_mut, take_stored_entity,
};
#[cfg(test)]
use registry::resource;
pub use registry::{changed_instance, descendant_instances};
pub(crate) use registry::{descendant_families, live_entity_source_name, register_instances};
use registry::{remove_entity_registrations, source_name, sync_newborns};
pub(crate) fn collision_owner(this: &str, other: &str) -> Option<&'static str> {
    collision_events::owner(this, other)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Instance {
    Player,
    Entity(u64),
    Terrain(usize),
}
impl Instance {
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
            Self::Terrain(i) => Vec2::new(
                (i % game.world.width) as f64 * 16.0,
                (i / game.world.width) as f64 * 16.0,
            ),
        }
    }
    pub fn alarms_mut(self, game: &mut Game) -> Option<&mut [i32; 12]> {
        match self {
            Self::Player => Some(&mut game.player.alarms),
            Self::Entity(id) => game
                .world
                .entities
                .iter_mut()
                .find(|e| e.id == id)
                .map(|e| &mut e.alarms),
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
    known_terrain: BTreeMap<usize, (u64, String)>,
    #[serde(skip)]
    synced_revision: Option<(u64, u64, u64)>,
    // Source xprevious is unchanged while inactive, but it must not replay
    // old movement when that actor becomes visible in a fresh Draw snapshot.
    #[serde(skip)]
    interpolation_starts: BTreeMap<u64, Vec2>,
}
impl State {
    /// Conservatively include inactive storage when ruling out a family query.
    pub(crate) fn has_hidden_family(&self, family: &str) -> bool {
        self.hidden_entities
            .iter()
            .any(|entity| catalog::is_a(&entity.object, family))
            || self
                .hidden_tiles
                .iter()
                .any(|(_, tile)| catalog::is_a(&tile.object, family))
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
                        tile.data.get("source_w").copied().unwrap_or(16.0),
                        tile.data.get("source_h").copied().unwrap_or(16.0),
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
        if let Some(id) = selected {
            if let Some(tile) = entities
                .iter_mut()
                .chain(self.hidden_entities.iter_mut())
                .find(|tile| tile.id == id)
            {
                tile.alive = false;
            }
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
        for x in 0..80 {
            game.world.set_tile(x, 10, "oBrick");
        }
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
fn partitioned_inactive_names(game: &Game) -> Vec<String> {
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
    let mut names = Vec::new();
    for entity in game.dispatcher.hidden_entities() {
        if !names.iter().any(|name| name == &entity.object) {
            names.push(entity.object.clone());
        }
    }
    for (_, tile) in game.dispatcher.hidden_tiles() {
        if !tile.object.is_empty() && !names.iter().any(|name| name == &tile.object) {
            names.push(tile.object.clone());
        }
    }
    names
}

fn activate_if_deactivated(
    game: &mut Game,
    object: &str,
    inactive: &[String],
    player_inactive: bool,
) {
    if (player_inactive && catalog::is_a("oPlayer1", object))
        || inactive.iter().any(|name| catalog::is_a(name, object))
    {
        activate_object(game, object);
    }
}

fn level_step(game: &mut Game) {
    crate::progression::level_music_step(game);
    crate::camera_shake::level_step(game);
    let view = game.simulation_view_rect();
    let region = Rect::new(view.x - 96.0, view.y - 96.0, view.w + 192.0, view.h + 192.0);
    level_region_change(game, region);
    let inactive = partitioned_inactive_names(game);
    let player_inactive = !game.player.engine_active;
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
    ] {
        activate_if_deactivated(game, object, &inactive, player_inactive);
    }
    let p = game.player.pos;
    activate_region(
        game,
        Rect::new(p.x - 16.0, p.y - 16.0, p.x + 16.0, p.y + 16.0),
    );
    for (object, offset, size) in [("oBoulder", 32.0, 64.0), ("oOlmec", 16.0, 96.0)] {
        let inactive = partitioned_inactive_names(game);
        let player_inactive = !game.player.engine_active;
        activate_if_deactivated(game, object, &inactive, player_inactive);
        if let Some(p) = game
            .world
            .entities
            .iter()
            .find(|e| e.alive && catalog::is_a(&e.object, object))
            .map(|e| e.pos)
        {
            activate_region(game, Rect::new(p.x - offset, p.y - offset, size, size));
        }
    }
    crate::world_events::lighting_tick(game);
}
/// Synchronous source Create dispatch; caller overrides happen after return.
pub(crate) fn create(game: &mut Game, id: u64) {
    #[cfg(test)]
    crate::items::explosives::lifecycle_tests::observe_create(game, id);
    crate::enemies::create_instance(game, id);
    crate::items::create_instance(game, id);
    crate::world_events::create_instance(game, id);
    crate::traps::create(game, Instance::Entity(id));
    sync_newborns(game);
}
fn player_step(game: &mut Game, input: &InputFrame) {
    game.player.health = game.player.health.min(99.0);
    game.player.bombs = game.player.bombs.min(99.0);
    game.player.ropes = game.player.ropes.min(99.0);
    // oPlayer1 Step creates its independent Cape actor before the controller
    // runs. Its resource (741) follows Player (319), so the newborn receives
    // its own Step later in this same resource-ordered pass.
    if (game.player.has("Cape") || game.player.has("cape"))
        && !game
            .world
            .entities
            .iter()
            .any(|entity| entity.alive && entity.object == "oCape")
    {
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
    let mut item_input = *input;
    // Classic's Player Action code reads the controller variables sampled by
    // characterStepEvent. DUCKTOHANG and exit animations skip that controller,
    // so presses during them must not bypass the retained source values.
    let cached_key = |name: &str| game.player.data.get(name).copied().unwrap_or(0.0) >= 0.5;
    item_input.attack = cached_key("source_k_attack");
    item_input.attack_pressed = cached_key("source_k_attack_pressed");
    item_input.attack_released = cached_key("source_k_attack_released");
    item_input.cycle_pressed = cached_key("source_k_item_pressed");
    item_input.down = cached_key("source_k_down");
    item_input.up = cached_key("source_k_up");
    if container_consumed {
        item_input.attack_pressed = false;
    }
    // oPlayer1 Step448–452 explicitly clears these cached edges at nonpositive
    // life, before inventory actions and the later Ankh revival action.
    if game.player.health <= 0.0 {
        item_input.bomb_pressed = false;
        item_input.rope_pressed = false;
    }
    if !game.is_level() {
        item_input.cycle_pressed = false;
        item_input.bomb_pressed = false;
        item_input.rope_pressed = false;
    }
    if game.player.data.get("active").copied().unwrap_or(1.0) == 0.0 {
        item_input = InputFrame::default();
    }
    let player_action_aborted = crate::items::player_actions_before_pay(game, &item_input);
    if player_action_aborted {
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
            game.death_stats_snapshot = Some(DeathStatsSnapshot {
                money: game.player.money,
                kills: game.data.get("kills").copied().unwrap_or(0.0).max(0.0) as u32,
                saves: game.data.get("damsels").copied().unwrap_or(0.0).max(0.0) as u32,
            });
        }
        crate::player::enter_dead(game);
        game.state = crate::RunState::Dead;
        if first {
            game.data.insert("death_ticks".into(), 0.0);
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

enum ItemTrapPrecedence {
    ItemFirst,
    TrapFirst,
}

impl EntityHandler {
    fn for_event(object: &str, precedence: ItemTrapPrecedence) -> Self {
        if crate::enemies::handles(object) {
            return Self::Enemy;
        }
        let item = || crate::items::handles(object).then_some(Self::Item);
        let trap = || crate::traps::handles(object).then_some(Self::Trap);
        match precedence {
            ItemTrapPrecedence::ItemFirst => item().or_else(trap),
            ItemTrapPrecedence::TrapFirst => trap().or_else(item),
        }
        .unwrap_or(Self::World)
    }
}

fn normal_instance(game: &mut Game, i: Instance, input: &InputFrame) {
    match i {
        Instance::Player => player_step(game, input),
        Instance::Entity(id) => {
            let object = source_name(game, i);
            let final_boss = object == "oFinalBoss";
            let tunnel_man = object == "oTunnelMan";
            match EntityHandler::for_event(object, ItemTrapPrecedence::TrapFirst) {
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
fn bounds(game: &Game, i: Instance) -> Rect {
    match i {
        Instance::Player => game.player.sprite_bounds(),
        Instance::Entity(id) => game
            .world
            .entities
            .iter()
            .find(|e| e.id == id)
            .map_or(Rect::new(0.0, 0.0, 0.0, 0.0), |e| e.sprite_bounds()),
        Instance::Terrain(n) => game
            .world
            .tile_bounds((n % game.world.width) as i32, (n / game.world.width) as i32),
    }
}
fn advance_one(game: &mut Game, i: Instance) {
    let ended = match i {
        Instance::Player => {
            let speed = game.player.image_speed();
            let count = catalog::sprite_frame_count(&game.player.sprite);
            crate::animation::advance(&mut game.player.animation, speed, count)
        }
        Instance::Entity(id) => {
            let Some(e) = game.world.entities.iter_mut().find(|e| e.id == id) else {
                return;
            };
            let sprite = e.text.get("terrain_sprite").unwrap_or(&e.sprite);
            let frames = catalog::sprite_frame_count(sprite);
            let speed = e.image_speed();
            crate::animation::advance(&mut e.animation, speed, frames)
        }
        Instance::Terrain(_) => false,
    };
    if !ended {
        return;
    }
    match i {
        Instance::Player => {
            crate::player::animation_end(game);
        }
        Instance::Entity(id) => {
            match EntityHandler::for_event(source_name(game, i), ItemTrapPrecedence::ItemFirst) {
                EntityHandler::Enemy => crate::enemies::animation_end(game, id),
                EntityHandler::Item => crate::items::animation_end(game, id),
                EntityHandler::Trap => crate::traps::animation_end(game, i),
                EntityHandler::World => crate::world_events::animation_end(game, id),
            }
        }
        Instance::Terrain(_) => crate::traps::animation_end(game, i),
    }
}
fn sort_draw_order(game: &mut Game) {
    fn record_first_depth(
        depths: &mut HashMap<Instance, Option<f64>>,
        instance: Instance,
        resolve: impl FnOnce() -> f64,
    ) {
        if let Some(depth) = depths.get_mut(&instance) {
            depth.get_or_insert_with(resolve);
        }
    }

    // Classic sorts the global active list in place before Draw. Object event
    // arrays remain independent until an activation change rebuilds them from
    // this newly sorted global order.
    if game.dispatcher.active_order.len() < 2 {
        return;
    }
    let mut order = std::mem::take(&mut game.dispatcher.active_order);
    let default_depth = |object: &str| catalog::object(object).map_or(0.0, |o| f64::from(o.depth));
    let mut depths: HashMap<_, _> = order.iter().map(|&instance| (instance, None)).collect();
    // The first physical World entry owns the override even when it is dead.
    for entity in &game.world.entities {
        record_first_depth(&mut depths, Instance::Entity(entity.id), || {
            let override_depth = entity.data.get("depth").copied();
            override_depth.unwrap_or_else(|| default_depth(&entity.object))
        });
    }
    // Hidden entities supply catalog defaults and hidden tiles precede World tiles.
    for entity in &game.dispatcher.hidden_entities {
        record_first_depth(&mut depths, Instance::Entity(entity.id), || {
            default_depth(&entity.object)
        });
    }
    for (index, tile) in &game.dispatcher.hidden_tiles {
        record_first_depth(&mut depths, Instance::Terrain(*index), || {
            default_depth(&tile.object)
        });
    }
    for (&instance, depth) in &mut depths {
        depth.get_or_insert_with(|| match instance {
            Instance::Player => game
                .player
                .data
                .get("depth")
                .copied()
                .unwrap_or_else(|| default_depth("oPlayer1")),
            Instance::Terrain(index) => {
                let object = game.world.tiles.get(index).map_or("", |tile| &tile.object);
                default_depth(object)
            }
            Instance::Entity(_) => default_depth(""),
        });
    }
    let depth = |instance: &Instance| depths[instance].expect("resolved draw depth");
    order.sort_by(|a, b| depth(b).total_cmp(&depth(a)));
    game.dispatcher.active_order = order;
}

fn animation_end_order(game: &Game) -> Vec<Instance> {
    // Classic runs Animation End against the same manager array it sorted by
    // depth for Draw. The registration ledger is creation/activation order and
    // can differ after that in-place sort.
    game.dispatcher.active_order.clone()
}

pub fn animate_entities(game: &mut Game) {
    let live: BTreeSet<_> = game
        .world
        .entities
        .iter()
        .filter(|e| e.alive)
        .map(|e| e.id)
        .collect();
    let removed: HashSet<_> = game
        .dispatcher
        .active_order
        .iter()
        .chain(&game.dispatcher.inactive_order)
        .filter_map(|instance| match instance {
            Instance::Entity(id) if !live.contains(id) => Some(*id),
            _ => None,
        })
        .collect();
    remove_entity_registrations(game, &removed);
    sync_newborns(game);
    // Opening callers normally discard dead storage before reaching Draw, but
    // keep this boundary correct for any instance already registered as dead.
    remove_entity_registrations(game, &removed);
    sort_draw_order(game);
    for i in game.dispatcher.active_order.clone() {
        if matches!(i, Instance::Entity(_)) {
            advance_one(game, i);
        }
    }
}
fn finish_storage(game: &mut Game) {
    restore_hidden(game);
    let rank: BTreeMap<_, _> = game
        .dispatcher
        .storage_order
        .iter()
        .enumerate()
        .map(|(i, id)| (*id, i))
        .collect();
    game.world
        .entities
        .sort_by_key(|e| rank.get(&e.id).copied().unwrap_or(usize::MAX));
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
    let registered_terrain: HashSet<_> = game
        .dispatcher
        .active_order
        .iter()
        .chain(&game.dispatcher.inactive_order)
        .filter_map(|instance| match instance {
            Instance::Terrain(index) => Some(*index),
            _ => None,
        })
        .collect();
    let new_terrain: Vec<_> = game
        .world
        .tiles
        .iter()
        .enumerate()
        .filter_map(|(i, t)| {
            (!t.object.is_empty() && !registered_terrain.contains(&i)).then_some(i)
        })
        .collect();
    drop(registered_terrain);
    for i in new_terrain {
        crate::traps::create(game, Instance::Terrain(i));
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
    for i in game.dispatcher.active_order.clone() {
        match i {
            Instance::Player => game.player.previous_pos = game.player.pos,
            Instance::Entity(id) => {
                if let Some(e) = game.world.entity_mut(id) {
                    e.previous_pos = e.pos;
                    e.age = e.age.saturating_add(1);
                }
            }
            _ => {}
        }
    }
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
    for i in game.dispatcher.active_order.clone() {
        if !alive(game, i) {
            continue;
        }
        if let Instance::Entity(id) = i
            && let Some(e) = game.world.entity_mut(id)
        {
            e.pos.x += e.value("hspeed");
            e.pos.y += e.value("vspeed");
        }
    }
    game.dispatcher.phase = Phase::OutsideRoom;
    phases::visit_resources(game, |game, i| {
        let b = bounds(game, i);
        let p = i.position(game);
        let outside = if b.is_valid() {
            b.x + b.w <= 0.0
                || b.x > game.world.width as f64 * 16.0
                || b.y + b.h <= 0.0
                || b.y > game.world.height as f64 * 16.0
        } else {
            p.x < 0.0
                || p.x > game.world.width as f64 * 16.0
                || p.y < 0.0
                || p.y > game.world.height as f64 * 16.0
        };
        if outside {
            if let Instance::Entity(id) = i {
                match EntityHandler::for_event(source_name(game, i), ItemTrapPrecedence::TrapFirst)
                {
                    EntityHandler::Enemy => crate::enemies::outside_room(game, id),
                    EntityHandler::Trap => crate::traps::outside_room(game, i),
                    EntityHandler::Item => crate::items::outside_room(game, id),
                    EntityHandler::World => crate::world_events::outside_room(game, id),
                }
            }
        }
    });
    game.dispatcher.phase = Phase::AutomaticCollision;
    automatic_collision::run(game);
    game.dispatcher.phase = Phase::EndStep;
    phases::visit_resources(game, |game, i| match i {
        Instance::Player => crate::player::end_step(game),
        Instance::Entity(id) => crate::items::end_instance(game, id),
        Instance::Terrain(_) => {}
    });
    crate::enemies::finish_destroy_events(game);
    let mut destroyed = HashSet::new();
    game.world.entities.retain(|entity| {
        if !entity.alive {
            destroyed.insert(entity.id);
        }
        entity.alive
    });
    remove_entity_registrations(game, &destroyed);
    sync_newborns(game);
    sort_draw_order(game);
    game.dispatcher.phase = Phase::Draw;
    for i in game.dispatcher.active_order.clone() {
        if i == Instance::Player
            && game.player.data.get("hidden").copied().unwrap_or(0.0) == 0.0
            && game.player.data.get("visible").copied().unwrap_or(1.0) != 0.0
        {
            crate::player::draw_event(game);
        }
        if let Instance::Entity(id) = i {
            if let Some(e) = game.world.entities.iter().find(|e| e.id == id) {
                let visible = e.data.get("visible").map_or_else(
                    || catalog::object(&e.object).is_some_and(|o| o.visible),
                    |v| *v != 0.0,
                );
                if e.alive && visible {
                    crate::enemies::draw_instance(game, id);
                }
            }
        }
    }
    let message_draw_timer = crate::world_events::message_draw(game);
    game.capture_draw_view();
    // Presentation-only phase records preserve timer1's final visible frame.
    // The authoritative global already contains both callback decrements.
    if let Some(view) = game.draw_view.as_mut() {
        view.data
            .insert("source_message_begin_timer".into(), message_begin_timer);
        view.data
            .insert("source_message_draw_timer".into(), message_draw_timer);
    }
    game.dispatcher.phase = Phase::Animation;
    let room_tick = game.level_tick;
    // Draw has depth-sorted active_order in place, and Classic's Animation End
    // pass traverses that same active manager array.
    let animation_order = animation_end_order(game);
    for i in animation_order {
        if !game.dispatcher.active_order.contains(&i) {
            continue;
        }
        advance_one(game, i);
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
        for x in 0..10 {
            game.world.set_tile(x, 5, "oBlock");
        }
        game.player.pos = Vec2::new(80.0, 72.0);
        game.player.previous_pos = game.player.pos;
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

        let input = game.normalize_input_edges(&InputFrame {
            down: true,
            attack: true,
            attack_pressed: true,
            pay_pressed: true,
            ..Default::default()
        });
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
        for x in 0..game.world.width {
            game.world.set_tile(x, 10, "oBrick");
        }
        game.player.pos = Vec2::new(32.0, 152.0);
        game.player.previous_pos = game.player.pos;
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
