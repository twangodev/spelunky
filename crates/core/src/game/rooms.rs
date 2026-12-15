//! Install custom and hub worlds and initialize their common room state.

use std::collections::BTreeSet;

use crate::{
    Area, Game, GenerationRevision, Player, PlayerState, RunState, Vec2, ViewTarget, characters,
    dispatcher, enemies, generation, hub, items, level, music, player, progression, traps,
    world_events,
};

const TRANSITION_CARRY_PREFIX: &str = "carry:";
const CUSTOM_EXIT_TARGET_PREFIX: &str = "custom_level:";
const DEFAULT_CUSTOM_TARGET_PREFIX: &str = "default_next_custom:";
const CUSTOM_PREVIOUS_LEVEL_PREFIX: &str = "custom_previous_level:";

pub(crate) fn set_room_flag(flags: &mut BTreeSet<String>, prefix: &str, value: Option<&str>) {
    flags.retain(|flag| !flag.starts_with(prefix));
    if let Some(value) = value {
        flags.insert(format!("{prefix}{value}"));
    }
}

pub(crate) fn set_transition_carry(flags: &mut BTreeSet<String>, object: Option<&str>) {
    set_room_flag(flags, TRANSITION_CARRY_PREFIX, object);
}

pub(crate) fn set_custom_exit_target(flags: &mut BTreeSet<String>, target: Option<&str>) {
    set_room_flag(flags, CUSTOM_EXIT_TARGET_PREFIX, target);
}

pub(super) const SOURCE_CUSTOM_ROOM_LAYOUT_FLAGS: [&str; 10] = [
    "snake_pit",
    "snakePit",
    "sacrifice_pit",
    "sacrificePit",
    "alien_ship",
    "alienCraft",
    "yeti_lair",
    "yetiLair",
    "black_market",
    "blackMarket",
];

pub(crate) fn clear_level_layout_flags(flags: &mut BTreeSet<String>) {
    for flag in SOURCE_CUSTOM_ROOM_LAYOUT_FLAGS.into_iter().chain([
        "cemetery",
        "cemetary",
        "lake",
        "dark",
        "darkLevel",
    ]) {
        flags.remove(flag);
    }
}

impl Game {
    pub fn load_custom(&mut self, level: &level::Level, name: &str, previous: &str) {
        let starting_inventory = [
            f64::from(level.starting_life.clamp(1, 99)),
            f64::from(level.starting_bombs.clamp(0, 99)),
            f64::from(level.starting_ropes.clamp(0, 99)),
        ];
        self.load_custom_room(level, name, previous, Some(starting_inventory));
    }

    /// Editor test play uses real(starting inventory text) directly, before
    /// ordinary custom-level loading applies its floor and clamps.
    pub fn load_custom_editor_test(
        &mut self,
        level: &level::Level,
        name: &str,
        previous: &str,
        starting_inventory: [f64; 3],
    ) {
        self.load_custom_room(level, name, previous, Some(starting_inventory));
    }

    /// Linked custom rooms preserve the run's inventory, as scrLoadLevel(-1)
    /// does, while restoring the light item selected by the exit handler.
    pub fn continue_custom(&mut self, level: &level::Level, name: &str, previous: &str) {
        self.load_custom_room(level, name, previous, None);
    }

    /// The selected exit takes precedence over the room default, including an empty marker.
    pub fn custom_level_target(&self) -> Option<&str> {
        self.room_flag(CUSTOM_EXIT_TARGET_PREFIX)
            .or_else(|| self.room_flag(DEFAULT_CUSTOM_TARGET_PREFIX))
    }

    pub fn clear_selected_custom_exit(&mut self) {
        set_custom_exit_target(&mut self.flags, None);
    }

    /// The authored name used to match the next room's return entrance.
    pub fn custom_previous_level(&self) -> Option<&str> {
        self.room_flag(CUSTOM_PREVIOUS_LEVEL_PREFIX)
    }

    pub fn set_custom_previous_level(&mut self, name: &str) {
        set_room_flag(&mut self.flags, CUSTOM_PREVIOUS_LEVEL_PREFIX, Some(name));
    }

    /// The first lexical match wins when a snapshot carries conflicting routes.
    pub(crate) fn room_flag(&self, prefix: &str) -> Option<&str> {
        self.flags.iter().find_map(|flag| flag.strip_prefix(prefix))
    }

    fn clear_room_routes(&mut self) {
        self.flags.retain(|flag| {
            flag != "tutorial"
                && !flag.starts_with("hub_")
                && !flag.starts_with(CUSTOM_EXIT_TARGET_PREFIX)
                && !flag.starts_with(DEFAULT_CUSTOM_TARGET_PREFIX)
        });
    }

    /// Complete the authored custom-level transition reward when a run ends
    /// instead of loading another linked room.
    pub fn finish_custom_transition(&mut self) {
        let kiss_earned = self.take_kiss_reward();
        self.apply_kiss_reward(kiss_earned);
    }

    fn load_custom_room(
        &mut self,
        level: &level::Level,
        name: &str,
        previous: &str,
        starting_inventory: Option<[f64; 3]>,
    ) {
        let linked_rewards = starting_inventory
            .is_none()
            .then(|| (self.take_transition_carry(), self.take_kiss_reward()));
        let source_classic = self.generation_revision == GenerationRevision::SourceClassicV2;
        let room_path = if source_classic {
            // Clear exit-animation drop suppression before terrain Create.
            self.set_value("cleanSolids", 0.0);
            self.flags.remove("cleanSolids");
            None
        } else {
            Some(self.world.source_room_path.unwrap_or_default())
        };
        self.world = level.to_world_from(Some(previous));
        self.custom_level_author = Some(level.author.clone());
        self.set_source_level(1);
        self.world.source_create_projection = source_classic;
        self.world.source_room_path = room_path;
        let context = self.generation_context();
        generation::initialize_custom_terrain_with_context(&mut self.world, &mut self.rng, context);
        self.world.name = name.to_owned();
        self.clear_room_routes();
        self.flags.remove("hub");
        // Only oTitle Create restores scoring after a custom run.
        self.flags
            .extend(["custom", "custom_level", "scores_disabled"].map(String::from));
        if let Some(inventory) = starting_inventory {
            [self.player.health, self.player.bombs, self.player.ropes] = inventory;
        }
        self.set_value(
            "custom_music",
            // Classic startMusic compares these authored codes exactly.
            match level.music.as_str() {
                "LUSH" => 1.0,
                "ICE" => 2.0,
                "TEMPLE" => 3.0,
                "BOSS" => 4.0,
                _ => 0.0,
            },
        );
        if !level.next_level.is_empty() {
            self.flags.insert(format!(
                "{DEFAULT_CUSTOM_TARGET_PREFIX}{}",
                level.next_level
            ));
        }
        self.reset_room_runtime();
        if let Some((carry, kiss)) = linked_rewards {
            self.apply_kiss_reward(kiss);
            self.restore_transition_carry(carry);
        }
        traps::initialize_level(self);
        if source_classic {
            // Clear only the previous room's selectors, preserving run history.
            for flag in SOURCE_CUSTOM_ROOM_LAYOUT_FLAGS {
                self.flags.remove(flag);
            }
            generation::initialize_custom_source_setup(self);
            progression::initialize_level(self);
        }
    }

    pub fn load_hub(&mut self, kind: hub::HubKind) {
        let completed_campaign = kind == hub::HubKind::Scores && self.state == RunState::Won;
        if self.player_is_dead() {
            self.flags.insert("reset_run_on_hub".into());
        }
        self.clear_room_routes();
        self.flags.remove("custom");
        self.flags.remove("custom_level");
        if completed_campaign {
            // Host persistence snapshots the finished run before routing to
            // Scores. Classic then calls scrClearGlobals before room_goto.
            self.clear_run_globals();
            self.flags.remove("reset_run_on_hub");
        }
        if kind == hub::HubKind::Title {
            // oTitle Create restores global.keepScore after custom play.
            self.flags.remove("scores_disabled");
        }
        self.data.retain(|key, _| {
            !key.starts_with("hub_")
                && !key.starts_with("sun_")
                && !key.starts_with("moon_")
                && !key.starts_with("stars_")
        });
        self.world = hub::world(kind, &self.flags);
        self.reset_room_runtime();
        hub::initialize(self, kind);
        traps::initialize_level(self);
        self.player.previous_pos = self.player.pos;
        self.update_camera();
        self.previous_camera = self.camera;
    }

    pub(crate) fn generation_context(&self) -> generation::GenerationContext {
        generation::GenerationContext {
            has_spectacles: self.player.has("Spectacles"),
            has_cemetery: false,
            has_city_of_gold: self.has_city_of_gold_flag(),
        }
    }

    pub(super) fn is_authored_boss_room(&self) -> bool {
        self.world.area == Area::Boss && !self.flags.contains("custom")
    }

    pub(crate) fn reset_room_controller(&mut self) {
        self.ending = None;
        self.draw_view = None;
        self.dispatcher = Default::default();
        self.alarms = dispatcher::unset_alarms();
        self.game_over = Default::default();
        self.level_tick = 0;
        self.state = RunState::Playing;
        self.events.clear();
    }

    pub(super) fn reset_room_runtime(&mut self) {
        self.reset_room_controller();
        self.opening = None;
        // A room change preserves shakeToggle across the shake duration reset.
        for key in ["xmoney", "xtime", "shake", "darkness_lerp"] {
            self.set_value(key, 0.);
        }
        self.set_value("darkness", f64::from(self.world.dark));
        self.view_target = ViewTarget::Player;
        self.data.remove("camera_hborder");
        self.data.remove("camera_vborder");
        let idle_sprite = characters::selected(self).idle_sprite();
        self.player.enter_room(self.world.entrance, idle_sprite);
        self.data.retain(|key, _| {
            !key.starts_with("hazard:")
                && !key.starts_with("hazard_entity:")
                && !key.starts_with("altar:")
                && !key.starts_with("altar_tile:")
                && !key.starts_with("tile:")
                && key != "death_ticks"
                && key != "water_counter"
                && key != "water_loop_safety"
                && key != "source_music_room_created"
                && key != "curse_level_create_initialized"
                && key != "progression_initialized"
                && key != "progression_entrance_x"
                && key != "progression_entrance_y"
        });
        for e in &mut self.world.entities {
            enemies::init_entity(e);
            items::init_entity(e);
            world_events::init_entity(e);
            e.previous_pos = e.pos;
        }
        let boss_intro = self.is_authored_boss_room();
        self.player.set_value("active", f64::from(!boss_intro));
        if boss_intro {
            self.camera = Vec2::new(0.0, 400.0);
        }
        self.flags.remove("source_game_inactive");
        music::room_create(self);
        player::initialize_level_alarms(self);
        // The deferred Olmec Create must receive the initial room view unchanged.
        if !boss_intro {
            self.update_camera();
        }
        self.previous_camera = self.camera;
    }

    pub(super) fn take_kiss_reward(&mut self) -> bool {
        let rescued = self.flags.remove("damsel_rescued");
        self.data
            .remove("pending_damsel_kisses")
            .map_or(rescued, |count| count >= 1.0)
    }

    pub(super) fn apply_kiss_reward(&mut self, kiss_earned: bool) {
        if kiss_earned {
            self.player.health = (self.player.health + 1.0).min(99.0);
        }
    }

    pub(crate) fn transition_carry(&self) -> Option<&str> {
        self.room_flag(TRANSITION_CARRY_PREFIX)
    }

    pub(super) fn take_transition_carry(&mut self) -> Option<&'static str> {
        let item_type = self
            .transition_carry()
            .and_then(items::explosives::object_type);
        set_transition_carry(&mut self.flags, None);
        item_type
    }

    pub(super) fn restore_transition_carry(&mut self, item_type: Option<&str>) {
        if let Some(item_type) = item_type {
            items::explosives::hold_item_type(self, item_type);
        }
    }
}

impl Player {
    fn enter_room(&mut self, entrance: Vec2, idle_sprite: &str) {
        self.alarms = dispatcher::unset_alarms();
        self.engine_active = true;
        self.place_at(entrance);
        self.vel = Vec2::default();
        self.facing = 1;
        self.state = PlayerState::Falling;
        self.grounded = false;
        self.clear_held_item();
        self.stun = 0;
        self.invincible = 0;
        self.attack_timer = 0;
        // Starting at jumpTimeTotal gives the initial fall full gravity.
        self.jump_time = 10;
        self.coyote_ticks = 0;
        self.buffered_jump_ticks = 0;
        self.animation = 0.0;
        self.set_sprite(idle_sprite);
        self.data.clear();
    }
}
