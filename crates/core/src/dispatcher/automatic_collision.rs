//! Source collision pair traversal and directional event dispatch.
use super::{
    Instance, alive, collision_events, is_active,
    registry::{source_object, sync_newborns},
};
use crate::{Entity, Game, catalog};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CachedEntityIndex {
    Unique(usize),
    Duplicate,
    Missing,
}

/// An automatic-collision-local acceleration for identity lookups.
///
/// The cache stores vector indices rather than references, so callbacks may
/// mutate or append entities without invalidating a borrowed pointer. Every
/// hit validates the current ID at that index. Structural changes which can
/// be recognized cheaply are reconciled before lookup; otherwise a stale hit
/// falls back to the same ordered linear search used by the uncached path.
#[derive(Default)]
struct CollisionEntityIndex {
    by_id: HashMap<u64, usize>,
    duplicate_ids: HashSet<u64>,
    entity_len: usize,
    next_id: u64,
}

impl CollisionEntityIndex {
    fn new(world: &crate::World) -> Self {
        let mut cache = Self::default();
        cache.rebuild(world);
        cache
    }

    fn rebuild(&mut self, world: &crate::World) {
        self.by_id.clear();
        self.duplicate_ids.clear();
        for (index, entity) in world.entities.iter().enumerate() {
            self.register(index, entity.id);
        }
        self.entity_len = world.entities.len();
        self.next_id = world.next_id;
    }

    fn register(&mut self, index: usize, id: u64) {
        if self.duplicate_ids.contains(&id) {
            return;
        }
        if self.by_id.remove(&id).is_some() {
            self.duplicate_ids.insert(id);
        } else {
            self.by_id.insert(id, index);
        }
    }

    fn synchronize(&mut self, world: &crate::World) {
        let Some(appended) = world.entities.len().checked_sub(self.entity_len) else {
            self.rebuild(world);
            return;
        };
        let Some(spawned) = world.next_id.checked_sub(self.next_id) else {
            self.rebuild(world);
            return;
        };

        // Spawns append one entity and advance next_id once. A mismatch can
        // mean removals/reordering around births, so rebuild before using any
        // cached slot. Direct appenders with unchanged next_id are reconciled
        // from the new suffix below.
        if world.next_id != self.next_id && usize::try_from(spawned).ok() != Some(appended) {
            self.rebuild(world);
            return;
        }

        for (index, entity) in world.entities.iter().enumerate().skip(self.entity_len) {
            self.register(index, entity.id);
        }
        self.entity_len = world.entities.len();
        self.next_id = world.next_id;
    }

    fn locate(&mut self, world: &crate::World, id: u64) -> CachedEntityIndex {
        self.synchronize(world);
        if self.duplicate_ids.contains(&id) {
            return CachedEntityIndex::Duplicate;
        }
        if let Some(index) = self.by_id.get(&id).copied()
            && world
                .entities
                .get(index)
                .is_some_and(|entity| entity.id == id)
        {
            return CachedEntityIndex::Unique(index);
        }

        // A remove, sort, or other in-place edit can leave a stale index even
        // when vector length and next_id are unchanged. Recover using the
        // original first-match order and detect duplicates on this slow path.
        let mut found = None;
        for (index, entity) in world.entities.iter().enumerate() {
            if entity.id != id {
                continue;
            }
            if found.is_some() {
                self.by_id.remove(&id);
                self.duplicate_ids.insert(id);
                return CachedEntityIndex::Duplicate;
            }
            found = Some(index);
        }
        match found {
            Some(index) => {
                self.by_id.insert(id, index);
                CachedEntityIndex::Unique(index)
            }
            None => {
                self.by_id.remove(&id);
                CachedEntityIndex::Missing
            }
        }
    }
}

fn alive_cached(game: &Game, cache: &mut CollisionEntityIndex, instance: Instance) -> bool {
    match instance {
        Instance::Entity(id) => match cache.locate(&game.world, id) {
            CachedEntityIndex::Unique(index) => game.world.entities[index].alive,
            CachedEntityIndex::Duplicate => alive(game, Instance::Entity(id)),
            CachedEntityIndex::Missing => false,
        },
        _ => alive(game, instance),
    }
}

fn active_cached(game: &Game, cache: &mut CollisionEntityIndex, instance: Instance) -> bool {
    match instance {
        Instance::Entity(id) => match cache.locate(&game.world, id) {
            CachedEntityIndex::Unique(index) => game.world.entities[index].engine_active,
            CachedEntityIndex::Duplicate => is_active(game, Instance::Entity(id)),
            CachedEntityIndex::Missing => false,
        },
        _ => is_active(game, instance),
    }
}

#[cfg(test)]
fn intersects(game: &Game, a: Instance, b: Instance) -> bool {
    match (a, b) {
        (Instance::Entity(x), Instance::Entity(y)) => game
            .world
            .entities
            .iter()
            .find(|e| e.id == x)
            .zip(game.world.entities.iter().find(|e| e.id == y))
            .is_some_and(|(a, b)| a.event_intersects(b)),
        (Instance::Player, Instance::Entity(id)) | (Instance::Entity(id), Instance::Player) => game
            .world
            .entities
            .iter()
            .find(|e| e.id == id)
            .is_some_and(|e| {
                game.player
                    .collision_mask()
                    .intersects_mask(&e.collision_mask())
            }),
        (Instance::Terrain(n), other) | (other, Instance::Terrain(n)) => {
            let mask = game
                .world
                .tile_collision_mask((n % game.world.width) as i32, (n / game.world.width) as i32);
            match other {
                Instance::Player => mask.intersects_mask(&game.player.collision_mask()),
                Instance::Entity(id) => game
                    .world
                    .entities
                    .iter()
                    .find(|e| e.id == id)
                    .is_some_and(|e| mask.intersects_mask(&e.collision_mask())),
                Instance::Terrain(m) => mask.intersects_mask(&game.world.tile_collision_mask(
                    (m % game.world.width) as i32,
                    (m / game.world.width) as i32,
                )),
            }
        }
        _ => false,
    }
}
fn cached_entity<'a>(
    world: &'a crate::World,
    lookup: CachedEntityIndex,
    id: u64,
) -> Option<&'a Entity> {
    match lookup {
        CachedEntityIndex::Unique(index) => {
            world.entities.get(index).filter(|entity| entity.id == id)
        }
        CachedEntityIndex::Duplicate => world.entities.iter().find(|entity| entity.id == id),
        CachedEntityIndex::Missing => None,
    }
}
fn intersects_cached(
    game: &Game,
    a: Instance,
    b: Instance,
    cache: &mut CollisionEntityIndex,
) -> bool {
    match (a, b) {
        (Instance::Entity(x), Instance::Entity(y)) => {
            let x_lookup = cache.locate(&game.world, x);
            let y_lookup = cache.locate(&game.world, y);
            cached_entity(&game.world, x_lookup, x)
                .zip(cached_entity(&game.world, y_lookup, y))
                .is_some_and(|(left, right)| left.event_intersects(right))
        }
        (Instance::Player, Instance::Entity(id)) | (Instance::Entity(id), Instance::Player) => {
            let lookup = cache.locate(&game.world, id);
            cached_entity(&game.world, lookup, id).is_some_and(|entity| {
                game.player
                    .collision_mask()
                    .intersects_mask(&entity.collision_mask())
            })
        }
        (Instance::Terrain(index), other) | (other, Instance::Terrain(index)) => {
            let mask = game.world.tile_collision_mask(
                (index % game.world.width) as i32,
                (index / game.world.width) as i32,
            );
            match other {
                Instance::Player => mask.intersects_mask(&game.player.collision_mask()),
                Instance::Entity(id) => {
                    let lookup = cache.locate(&game.world, id);
                    cached_entity(&game.world, lookup, id)
                        .is_some_and(|entity| mask.intersects_mask(&entity.collision_mask()))
                }
                Instance::Terrain(other_index) => {
                    mask.intersects_mask(&game.world.tile_collision_mask(
                        (other_index % game.world.width) as i32,
                        (other_index / game.world.width) as i32,
                    ))
                }
            }
        }
        _ => false,
    }
}
fn collision_resolved(
    game: &mut Game,
    this: Instance,
    other: Instance,
    this_object: &str,
    other_object: &str,
) {
    // Resolve inherited handler existence before invoking the family adapter.
    if !collision_events::has_event(this_object, other_object) {
        return;
    }
    match this {
        Instance::Player => crate::player::collision(game, other),
        Instance::Terrain(_) => crate::traps::collision(game, this, other),
        Instance::Entity(id) => {
            if this_object == "oGoldDoor" && catalog::is_a(other.object(game), "oSceptre") {
                crate::progression::gold_door_collision(game, id, other);
                return;
            }
            if crate::enemies::handles(this_object) {
                crate::enemies::collision(game, id, other);
            } else if crate::items::handles(this_object) {
                crate::items::collision(game, id, other);
            } else if crate::traps::handles(this_object) {
                crate::traps::collision(game, this, other);
            } else {
                crate::world_events::collision(game, id, other);
            }
        }
    }
}
fn automatic_collision_pair(
    game: &mut Game,
    a: Instance,
    b: Instance,
    entity_indices: &mut CollisionEntityIndex,
) {
    let a_object = source_object(game, a);
    let b_object = source_object(game, b);
    if !collision_events::has_event(&a_object, &b_object)
        && !collision_events::has_event(&b_object, &a_object)
    {
        return;
    }
    let solid_before_events = source_solid_with_object(game, a, &a_object, entity_indices)
        || source_solid_with_object(game, b, &b_object, entity_indices);
    if solid_before_events {
        // The source collision manager rewinds both participants before it
        // dispatches either directional event when either member is solid.
        restore_previous(game, a);
        restore_previous(game, b);
    }

    // Some source classes are derived from the instance's current position
    // (notably oTerrainMetadata over a tree or lava tile). Reuse the original
    // names only when there was no rewind; after a rewind, Classic resolves
    // the directional event against the restored positions.
    let (a_before_first, b_before_first) = if solid_before_events {
        (source_object(game, a), source_object(game, b))
    } else {
        (a_object, b_object)
    };

    // Both callbacks run in pair order against the same rewound positions.
    // The second callback observes any changes made by the first, including
    // synchronous destroy-event effects.
    collision_resolved(game, a, b, &a_before_first, &b_before_first);
    let b_after_first = source_object(game, b);
    let a_after_first = source_object(game, a);
    collision_resolved(game, b, a, &b_after_first, &a_after_first);

    // Classic re-reads solidity after both callbacks. Its built-in response
    // advances each surviving participant by its current hspeed/vspeed, then
    // restores both previous positions if the solid pair still overlaps.
    let a_after_events = source_object(game, a);
    let solid_after_events = source_solid_with_object(game, a, &a_after_events, entity_indices)
        || {
            let b_after_events = source_object(game, b);
            source_solid_with_object(game, b, &b_after_events, entity_indices)
        };
    if solid_after_events {
        replay_motion(game, a);
        replay_motion(game, b);
        if alive_cached(game, entity_indices, a)
            && alive_cached(game, entity_indices, b)
            && intersects_cached(game, a, b, entity_indices)
        {
            restore_previous(game, a);
            restore_previous(game, b);
        }
    }
}
#[cfg(test)]
fn source_solid(game: &Game, i: Instance) -> bool {
    let object = source_object(game, i);
    let gm_solid = match i {
        Instance::Player => game.player.data.get("gm_solid").copied(),
        Instance::Entity(id) => game
            .world
            .entities
            .iter()
            .find(|e| e.id == id)
            .and_then(|e| e.data.get("gm_solid").copied()),
        Instance::Terrain(_) => None,
    };
    source_solid_value(&object, gm_solid)
}
fn source_solid_with_object(
    game: &Game,
    i: Instance,
    object: &str,
    entity_indices: &mut CollisionEntityIndex,
) -> bool {
    let gm_solid = match i {
        Instance::Player => game.player.data.get("gm_solid").copied(),
        Instance::Entity(id) => {
            let lookup = entity_indices.locate(&game.world, id);
            cached_entity(&game.world, lookup, id).and_then(|e| e.data.get("gm_solid").copied())
        }
        Instance::Terrain(_) => None,
    };
    source_solid_value(object, gm_solid)
}
fn source_solid_value(object: &str, gm_solid: Option<f64>) -> bool {
    let default = catalog::object(object).is_some_and(|o| o.solid);
    gm_solid.map_or(default, |v| v != 0.0)
}
fn restore_previous(game: &mut Game, i: Instance) {
    match i {
        Instance::Player => game.player.pos = game.player.previous_pos,
        Instance::Entity(id) => {
            if let Some(e) = game.world.entities.iter_mut().find(|e| e.id == id) {
                e.pos = e.previous_pos;
            }
        }
        Instance::Terrain(_) => {}
    }
}
fn replay_motion(game: &mut Game, i: Instance) {
    match i {
        Instance::Player => {
            game.player.pos.x += game.player.data.get("hspeed").copied().unwrap_or(0.0);
            game.player.pos.y += game.player.data.get("vspeed").copied().unwrap_or(0.0);
        }
        Instance::Entity(id) => {
            if let Some(e) = game.world.entities.iter_mut().find(|e| e.id == id) {
                e.pos.x += e.value("hspeed");
                e.pos.y += e.value("vspeed");
            }
        }
        Instance::Terrain(_) => {}
    }
}
fn collision_pairs() -> &'static Vec<(i32, i32)> {
    static PAIRS: std::sync::OnceLock<Vec<(i32, i32)>> = std::sync::OnceLock::new();
    PAIRS.get_or_init(|| {
        let mut objects: Vec<_> = catalog::object_names()
            .filter_map(|name| catalog::object(name).map(|o| (o.id, name)))
            .collect();
        objects.sort_by_key(|(id, _)| *id);
        let mut pairs = Vec::new();
        for (index, &(aid, a)) in objects.iter().enumerate() {
            for &(bid, b) in &objects[index..] {
                if collision_events::has_event(a, b) || collision_events::has_event(b, a) {
                    pairs.push((aid, bid));
                }
            }
        }
        pairs
    })
}
pub(super) fn run(game: &mut Game) {
    sync_newborns(game);
    let mut entity_indices = CollisionEntityIndex::new(&game.world);
    for &(aid, bid) in collision_pairs() {
        // Classic captures the outer class count once for this pair, then
        // queries the inner class count again before each outer instance's
        // loop. Reconcile prior-pair births here and births from earlier
        // outer instances before building each inner list.
        sync_newborns(game);
        let first = game
            .dispatcher
            .resource_order
            .get(&aid)
            .cloned()
            .unwrap_or_default();
        if first.is_empty() {
            continue;
        }
        let mut second = Vec::new();
        for (ai, a) in first.into_iter().enumerate() {
            // GameMaker re-reads instance_number(B) for each outer A, so a
            // collision callback that creates B participates from the next
            // outer iteration onward, but never extends this inner loop. Keep
            // this identity snapshot stable while callbacks mutate and
            // compact resource_order; reuse its allocation between A values.
            sync_newborns(game);
            second.clear();
            if let Some(instances) = game.dispatcher.resource_order.get(&bid) {
                second.extend_from_slice(instances);
            }
            for (bi, b) in second.iter().copied().enumerate() {
                if (aid == bid && bi < ai)
                    || a == b
                    || !alive_cached(game, &mut entity_indices, a)
                    || !alive_cached(game, &mut entity_indices, b)
                    || !active_cached(game, &mut entity_indices, a)
                    || !active_cached(game, &mut entity_indices, b)
                    || !intersects_cached(game, a, b, &mut entity_indices)
                {
                    continue;
                }
                automatic_collision_pair(game, a, b, &mut entity_indices);
                if matches!(
                    game.state,
                    crate::RunState::Transition | crate::RunState::Won
                ) {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod automatic_collision_tests {
    use super::*;
    use crate::dispatcher::{State, register_instances};
    use crate::{Area, InputFrame, PlayerState, RulesPreset, Vec2, World};

    #[test]
    fn collision_pair_refreshes_inner_class_before_each_outer_instance() {
        let mut game = Game::shell(5, RulesPreset::Classic);
        game.world = World::new(24, 18, Area::Mines, 1);
        game.data.insert("timer".into(), 70.0);
        game.data.insert("baskets".into(), 0.0);

        // The source Moon target's Arrow Collision creates a replacement at
        // (xMid, -64). A second Arrow is already waiting at that destination.
        // Classic captures the arrow count once, then refreshes the target
        // count for the second arrow. The replacement created by the first
        // collision is therefore hit during this same resource pair.
        let target = game.spawn("oBatTarget", Vec2::new(120.0, 120.0));
        let first_arrow = game.spawn("oArrow", Vec2::new(122.0, 124.0));
        let later_arrow = game.spawn("oArrow", Vec2::new(122.0, -60.0));
        game.dispatcher = State::default();
        register_instances(&mut game);
        let arrow_class = catalog::object("oArrow").unwrap().id;
        let target_class = catalog::object("oBatTarget").unwrap().id;
        assert!(collision_pairs().contains(&(arrow_class, target_class)));
        assert!(is_active(&game, Instance::Entity(first_arrow)));
        assert!(intersects(
            &game,
            Instance::Entity(first_arrow),
            Instance::Entity(target)
        ));

        run(&mut game);

        assert_eq!(game.data["baskets"], 2.0);
        assert!(game.world.entity(target).is_none());
        assert!(game.world.entity(first_arrow).is_none());
        assert!(game.world.entity(later_arrow).is_none());
        let live_targets: Vec<_> = game
            .world
            .entities
            .iter()
            .filter(|entity| entity.alive && entity.object == "oBatTarget")
            .collect();
        assert_eq!(live_targets.len(), 1);
        assert_eq!(live_targets[0].pos, Vec2::new(120.0, -64.0));
    }

    #[test]
    fn half_turn_arrow_triggers_web_ball_item_collision() {
        let mut game = Game::shell(5, RulesPreset::Classic);
        game.world = World::new(24, 18, Area::Mines, 1);
        let web_ball = game.spawn("oWebBall", Vec2::new(94.0, 103.0));
        let arrow = game.spawn("oArrow", Vec2::new(100.0, 100.0));
        // oArrow Step's xVel<0, yVel=0 branch sets image_angle=180.
        game.world
            .entity_mut(arrow)
            .unwrap()
            .data
            .insert("image_angle".into(), 180.0);
        game.dispatcher = State::default();
        register_instances(&mut game);

        assert!(collision_events::has_event("oWebBall", "oItem"));
        assert!(intersects(
            &game,
            Instance::Entity(arrow),
            Instance::Entity(web_ball)
        ));
        run(&mut game);

        let web_ball = game.world.entity(web_ball).unwrap();
        assert_eq!(web_ball.sprite, "sWebCreate");
        assert_eq!(web_ball.state, 1);
    }

    #[test]
    fn one_sided_collision_with_solid_pair_rewinds_both_participants() {
        let mut game = Game::shell(5, RulesPreset::Classic);
        game.world = World::new(24, 18, Area::Mines, 1);
        game.player.pos = Vec2::new(24.0, 24.0);
        game.player.state = PlayerState::Standing;

        // oRuby is solid and oWeb owns the one-sided Collision event. Classic
        // Classic rewinds both objects before Web's one-sided collision event.
        // The event zeros Ruby's velocity, then the pair-level solid response
        // restores both objects when they still overlap.
        let web = game.spawn("oWeb", Vec2::new(120.0, 120.0));
        let ruby = game.spawn("oRuby", Vec2::new(120.0, 120.0));
        game.world.entity_mut(ruby).unwrap().vel = Vec2::new(1.0, 0.0);
        game.world
            .entity_mut(ruby)
            .unwrap()
            .data
            .insert("xVel".into(), 1.0);
        game.world
            .entity_mut(ruby)
            .unwrap()
            .data
            .insert("yVel".into(), 0.0);
        assert!(collision_events::has_event("oWeb", "oRuby"));
        assert!(!collision_events::has_event("oRuby", "oWeb"));

        game.step(&InputFrame::default());

        let ruby = game.world.entity(ruby).unwrap();
        assert!(game.world.entity(web).is_some());
        assert_eq!(
            ruby.vel,
            Vec2::default(),
            "oWeb's source Collision zeros other velocity"
        );
        assert_eq!(ruby.value("xVel"), 0.0);
        assert_eq!(ruby.value("yVel"), 0.0);
        assert_eq!(ruby.pos.x, 120.0, "the solid pair restores both positions");
        assert_eq!(
            game.world.entity(web).unwrap().pos.x,
            120.0,
            "the solid pair restores the Collision receiver too"
        );
    }

    #[test]
    fn solid_large_gem_with_nonsolid_ghost_creates_diamond_at_rewound_position() {
        let mut game = Game::shell(5, RulesPreset::Classic);
        game.world = World::new(24, 18, Area::Mines, 1);
        game.player.pos = Vec2::new(24.0, 24.0);
        game.player.state = PlayerState::Standing;

        // Big gems are solid; Ghost is not. The pair rewinds both objects
        // before the gem's one-sided Collision callback creates its Diamond.
        let ghost = game.spawn("oGhost", Vec2::new(120.0, 120.0));
        game.world.entity_mut(ghost).unwrap().state = 0;
        let gem = game.spawn("oRubyBig", Vec2::new(128.0, 128.0));
        game.world.entity_mut(gem).unwrap().vel = Vec2::new(1.0, 0.0);
        assert!(collision_events::has_event("oRubyBig", "oGhost"));
        assert!(!collision_events::has_event("oGhost", "oRubyBig"));

        game.step(&InputFrame::default());

        assert!(game.world.entity(gem).is_none());
        let diamond = game
            .world
            .entities
            .iter()
            .find(|entity| entity.alive && entity.object == "oDiamond")
            .unwrap();
        assert_eq!(
            diamond.pos.x, 128.0,
            "the callback creates the Diamond at the pair's rewound position"
        );
    }

    #[test]
    fn nonsolid_pair_keeps_post_step_position_after_collision_callback() {
        let mut game = Game::shell(5, RulesPreset::Classic);
        game.world = World::new(24, 18, Area::Mines, 1);
        game.player.pos = Vec2::new(24.0, 24.0);
        game.player.state = PlayerState::Standing;

        let web = game.spawn("oWeb", Vec2::new(120.0, 120.0));
        let arrow_id = game.spawn("oArrow", Vec2::new(120.0, 120.0));
        let arrow = game.world.entity_mut(arrow_id).unwrap();
        arrow.vel = Vec2::new(1.0, 0.0);
        arrow.data.insert("xVel".into(), 1.0);
        arrow.data.insert("yVel".into(), 0.0);
        assert!(!source_solid(&game, Instance::Entity(web)));
        assert!(!source_solid(&game, Instance::Entity(arrow_id)));
        assert!(collision_events::has_event("oWeb", "oArrow"));

        game.step(&InputFrame::default());

        let arrow = game.world.entity(arrow_id).unwrap();
        assert_eq!(arrow.pos.x, 121.0);
        assert_eq!(
            arrow.value("xVel"),
            0.0,
            "the Web collision stops the Arrow"
        );
    }
}

#[cfg(test)]
mod automatic_collision_index_tests {
    use super::*;
    use crate::{Area, GameEvent, InputFrame, RulesPreset, Vec2, World};

    #[test]
    fn collision_entity_index_repairs_stale_slots_and_preserves_duplicate_fallbacks() {
        let mut game = Game::shell(71, RulesPreset::Classic);
        game.world = World::new(24, 18, Area::Mines, 1);
        let first = game.world.spawn("oCrate", Vec2::new(80.0, 80.0));
        let second = game.world.spawn("oJar", Vec2::new(80.0, 80.0));
        let mut cache = CollisionEntityIndex::new(&game.world);

        assert_eq!(
            cache.locate(&game.world, first),
            CachedEntityIndex::Unique(0)
        );
        assert_eq!(
            cache.locate(&game.world, second),
            CachedEntityIndex::Unique(1)
        );

        // A same-length reorder leaves the cache's old indices stale. The
        // validated lookup must fall back and repair them in source order.
        game.world.entities.swap(0, 1);
        assert_eq!(
            cache.locate(&game.world, first),
            CachedEntityIndex::Unique(1)
        );
        assert_eq!(
            cache.locate(&game.world, second),
            CachedEntityIndex::Unique(0)
        );

        // Appended duplicate IDs are detected before cached fast hits. Keep a
        // dead/inactive first match and a live/active later match to ensure
        // the fallback delegates to the original alive/active semantics.
        let mut later_duplicate = game.world.entities[0].clone();
        later_duplicate.pos = Vec2::new(400.0, 400.0);
        later_duplicate.alive = true;
        later_duplicate.engine_active = true;
        game.world.entities[0].alive = false;
        game.world.entities[0].engine_active = false;
        game.world.entities.push(later_duplicate);

        assert_eq!(
            cache.locate(&game.world, second),
            CachedEntityIndex::Duplicate
        );
        assert_eq!(
            alive_cached(&game, &mut cache, Instance::Entity(second)),
            alive(&game, Instance::Entity(second))
        );
        assert!(alive_cached(&game, &mut cache, Instance::Entity(second)));
        assert_eq!(
            active_cached(&game, &mut cache, Instance::Entity(second)),
            is_active(&game, Instance::Entity(second))
        );
        assert!(active_cached(&game, &mut cache, Instance::Entity(second)));
        assert_eq!(
            intersects_cached(
                &game,
                Instance::Entity(second),
                Instance::Entity(first),
                &mut cache,
            ),
            intersects(&game, Instance::Entity(second), Instance::Entity(first)),
            "duplicate intersects lookup must retain the first matching mask"
        );
        assert!(intersects_cached(
            &game,
            Instance::Entity(second),
            Instance::Entity(first),
            &mut cache,
        ));
    }

    #[test]
    fn alarm_bomb_overload_preserves_every_ordered_item_callback() {
        const BOMBS: usize = 80;
        const CRATES: usize = 24;

        let mut game = Game::shell(17, RulesPreset::Classic);
        game.player.pos = Vec2::new(240.0, 200.0);
        game.flags.insert("low_graphics".into());
        let mut crates = Vec::with_capacity(CRATES);
        for _ in 0..CRATES {
            let id = game.spawn("oCrate", Vec2::new(88.0, 88.0));
            game.world.entity_mut(id).unwrap().vel = Vec2::new(0.0, 0.0);
            crates.push(id);
        }
        let mut bombs = Vec::with_capacity(BOMBS);
        for _ in 0..BOMBS {
            let id = game.spawn("oBomb", Vec2::new(88.0, 88.0));
            let bomb = game.world.entity_mut(id).unwrap();
            bomb.data.insert("armed".into(), 1.0);
            bomb.alarms[0] = -1;
            bomb.alarms[1] = 1;
            bomb.timer = 100;
            bombs.push(id);
        }

        // Explosion class/resource order is outermost; Crate instance order
        // is the inner list. The generic item event draws one rand(4,6) per
        // pair, producing the exact velocity and RNG oracle for 1,920 calls.
        let mut expected_rng = game.rng.clone();
        let mut expected_velocities = vec![0.0; CRATES];
        for _ in 0..BOMBS {
            for velocity in &mut expected_velocities {
                *velocity += 4.0 + f64::from(expected_rng.range(3));
            }
        }

        game.step(&InputFrame::default());
        let final_state_hash = game.state_hash();
        assert_eq!(
            final_state_hash, 0x6386_7aac_3816_a58d,
            "simulation state/effects must match the pre-cache baseline"
        );
        assert_eq!(game.rng.next_u64(), expected_rng.next_u64());
        assert_eq!(
            bombs
                .iter()
                .filter(|&&id| game.world.entity(id).is_some())
                .count(),
            0
        );
        assert_eq!(
            game.world
                .entities
                .iter()
                .filter(|entity| entity.object == "oExplosion" && entity.alive)
                .count(),
            BOMBS
        );
        assert_eq!(
            crates
                .iter()
                .map(|&id| game.world.entity(id).unwrap().vel.x)
                .collect::<Vec<_>>(),
            expected_velocities
        );
        assert_eq!(
            game.events
                .iter()
                .filter(|event| matches!(event, GameEvent::Explosion { .. }))
                .count(),
            BOMBS
        );
        assert_eq!(
            game.events
                .iter()
                .filter(
                    |event| matches!(event, GameEvent::Sound { name, .. } if name == "sndExplosion")
                )
                .count(),
            BOMBS
        );
    }
}
