//! Arrow detector collision events and spear object events from Classic 1.1.
//! The dispatcher owns alarm countdown, collision pairing, and image advancement.
use super::*;
use crate::dispatcher::Instance;
use std::collections::btree_map::Entry;

#[derive(Clone, Copy)]
enum Trigger {
    Arrow { right: bool },
    Repeater { right: bool },
    Spear { bottom: bool },
    Legacy,
    Sensor,
    ExtendedSpears,
}

fn trigger(object: &str) -> Option<Trigger> {
    Some(match object {
        "oTemp" => Trigger::Legacy,
        "oArrowTrapLeft" | "oArrowTrapLeftLit" => Trigger::Arrow { right: false },
        "oArrowTrapRight" | "oArrowTrapRightLit" => Trigger::Arrow { right: true },
        "oArrowRepeaterL" => Trigger::Repeater { right: false },
        "oArrowRepeaterR" => Trigger::Repeater { right: true },
        "oArrowTrapTest" => Trigger::Sensor,
        "oSpearTrapTop" | "oSpearTrapLit" => Trigger::Spear { bottom: false },
        "oSpearTrapBottom" => Trigger::Spear { bottom: true },
        "oSpearsLeft" => Trigger::ExtendedSpears,
        _ => return None,
    })
}

pub(super) fn handles(object: &str) -> bool {
    trigger(object).is_some()
}

#[derive(Clone, Copy)]
struct Trap {
    instance: Instance,
    trigger: Trigger,
    pos: Vec2,
}

impl Trap {
    fn resolve(game: &Game, instance: Instance) -> Option<Self> {
        if let Instance::Entity(id) = instance {
            game.world.entity(id)?;
        }
        Some(Self {
            instance,
            trigger: trigger(instance.object(game))?,
            pos: instance.position(game),
        })
    }

    fn key(self, field: &str) -> String {
        match self.instance {
            Instance::Entity(id) => format!("hazard_entity:{id}:{field}"),
            Instance::Terrain(index) => format!("hazard:{index}:{field}"),
            Instance::Player => unreachable!(),
        }
    }

    fn set_fired(self, game: &mut Game, fired: f64) {
        if let Instance::Entity(id) = self.instance {
            game.world.entity_mut(id).unwrap().set_value("fired", fired);
        }
        if matches!(self.trigger, Trigger::Spear { .. }) {
            game.data.insert(self.key("cooldown"), fired);
        } else if matches!(self.instance, Instance::Terrain(_)) {
            game.data.insert(self.key("fired"), fired);
        }
    }

    /// Later queries can update obj or select an arrow born during this trigger.
    fn visit_targets(
        self,
        game: &mut Game,
        item_search: Vec2,
        mut visit: impl FnMut(&mut Game, Instance, Vec2, bool),
    ) {
        let center = self.pos.offset(8.0, 8.0);
        if crate::dispatcher::is_active(game, Instance::Player) {
            visit(game, Instance::Player, center, true);
        }
        for (family, search, origin, requires_motion) in [
            ("oEnemy", self.pos, self.pos, true),
            ("oMoveableSolid", self.pos, self.pos, false),
            ("oItem", item_search, center, true),
        ] {
            if let Some(target) = self.nearest(game, search, family) {
                visit(game, target, origin, requires_motion);
            }
        }
    }

    fn nearest(self, game: &mut Game, origin: Vec2, family: &str) -> Option<Instance> {
        let distance = |target: &Instance| target.position(game).distance(origin);
        let target = active_instances(game, family)
            .filter(|instance| match instance {
                Instance::Entity(id) => game.world.entity(*id).is_some(),
                _ => true,
            })
            .min_by(|a, b| distance(a).total_cmp(&distance(b)));
        let object_id = match target {
            Some(Instance::Entity(id)) => id as f64,
            None => -4.0,
            // Terrain supplies coordinates but has no numeric ID for the obj field.
            _ => return target,
        };
        if let Some(receiver) = self.instance.live_entity_mut(&mut game.world) {
            receiver.set_value("obj", object_id);
        }
        target
    }
}

/// Fixed Create defaults run in World::spawn before caller overrides.
pub(super) fn init_entity(entity: &mut Entity) {
    match trigger(&entity.object) {
        Some(Trigger::Legacy) => {
            crate::world_events::initialize_solid(entity, "Arrow Trap");
            entity.set_value("fired", 0.0);
        }
        Some(Trigger::Arrow { .. }) => entity.alarms[1] = 1,
        Some(Trigger::Spear { bottom }) => {
            entity.set_value("invincible", 0.0);
            init_spear(entity, bottom);
        }
        _ => {}
    }
}

/// RNG-free source Spear inheritance and own Create. Historical generation
/// retains its older fixed-default adapter; the new revision shares this body
/// between generated births and runtime Create without resetting overrides.
pub(crate) fn initialize_source_jungle_spear(entity: &mut Entity) {
    let Some(Trigger::Spear { bottom }) = trigger(&entity.object) else {
        return;
    };
    if entity.value("source_spear_create_initialized") != 0.0 {
        return;
    }
    entity.set_value("source_spear_create_initialized", 1.0);
    crate::world_events::initialize_solid(entity, "None");
    init_spear(entity, bottom);
}

fn init_spear(entity: &mut Entity, bottom: bool) {
    entity.set_value("fired", 0.0);
    entity.set_value("firedMax", 50.0);
    entity.set_value("prox", 4.0);
    if !bottom {
        entity.set_image_speed(0.5);
    }
}

/// Source Create initializes alarms even before an instance's first active Step.
pub(super) fn create(game: &mut Game, instance: Instance) {
    let Some(trap) = Trap::resolve(game, instance) else {
        return;
    };
    let Entry::Vacant(created) = game.data.entry(trap.key("created")) else {
        return;
    };
    created.insert(1.0);
    match trap.trigger {
        Trigger::Arrow { .. } => {
            game.data.insert(trap.key("fired"), 0.0);
            if matches!(instance, Instance::Terrain(_))
                && let Some(alarms) = instance.alarms_mut(game)
            {
                alarms[1] = 1;
            }
        }
        Trigger::Repeater { .. } => {
            // Source rand(100) supplies argument0=100 and omitted argument1=0.
            // Its signed width is -99; historical replay keeps its old mapping.
            let delay = match game.rng.algorithm() {
                crate::RngAlgorithm::Gm8Lcg32V1 => {
                    game.rng
                        .source_rand(100, 0)
                        .expect("fixed source rand width") as f64
                }
                crate::RngAlgorithm::LegacySplitMix64V1 => f64::from(game.rng.range(100)),
            };
            game.data.insert(trap.key("fired"), 100.0 + delay);
        }
        Trigger::Spear { .. } => {
            game.data.insert(trap.key("cooldown"), 0.0);
        }
        _ => {}
    }
}

/// Alarm 1 stretches a real sRed instance once; later wall changes do not resize it.
fn detector(game: &Game, pos: Vec2, right: bool) -> Rect {
    let solid = |x| game.world.active_solid_at(Vec2::new(x, pos.y + 8.0));
    let (left, width) = if right {
        let mut x = pos.x + 16.0;
        for _ in 0..100 {
            if solid(x) || x - pos.x > 96.0 {
                break;
            }
            x += 1.0;
        }
        (pos.x + 16.0, (x - pos.x - 8.0).max(32.0) - 16.0)
    } else {
        let mut x = pos.x - 1.0;
        while !solid(x) {
            if pos.x - x > 96.0 {
                break;
            }
            x -= 1.0;
        }
        x = x.min(pos.x - 16.0);
        (x, pos.x - 1.0 - x)
    };
    Rect::new(left, pos.y, (width / 16.0).ceil() * 16.0, 16.0)
}

#[cfg(test)]
pub(super) fn detector_occupied_bounds(area: Rect) -> Rect {
    let sprite = crate::catalog::sprite_def("sRed").unwrap();
    let [left, top, right, bottom] = sprite.bounds;
    let [ox, oy] = sprite.origin;
    let scale = area.w / 16.0;
    let x0 = (area.x + f64::from(left - ox) * scale).round_ties_even();
    let x1 = (area.x + f64::from(right - ox + 1) * scale - 1.0).round_ties_even();
    let y0 = (area.y + f64::from(top - oy)).round_ties_even();
    let y1 = (area.y + f64::from(bottom - oy)).round_ties_even();
    Rect::new(x0, y0, x1 - x0 + 1.0, y1 - y0 + 1.0)
}

fn fire_arrow(game: &mut Game, trap: Trap) {
    if matches!(
        trap.trigger,
        Trigger::Arrow { right: true } | Trigger::Repeater { right: true }
    ) {
        emit_arrow(game, trap, 8.0, 18.0);
    } else {
        emit_arrow(game, trap, -8.0, -2.0);
    }
}

fn emit_arrow(game: &mut Game, trap: Trap, speed: f64, offset: f64) {
    let id = game.spawn("oArrow", trap.pos.offset(offset, 4.0));
    if let Some(arrow) = game.world.entity_mut(id) {
        arrow.vel.x = speed;
        arrow.facing = if speed > 0.0 { 1 } else { -1 };
        arrow.set_value("armed", 1.0);
        arrow.set_value("owner", -1.0);
    }
}

pub(super) fn alarm(game: &mut Game, instance: Instance, index: u8) {
    let Some(trap) = Trap::resolve(game, instance) else {
        return;
    };
    match (trap.trigger, index) {
        (Trigger::Legacy, 0) => temp_emit(game, trap, -5.0),
        (Trigger::Arrow { right }, 1) if !game.flags.contains("level_editor") => {
            let area = detector(game, trap.pos, right);
            let detector = game.spawn_mut("oArrowTrapTest", Vec2::new(area.x, area.y));
            detector.set_value("image_xscale", area.w / 16.0);
            match instance {
                Instance::Entity(id) => detector.set_value("trap_entity", id as f64),
                Instance::Terrain(index) => detector.set_value("trap_tile", index as f64),
                Instance::Player => unreachable!(),
            }
        }
        (Trigger::Arrow { .. } | Trigger::Repeater { .. }, 0) => emit_arrow(game, trap, 5.0, 16.0),
        (Trigger::Spear { .. }, 0) => emit_arrow(game, trap, -5.0, -16.0),
        _ => {}
    }
}

pub(super) fn step_instance(game: &mut Game, instance: Instance) {
    let Some(trap) = Trap::resolve(game, instance) else {
        return;
    };
    match trap.trigger {
        Trigger::Legacy => temp_step(game, trap),
        Trigger::Repeater { .. } => {
            let key = trap.key("fired");
            let fired = game.value(&key);
            if fired > 0.0 {
                game.data.insert(key, fired - 1.0);
            } else if game.state != crate::RunState::Dead {
                fire_arrow(game, trap);
                let delay = 100.0 + f64::from(game.rng.range(101));
                game.data.insert(key, delay);
                game.sound("sndArrowTrap", trap.pos);
            }
        }
        Trigger::Spear { bottom } => {
            spear_step(game, trap);
            let active = in_trap_view(game, trap.pos, 8.0, 8.0);
            if active && !spear_support(game, Vec2::new(trap.pos.x, trap.pos.y + 16.0), "oSolid") {
                instance.destroy_solid_self(game);
            }
            if bottom
                && let Instance::Entity(id) = instance
                && let Some(e) = crate::dispatcher::stored_entity_mut(game, id)
            {
                e.pos.x = e.pos.x.ceil();
                e.pos.y = e.pos.y.ceil();
            }
        }
        Trigger::ExtendedSpears => {
            let Some(e) = instance.live_entity(&game.world) else {
                return;
            };
            let offset = match (e.sprite.as_str(), game.generation_revision) {
                ("sSpearsRight", _) => Some(-16.0),
                ("sSpearsLeft", _) | (_, crate::GenerationRevision::HistoricalV1) => Some(16.0),
                _ => None,
            };
            let unsupported = offset.is_some_and(|offset| {
                let anchor = Vec2::new(trap.pos.x + offset, trap.pos.y);
                !spear_support(game, anchor, "oSpearTrapTop")
                    && !spear_support(game, anchor, "oSpearTrapBottom")
            });
            if let Some(e) = instance.live_entity_mut(&mut game.world) {
                e.set_value("depth", 995.0);
                if unsupported {
                    e.alive = false;
                }
            }
        }
        Trigger::Arrow { .. } | Trigger::Sensor => {}
    }
}

pub(super) fn collision(game: &mut Game, instance: Instance, other: Instance) {
    let Some(e) = instance.live_entity(&game.world) else {
        return;
    };
    if e.object != "oArrowTrapTest" {
        return;
    }
    let trap = if let Some(&id) = e.data.get("trap_entity") {
        Some(Instance::Entity(id as u64))
    } else {
        e.data
            .get("trap_tile")
            .map(|&index| Instance::Terrain(index as usize))
    };
    let families = crate::catalog::object_ancestors(other.object(game)).unwrap_or_default();
    let character = families.contains(&"oCharacter");
    if !character
        && !["oEnemy", "oItem", "oMoveableSolid", "oTreasure", "oBoulder"]
            .iter()
            .any(|family| families.contains(family))
    {
        return;
    }
    let velocity = target_velocity(game, other);
    let duck_to_hang = character
        && matches!(
            game.player.sprite.as_str(),
            "sDuckToHangL" | "sDamselDtHL" | "sTunnelDtHL"
        )
        && game.player.animation > 6.0;
    if trap.is_some() && velocity == Vec2::default() && !duck_to_hang {
        return;
    }
    if let Some(trap) = trap.and_then(|owner| Trap::resolve(game, owner)) {
        let key = trap.key("fired");
        if game.value(&key) == 0.0 {
            fire_arrow(game, trap);
            game.data.insert(key, 1.0);
            game.sound("sndArrowTrap", trap.pos);
        }
    }
    if let Some(detector) = instance.live_entity_mut(&mut game.world) {
        detector.alive = false;
    }
}

pub(super) fn animation_end(game: &mut Game, instance: Instance) {
    if let Some(entity) = instance.live_entity_mut(&mut game.world)
        && entity.object == "oSpearsLeft"
    {
        entity.alive = false;
    }
}

/// One collision_rectangle query in oPlayer1's late Hurt action selects one spear.
pub(crate) fn player_hurt(game: &mut Game) {
    let area = Rect::new(game.player.pos.x - 6.0, game.player.pos.y - 6.0, 13.0, 14.0);
    let Some(spear) =
        active_traps(game, "oSpearsLeft").find(|spear| spear.sprite_bounds().intersects(area))
    else {
        return;
    };
    if !(20.0..24.0).contains(&spear.animation) {
        return;
    }
    let faces_left = spear.sprite == "sSpearsLeft";
    trap_hit(game, crate::statistics::MiscDeath::SpearTrap, 4);
    let speed = 4.0 + f64::from(game.rng.range(3));
    game.player.vel = Vec2::new(if faces_left { -speed } else { speed }, -6.0);
    game.player.pos.y -= 1.0;
    // Source deliberately leaves the independent stun flag and movement state alone.
    crate::player::script_player_blood(game, 1);
}

fn spear_support(game: &Game, point: Vec2, family: &str) -> bool {
    crate::collision_queries::first_registered_point(game, family, point).is_some()
}

fn spear_emit(game: &mut Game, trap: Trap, right: bool, maximum: f64) {
    let id = game.spawn(
        "oSpearsLeft",
        Vec2::new(trap.pos.x + if right { 16.0 } else { -16.0 }, trap.pos.y),
    );
    if right {
        game.world.entity_mut(id).unwrap().sprite = "sSpearsRight".into();
        if let Some(receiver) = trap.instance.live_entity_mut(&mut game.world) {
            receiver.set_value("spears", id as f64);
        }
    }
    trap.set_fired(game, maximum);
}

fn spear_step(game: &mut Game, trap: Trap) {
    let cooldown = game.value(&trap.key("cooldown"));
    let (mut fired, prox, maximum) =
        if let Some(receiver) = trap.instance.live_entity_mut(&mut game.world) {
            receiver.set_value("range", 64.0);
            (
                receiver.value_or("fired", cooldown),
                receiver.value_or("prox", 4.0),
                receiver.value_or("firedMax", 50.0),
            )
        } else {
            (cooldown, 4.0, 50.0)
        };
    if fired > 0.0 {
        fired -= 1.0;
    }
    trap.set_fired(game, fired);
    for right in [false, true] {
        trap.visit_targets(game, trap.pos, |game, target, origin, _| {
            let pos = target.position(game);
            let on_side = if right {
                pos.x > origin.x
            } else if target == Instance::Player {
                pos.x < trap.pos.x
            } else {
                pos.x < origin.x
            };
            if fired == 0.0
                && on_side
                && (pos.y - origin.y).abs() < prox
                && origin.distance(pos) < 64.0
            {
                spear_emit(game, trap, right, maximum);
                fired = maximum;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{InputFrame, RulesPreset, RunState};

    fn supported_room(player_x: f64) -> Game {
        let mut game = Game::shell(71, RulesPreset::Classic);
        game.world.set_tile_row(0..game.world.width, 10, "oBlock");
        game.player.pos = Vec2::new(player_x, 152.0);
        game
    }

    #[test]
    fn game_step_arrow_detector_fires_after_motion_and_leaves_birth_arrow_unmoved() {
        for moving in [false, true] {
            let mut game = supported_room(104.0);
            game.spawn("oArrowTrapRight", Vec2::new(64.0, 144.0));
            game.step(&InputFrame {
                jump: moving,
                jump_pressed: moving,
                ..Default::default()
            });
            let arrows: Vec<_> = game.world.live_named("oArrow").collect();
            assert_eq!(arrows.len(), usize::from(moving));
            assert_eq!(
                game.player.health, 4.0,
                "the detector emits after the player's Hurt action"
            );
            if moving {
                assert_eq!(
                    arrows[0].pos,
                    Vec2::new(82.0, 148.0),
                    "automatic collision birth cannot receive the earlier Arrow Step"
                );
            } else {
                assert!(game.world.has_live("oArrowTrapTest"));
            }
        }
    }

    #[test]
    fn game_step_naturally_extended_spear_reads_prior_frame_and_control_retracts_at_31() {
        for exposed in [false, true] {
            let mut game = supported_room(if exposed { 87.0 } else { 79.0 });
            game.spawn("oSpearTrapTop", Vec2::new(96.0, 144.0));
            for tick in 1..=20 {
                game.step(&InputFrame::default());
                assert_eq!(
                    game.player.health, 4.0,
                    "exposed={exposed}, tick={tick}: damage must wait until the next Player Step sees frame20"
                );
            }
            game.step(&InputFrame::default());
            if exposed {
                assert_eq!(game.player.health, 0.0);
                assert_eq!(
                    game.player.stun, 0,
                    "spears do not set the source stun flag"
                );
                assert_eq!(game.state, RunState::Dead);
                assert_eq!(game.lifetime_stats.misc_deaths[7], 1);
            } else {
                assert_eq!(game.player.health, 4.0);
                for _ in 21..31 {
                    game.step(&InputFrame::default());
                }
                assert!(
                    !game.world.has_live("oSpearsLeft"),
                    "31 source frames dispatch Animation End destruction"
                );
                assert_eq!(game.lifetime_stats.misc_deaths[7], 0);
            }
        }
    }

    #[test]
    fn authored_spear_survivor_counts_under_controlled_real_level_eligibility() {
        for real_level in [false, true] {
            let mut level = crate::level::Level::default();
            // Life is an authored setting. Entrance, trap, and support are all
            // imported through the public custom-level path.
            level.starting_life = 20;
            level.set_tile(6, 7, '@').unwrap();
            level.set_tile(7, 7, ']').unwrap();
            for x in 0..40 {
                level.set_tile(x, 8, '1').unwrap();
            }
            let mut game = Game::shell(71, RulesPreset::Classic);
            game.load_custom(&level, "authored-spear-counters", "");
            for _ in 0..8 {
                game.step(&InputFrame::default());
            }
            assert!(game.player.grounded);
            assert_eq!(game.player.health, 20.0);
            // Only eligibility metadata changes: this is a controlled real-room
            // context comparison, not a claimed natural campaign route.
            if real_level {
                game.flags.remove("custom");
                game.flags.remove("custom_level");
            }
            assert_eq!(crate::statistics::is_real_level(&game), real_level);
            for _ in 8..20 {
                game.step(&InputFrame::default());
                assert_eq!(game.player.health, 20.0);
            }
            game.step(&InputFrame::default());
            assert_eq!(game.player.health, 16.0);
            assert_eq!(game.state, RunState::Playing);
            assert_eq!(game.player.stun, 0);
            assert_eq!(game.lifetime_stats.misc_deaths[7], u64::from(real_level));
            assert_eq!(
                game.events
                    .iter()
                    .filter(|event| matches!(event, GameEvent::Damage { amount: 4 }))
                    .count(),
                1
            );
        }
    }
}

// oTemp is an older movement-triggered trap, not the stretched detector family.
fn temp_emit(game: &mut Game, trap: Trap, speed: f64) {
    let arrow = game.spawn("oArrow", trap.pos.offset(-16.0, 4.0));
    game.world.entity_mut(arrow).unwrap().vel.x = speed;
    if let Instance::Entity(id) = trap.instance {
        let receiver = game.world.entity_mut(id).unwrap();
        receiver.set_value("arrow", arrow as f64);
    }
}

fn target_velocity(game: &Game, target: Instance) -> Vec2 {
    match target {
        Instance::Player => game.player.vel,
        Instance::Entity(id) => game.world.entity(id).map_or(Vec2::default(), |e| e.vel),
        Instance::Terrain(_) => Vec2::default(),
    }
}

fn temp_moving(game: &Game, target: Instance) -> bool {
    let velocity = target_velocity(game, target);
    velocity.x.abs() > 0.0 || velocity.y.abs() > 0.0
}

fn temp_step(game: &mut Game, trap: Trap) {
    let mut fired = match trap.instance.live_entity(&game.world) {
        Some(receiver) => receiver.value("fired"),
        None => game.value(&trap.key("fired")),
    };
    let item_search = Vec2::new(trap.pos.x - 16.0, trap.pos.y);
    trap.visit_targets(
        game,
        item_search,
        |game, target, origin, requires_motion| {
            let pos = target.position(game);
            if fired == 0.0
                && (pos.y - trap.pos.y - 8.0).abs() < 8.0
                && pos.x < origin.x
                && origin.distance(pos) < 128.0
                && (!requires_motion || temp_moving(game, target))
            {
                temp_emit(game, trap, -8.0);
                fired += 1.0;
                trap.set_fired(game, fired);
                game.sound("sndArrowTrap", trap.pos);
            }
        },
    );
    trap.set_fired(game, fired);
    if let Some(receiver) = trap.instance.live_entity_mut(&mut game.world) {
        receiver.pos.x = receiver.pos.x.ceil();
        receiver.pos.y = receiver.pos.y.ceil();
    }
}

#[cfg(test)]
#[path = "temp_contract_tests.rs"]
mod temp_contract_tests;

#[cfg(test)]
#[path = "spear_nearest_contract_tests.rs"]
mod spear_nearest_contract_tests;
