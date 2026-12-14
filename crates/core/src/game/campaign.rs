//! Start a run and advance generated campaign rooms.

use crate::{
    Area, Game, GameEvent, GenerationRevision, RngAlgorithm, RngSeedError, RulesPreset, RunState,
    SourceMusicState, characters, generation, music, progression, traps,
};

#[cfg(test)]
use super::CAMPAIGN_ROOM_CREATE_HEALTH;
use super::{clear_level_layout_flags, rooms::is_transition_carry_flag, run_globals};

pub(super) fn campaign_level_type(level: u32) -> u32 {
    if level <= 16 {
        Area::for_level(level).classic_level_type()
    } else {
        0
    }
}

enum CampaignEntry {
    Transition,
    Direct,
}

const DEFAULT_CAMPAIGN_CHANCE: i32 = 160;

impl Game {
    pub fn new(seed: u32, rules: RulesPreset) -> Self {
        Self::generate_first_room(Self::shell(seed, rules))
    }

    pub fn new_with_music(seed: u32, rules: RulesPreset, music: SourceMusicState) -> Self {
        Self::generate_first_room(Self::shell_with_music(seed, rules, music))
    }

    /// Build the initial campaign room with the source graphics preference in
    /// place before SetupWalls and background-decoration RNG is consumed.
    pub fn new_with_music_and_graphics(
        seed: u32,
        rules: RulesPreset,
        music: SourceMusicState,
        graphics_high: bool,
    ) -> Self {
        let mut game = Self::shell_with_music(seed, rules, music);
        game.set_graphics_high(graphics_high);
        Self::generate_first_room(game)
    }

    pub fn try_new(seed: u64, rules: RulesPreset) -> Result<Self, RngSeedError> {
        Self::try_shell(seed, rules).map(Self::generate_first_room)
    }

    pub fn legacy(seed: u64, rules: RulesPreset) -> Self {
        Self::generate_first_room(Self::legacy_shell(seed, rules))
    }

    /// Select identity before generation consumes any random draws.
    pub fn new_with_algorithm(
        seed: u64,
        rules: RulesPreset,
        algorithm: RngAlgorithm,
    ) -> Result<Self, RngSeedError> {
        Self::shell_with_algorithm(seed, rules, algorithm).map(Self::generate_first_room)
    }

    /// Restore the pre-Jungle-revision contract before initial generation.
    pub fn new_historical_with_algorithm(
        seed: u64,
        rules: RulesPreset,
        algorithm: RngAlgorithm,
    ) -> Result<Self, RngSeedError> {
        let mut game = Self::shell_with_algorithm(seed, rules, algorithm)?;
        game.generation_revision = GenerationRevision::HistoricalV1;
        Ok(Self::generate_first_room(game))
    }

    fn generate_first_room(mut game: Self) -> Self {
        game.flags.insert("no_dark_level".into());
        game.generate_campaign_room(1);
        game.reset_room_runtime();
        traps::initialize_level(&mut game);
        game
    }

    pub fn tutorial_with_music(seed: u32, rules: RulesPreset, music: SourceMusicState) -> Self {
        Self::prepare_tutorial(Self::shell_with_music(seed, rules, music))
    }

    pub fn tutorial_with_music_and_graphics(
        seed: u32,
        rules: RulesPreset,
        music: SourceMusicState,
        graphics_high: bool,
    ) -> Self {
        let mut game = Self::shell_with_music(seed, rules, music);
        game.set_graphics_high(graphics_high);
        Self::prepare_tutorial(game)
    }

    pub fn tutorial(seed: u32, rules: RulesPreset) -> Self {
        Self::prepare_tutorial(Self::shell(seed, rules))
    }

    pub fn try_tutorial(seed: u64, rules: RulesPreset) -> Result<Self, RngSeedError> {
        Self::try_shell(seed, rules).map(Self::prepare_tutorial)
    }

    pub fn legacy_tutorial(seed: u64, rules: RulesPreset) -> Self {
        Self::prepare_tutorial(Self::legacy_shell(seed, rules))
    }

    fn prepare_tutorial(mut game: Self) -> Self {
        game.load_tutorial_world();
        game.flags.insert("tutorial".into());
        game.reset_room_runtime();
        traps::initialize_level(&mut game);
        game
    }

    fn load_tutorial_world(&mut self) {
        // xSTART/xTUTORIAL assign these before room_goto(rTutorial). The
        // tutorial bypasses scrInitLevel, so both entry paths publish them.
        self.data.insert("currLevel".into(), 0.0);
        self.data.insert("levelType".into(), 0.0);
        self.set_tutorial_supplies();

        self.world = if self.generation_revision == GenerationRevision::SourceClassicV2 {
            let context = self.generation_context();
            generation::tutorial_with_context(
                &mut self.rng,
                context,
                !self.flags.contains("low_graphics"),
            )
        } else {
            generation::tutorial()
        };
    }

    pub(crate) fn set_tutorial_supplies(&mut self) {
        self.player.bombs = 0.0;
        self.player.ropes = 2.0;
    }

    /// scrClearGlobals changes run globals without replacing the current room,
    /// actor callbacks, selected character, profile, or random stream.
    pub(crate) fn clear_run_globals(&mut self) {
        // The lethal-step counters have been consumed by the score boundary
        // before Classic clears run globals on Game Over or a hub return.
        self.death_stats_snapshot = None;
        characters::selected(self).reset_starting_stats(&mut self.player);
        self.player.money = 0;
        self.player.equipment.clear();
        for flag in run_globals::RESET_FLAGS.iter().copied().chain([
            "ghostExists",
            "gameStart",
            "entityGen",
            "drawHUD",
            "check_water",
            "checkWater",
            "madeUdjatEye",
            "madeMarketEntrance",
            "madeBlackMarket",
            "madeMoai",
            "madeGoldEntrance",
        ]) {
            self.flags.remove(flag);
        }
        self.flags
            .retain(|flag| !is_transition_carry_flag(flag) && !flag.starts_with("title_start:"));
        self.flags.insert("title_start:0".into());
        self.flags.insert("no_dark_level".into());
        for key in run_globals::reset_counters().chain([
            "shake",
            "shakeToggle",
            "yviewPrev",
            "xview",
            "yview",
            "waterCounter",
            "exitX",
            "exitY",
            "levelType",
            "shake_toggle",
            "water_counter",
        ]) {
            self.data.insert(key.into(), 0.);
        }
        for (key, value) in generation::SourceProbabilities::default()
            .counters()
            .into_iter()
            .chain([
                ("marketChance", DEFAULT_CAMPAIGN_CHANCE),
                ("goldChance", DEFAULT_CAMPAIGN_CHANCE),
                ("flares", 3),
                ("currLevel", 1),
            ])
        {
            self.data.insert(key.into(), f64::from(value));
        }
    }

    /// Start a destination using the existing source RNG and persistent profile.
    pub fn start_from_hub(&mut self, tutorial: bool, level: u32) {
        // Reusing the Game for a fresh adventure must not let the previous
        // run's lethal-step counters override a later win record.
        self.death_stats_snapshot = None;
        let character = characters::selected(self);
        self.flags.retain(|f| {
            f.starts_with("unlock_")
                || f.starts_with("character_")
                || f.starts_with("shortcut")
                || f == "first_time"
                || f == "low_graphics"
        });
        self.data
            .retain(|key, _| key.starts_with("tunnel") || key.starts_with("shortcut"));
        self.ending = None;
        self.opening = None;
        self.tick = 0;
        characters::apply(self, character);
        self.player.money = 0;
        self.player.equipment.clear();
        if tutorial {
            self.flags.insert("tutorial".into());
            self.load_tutorial_world();
        } else {
            if level > 1 {
                self.flags.insert("used_shortcut".into());
            }
            self.flags.insert("no_dark_level".into());
            // Shortcut portals call `room_goto(rLevel)` directly. Classic only
            // evaluates the Jungle Lake lottery from `oTransition`.
            self.generate_campaign_room_from(level.clamp(1, 16), CampaignEntry::Direct);
        }
        self.reset_room_runtime();
        traps::initialize_level(self);
    }

    /// Start a title-menu shortcut using Classic's direct destination-room
    /// route. The title portal stops all music before entering its selected
    /// room (oPlayer1 Step.xml:793; Animation end.xml:152-171).
    pub fn start_from_title_shortcut(&mut self, level: u32) {
        music::stop_all(self);
        self.start_from_hub(false, level);
        // Room reset clears the event log while preserving the music
        // outbox. Restore the stop event ahead of the destination room's play.
        self.events.insert(0, GameEvent::MusicStopAll);
    }

    pub(super) fn generate_campaign_room(&mut self, level: u32) {
        self.generate_campaign_room_from(level, CampaignEntry::Transition);
    }

    fn campaign_generation_state(&self) -> generation::GenerationState {
        let mut state = generation::GenerationState {
            revision: self.generation_revision,
            made_market_entrance: self.flags.contains("made_market_entrance")
                || self.flags.contains("madeMarketEntrance"),
            ..generation::GenerationState::fresh(&self.rng)
        };
        if state.revision == GenerationRevision::SourceClassicV2 {
            state.probabilities = generation::SourceProbabilities::from_globals(&self.data);
            state.market_chance =
                self.read_campaign_chance("marketChance", generation::MIN_SUPPORTED_MARKET_CHANCE);
            state.gold_chance =
                self.read_campaign_chance("goldChance", generation::MIN_SUPPORTED_SOURCE_CHANCE);
        }
        state
    }

    fn read_campaign_chance(&self, key: &str, minimum: i32) -> i32 {
        let value = self
            .data
            .get(key)
            .copied()
            .unwrap_or(f64::from(DEFAULT_CAMPAIGN_CHANCE));
        // Reject invalid saved history before generation can advance the RNG.
        assert!(
            value.is_finite()
                && value.fract() == 0.0
                && (f64::from(minimum)..=f64::from(1 << 21)).contains(&value),
            "{key} history is outside the proved integer campaign domain with one-room draw headroom"
        );
        value as i32
    }

    fn generate_campaign_room_from(&mut self, level: u32, entry: CampaignEntry) {
        // scrInitLevel publishes these source globals before generating the
        // room. Keep the serialized source namespace aligned with `World`,
        // including direct hub starts and ordinary transition loads.
        self.data.insert("currLevel".into(), f64::from(level));
        self.data
            .insert("levelType".into(), f64::from(campaign_level_type(level)));
        let context = self.generation_context();
        let source_classic = self.generation_revision == GenerationRevision::SourceClassicV2;
        let mut state = self.campaign_generation_state();
        #[cfg(test)]
        CAMPAIGN_ROOM_CREATE_HEALTH.with(|observed| {
            if observed.get().is_some() {
                observed.set(Some((level, self.player.health)));
            }
        });
        if source_classic {
            generation::reset_dark_history(&mut self.flags, level);
        }
        let generated = generation::generate_campaign_result_for_route(
            &mut self.rng,
            level,
            &self.flags,
            context,
            &mut state,
            matches!(entry, CampaignEntry::Transition),
        );
        if generated.dark_roll_selected {
            self.flags.insert("had_dark_level".into());
        }
        if source_classic {
            self.publish_source_layout(&generated, &state);
        }
        self.world = generated.world;
        // The one-room Moai request must not bypass the persistent guard.
        self.flags.remove("moai");
        // scrLevelGen sets madeBlackMarket before returning from the forced
        // layout. Keep that lifecycle edge synchronous with generation so a
        // persistent genBlackMarket cannot select the room again.
        if self.world.name == "Black Market" {
            self.flags.insert("made_black_market".into());
        }
    }

    fn publish_source_layout(
        &mut self,
        room: &generation::GeneratedLevel,
        state: &generation::GenerationState,
    ) {
        // Runtime Create reads the selected globals, even when the City of Gold
        // path override has replaced a shaft from the selected sacrifice pit.
        for (flag, alias, selected) in [
            ("cemetary", "cemetery", room.cemetery_selected),
            ("sacrifice_pit", "sacrificePit", room.sacrifice_pit_selected),
        ] {
            self.flags.remove(alias);
            self.flags.remove(flag);
            if selected {
                self.flags.insert(flag.into());
            }
        }
        if room.world.has_live("oMoai") {
            self.flags.insert("made_moai".into());
        }
        if state.made_market_entrance {
            self.flags.insert("made_market_entrance".into());
        }
        // scrEntityGen clears exit-animation suppression after population.
        self.data.insert("cleanSolids".into(), 0.0);
        self.data
            .insert("marketChance".into(), f64::from(state.market_chance));
        self.data
            .insert("goldChance".into(), f64::from(state.gold_chance));
    }

    pub fn next_level(&mut self) {
        progression::consume_tunnel_first_encounter(self);
        let carry = self.take_transition_carry();
        let kiss_earned = self.take_kiss_reward();
        let next = self
            .data
            .remove("next_level")
            .unwrap_or(f64::from(self.world.level + 1)) as u32;
        // The transition room's Room End event grants the rescue kiss before
        // leaving for either another level or the campaign ending.
        self.apply_kiss_reward(kiss_earned);
        if next > 16 {
            self.state = RunState::Won;
            self.events.push(GameEvent::Won);
            return;
        }
        // Classic resets the per-room special layout globals at the start of
        // scrLevelGen, before it selects the next room. Clear their previous
        // room values before passing flags into generation so they cannot
        // force the same special layout to repeat.
        clear_level_layout_flags(&mut self.flags);
        if self.generation_revision == GenerationRevision::SourceClassicV2 {
            // oTransition Draw updates noDarkLevel from the completed room's
            // elapsed seconds before the player can confirm into the next
            // room. The source uses floor(xtime / 1000), then wraps its
            // displayed seconds at 60; only seconds 0 through 20 suppress the
            // next room's dark-level roll.
            let seconds = (self.data.get("xtime").copied().unwrap_or(0.0) / 1000.0).floor();
            let seconds = if seconds > 59.0 {
                seconds % 60.0
            } else {
                seconds
            };
            if seconds <= 20.0 {
                self.flags.insert("no_dark_level".into());
            } else {
                self.flags.remove("no_dark_level");
            }
        }
        self.generate_campaign_room(next);
        for entity in &self.world.entities {
            let discovery = match (self.generation_revision, entity.object.as_str()) {
                (GenerationRevision::SourceClassicV2, "oKey") if entity.alive => "made_udjat_eye",
                (GenerationRevision::HistoricalV1, "oLockedChest") => "made_udjat_eye",
                (_, "oMoai") => "made_moai",
                (_, "oXMarket") => "made_market_entrance",
                _ => continue,
            };
            self.flags.insert(discovery.into());
        }
        self.reset_room_runtime();
        self.restore_transition_carry(carry);
        traps::initialize_level(self);
        if !self.flags.contains("wanted") && !self.flags.contains("murderer") {
            self.flags.remove("shopkeepers_angry");
        }
        self.initialize_source_room_progression();
    }
}
