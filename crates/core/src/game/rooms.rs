//! Install custom and hub worlds and initialize their common room state.

use std::collections::BTreeSet;

use crate::{
    Area, Game, GenerationRevision, PlayerState, RunState, Vec2, ViewTarget, characters,
    dispatcher, enemies, generation, hub, items, level, music, player, progression, traps,
    world_events,
};

const TRANSITION_CARRY_PREFIX: &str = "carry:";
const CUSTOM_EXIT_TARGET_PREFIX: &str = "custom_level:";
const DEFAULT_CUSTOM_TARGET_PREFIX: &str = "default_next_custom:";
const CUSTOM_PREVIOUS_LEVEL_PREFIX: &str = "custom_previous_level:";

pub(super) fn is_transition_carry_flag(flag: &str) -> bool {
    flag.starts_with(TRANSITION_CARRY_PREFIX)
}

pub(crate) fn set_transition_carry(flags: &mut BTreeSet<String>, object: Option<&str>) {
    flags.retain(|flag| !is_transition_carry_flag(flag));
    if let Some(object) = object {
        flags.insert(format!("{TRANSITION_CARRY_PREFIX}{object}"));
    }
}

pub(crate) fn set_custom_exit_target(flags: &mut BTreeSet<String>, target: Option<&str>) {
    flags.retain(|flag| !flag.starts_with(CUSTOM_EXIT_TARGET_PREFIX));
    if let Some(target) = target {
        flags.insert(format!("{CUSTOM_EXIT_TARGET_PREFIX}{target}"));
    }
}

fn is_custom_level_target_flag(flag: &str) -> bool {
    flag.starts_with(CUSTOM_EXIT_TARGET_PREFIX) || flag.starts_with(DEFAULT_CUSTOM_TARGET_PREFIX)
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
        self.finish_custom_room_init();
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
        self.finish_custom_room_init();
    }

    /// Linked custom rooms preserve the run's inventory, as scrLoadLevel(-1)
    /// does, while restoring the light item selected by the exit handler.
    pub fn continue_custom(&mut self, level: &level::Level, name: &str, previous: &str) {
        let carry = self.take_transition_carry();
        let kiss_earned = self.take_kiss_reward();
        self.load_custom_room(level, name, previous, None);
        self.apply_kiss_reward(kiss_earned);
        self.restore_transition_carry(carry);
        self.finish_custom_room_init();
    }

    /// The selected exit takes precedence over the room default, including an empty marker.
    pub fn custom_level_target(&self) -> Option<&str> {
        [CUSTOM_EXIT_TARGET_PREFIX, DEFAULT_CUSTOM_TARGET_PREFIX]
            .into_iter()
            .find_map(|prefix| self.flags.iter().find_map(|flag| flag.strip_prefix(prefix)))
    }

    pub fn clear_selected_custom_exit(&mut self) {
        set_custom_exit_target(&mut self.flags, None);
    }

    /// The authored name used to match the next room's return entrance.
    pub fn custom_previous_level(&self) -> Option<&str> {
        self.flags
            .iter()
            .find_map(|flag| flag.strip_prefix(CUSTOM_PREVIOUS_LEVEL_PREFIX))
    }

    pub fn set_custom_previous_level(&mut self, name: &str) {
        self.flags
            .retain(|flag| !flag.starts_with(CUSTOM_PREVIOUS_LEVEL_PREFIX));
        self.flags
            .insert(format!("{CUSTOM_PREVIOUS_LEVEL_PREFIX}{name}"));
    }

    fn finish_custom_room_init(&mut self) {
        traps::initialize_level(self);
        if self.generation_revision == GenerationRevision::SourceClassicV2 {
            // scrLevelGen resets these room-local selectors on every custom
            // entry. Keep request and run-history flags such as genBlackMarket
            // and made_black_market intact across linked custom rooms.
            self.flags
                .retain(|flag| !SOURCE_CUSTOM_ROOM_LAYOUT_FLAGS.contains(&flag.as_str()));
        }
        generation::initialize_custom_source_setup(self);
        self.initialize_source_room_progression();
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
        // scrInitLevel resets roomPath before scrLevelGen on each custom load.
        // Historical snapshots retain the old adapter grid because their
        // custom path predates the SourceClassic lifecycle.
        let historical_room_path = (self.generation_revision == GenerationRevision::HistoricalV1)
            .then(|| self.world.source_room_path.unwrap_or([[0; 4]; 5]));
        if self.generation_revision == GenerationRevision::SourceClassicV2 {
            // oLoadLevel Create clears global.cleanSolids before the custom
            // room is constructed. Exit animation sets it to suppress Destroy
            // drops while leaving the old room, so linked custom rooms must
            // clear it before their terrain and instance Creates run.
            self.data.insert("cleanSolids".into(), 0.0);
            self.flags.remove("cleanSolids");
        }
        self.world = level.to_world();
        self.custom_level_author = Some(level.author.clone());
        // rLoadLevel Create resets currLevel before oGame.Create runs
        // scrInitLevel. That room then derives levelType 0 for the custom
        // load, independently of any campaign that was open before it.
        self.data.insert("currLevel".into(), 1.0);
        self.data.insert("levelType".into(), 0.0);
        self.world.source_create_projection =
            self.generation_revision == GenerationRevision::SourceClassicV2;
        self.world.source_room_path = historical_room_path;
        let context = self.generation_context();
        generation::initialize_custom_terrain_with_context(&mut self.world, &mut self.rng, context);
        self.world.name = name.to_owned();
        self.flags.retain(|flag| {
            flag != "hub" && !flag.starts_with("hub_") && !flag.starts_with("hub_destination:")
        });
        self.flags.insert("custom".into());
        self.flags.insert("custom_level".into());
        // rLoadLevel Create sets global.keepScore=false, and only oTitle Create
        // turns it back on. This flag survives the custom ending's return to
        // the score room and any challenge rooms entered from there.
        self.flags.insert("scores_disabled".into());
        self.flags.remove("tutorial");
        self.flags.retain(|flag| !is_custom_level_target_flag(flag));
        if let Some([health, bombs, ropes]) = starting_inventory {
            self.player.health = health;
            self.player.bombs = bombs;
            self.player.ropes = ropes;
        }
        self.world.entrance = self
            .world
            .entities
            .iter()
            .find(|e| {
                e.object == "oEntrance" && e.text.get("leadsTo").is_some_and(|s| s == previous)
            })
            .map(|e| Vec2::new(e.pos.x + 8.0, e.pos.y + 8.0))
            .unwrap_or(self.world.entrance);
        self.data.insert(
            "custom_music".into(),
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
    }

    pub fn load_hub(&mut self, kind: hub::HubKind) {
        let completed_campaign = kind == hub::HubKind::Scores && self.state == RunState::Won;
        if self.state == RunState::Dead || self.player.state == PlayerState::Dead {
            self.flags.insert("reset_run_on_hub".into());
        }
        self.flags.retain(|flag| {
            !flag.starts_with("hub_")
                && !flag.starts_with("hub_destination:")
                && !is_custom_level_target_flag(flag)
                && !matches!(flag.as_str(), "custom" | "custom_level" | "tutorial")
        });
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
        if kind == hub::HubKind::Scores {
            // A room change starts a fresh live room even when its caller was
            // in the Won or Transition state used to leave the prior screen.
            self.state = RunState::Playing;
        }
        traps::initialize_level(self);
        self.player.previous_pos = self.player.pos;
        self.update_camera();
        self.previous_camera = self.camera;
    }

    pub(super) fn generation_context(&self) -> generation::GenerationContext {
        generation::GenerationContext {
            has_spectacles: self.player.has("Spectacles"),
            has_cemetery: false,
            has_city_of_gold: self.has_city_of_gold_flag(),
        }
    }

    pub(super) fn initialize_source_room_progression(&mut self) {
        if self.generation_revision == GenerationRevision::SourceClassicV2 {
            // Room Create finishes before Draw, including wanted exit guards.
            // Call after the room's setup and player placement are final.
            progression::initialize_level(self);
        }
    }

    pub(super) fn is_authored_boss_room(&self) -> bool {
        self.world.area == Area::Boss && !self.flags.contains("custom")
    }

    pub(super) fn reset_room_runtime(&mut self) {
        self.ending = None;
        self.draw_view = None;
        self.opening = None;
        self.dispatcher = Default::default();
        self.alarms = dispatcher::unset_alarms();
        self.game_over = Default::default();
        self.player.alarms = dispatcher::unset_alarms();
        self.player.engine_active = true;
        self.data.insert("xmoney".into(), 0.);
        self.data.insert("xtime".into(), 0.);
        // oLevel Create clears duration, but not global.shakeToggle.
        self.data.insert("shake".into(), 0.);
        // Authored room defaults; runtime Create can select another target
        // before the first Level Step. Do not infer it from Player.active.
        self.view_target = ViewTarget::Player;
        self.data.remove("camera_hborder");
        self.data.remove("camera_vborder");
        self.player.pos = self.world.entrance;
        self.player.previous_pos = self.player.pos;
        self.player.vel = Vec2::default();
        // Each room creates a nonpersistent Player; later hub overrides still run.
        self.player.facing = 1;
        self.player.state = PlayerState::Falling;
        self.player.grounded = false;
        self.player.held = None;
        self.player.pickup_item_type.clear();
        self.player.stun = 0;
        self.player.attack_timer = 0;
        // characterCreateEvent initializes jumpTime to jumpTimeTotal. This
        // preserves full gravity on the initial falling ticks; an actual jump
        // resets the counter to zero before variable-height gravity begins.
        self.player.jump_time = 10;
        self.player.coyote_ticks = 0;
        self.player.buffered_jump_ticks = 0;
        self.player.animation = 0.0;
        // Recreate the selected character's initial sprite so the previous
        // room's exit animation cannot keep the new controller disabled.
        self.player
            .set_sprite(characters::selected(self).idle_sprite());
        self.player.data.clear();
        self.player.data.insert("active".into(), 1.0);
        self.player.invincible = 0;
        self.data
            .insert("darkness".into(), if self.world.dark { 1.0 } else { 0.0 });
        self.data.insert("darkness_lerp".into(), 0.0);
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
        self.level_tick = 0;
        self.state = RunState::Playing;
        self.events.clear();
        for e in &mut self.world.entities {
            enemies::init_entity(e);
            items::init_entity(e);
            world_events::init_entity(e);
            e.previous_pos = e.pos;
        }
        // oPlayer1 Create disables its controller only in the authored rOlmec
        // room. oOlmec Create starts the zero-border boss camera at Y=400.
        if self.is_authored_boss_room() {
            self.player.data.insert("active".into(), 0.0);
            self.camera = Vec2::new(0.0, 400.0);
        }
        self.flags.remove("source_game_inactive");
        music::room_create(self);
        player::initialize_level_alarms(self);
        // The deferred Olmec Create must receive the initial room view unchanged.
        // Ordinary rooms retain the host's startup entrance projection.
        if !self.is_authored_boss_room() {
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
        self.flags
            .iter()
            .find_map(|flag| flag.strip_prefix(TRANSITION_CARRY_PREFIX))
    }

    pub(super) fn take_transition_carry(&mut self) -> Option<String> {
        let carry = self.transition_carry().map(str::to_owned);
        set_transition_carry(&mut self.flags, None);
        carry
    }

    pub(super) fn restore_transition_carry(&mut self, carry: Option<String>) {
        if let Some(item_type) = carry.as_deref().and_then(items::explosives::object_type) {
            items::explosives::hold_item_type(self, item_type);
        }
    }
}
