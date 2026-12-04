//! Start a run and advance generated campaign rooms.

use crate::{
    Game, GameEvent, GenerationRevision, RngAlgorithm, RngSeedError, RulesPreset, RunState,
    SourceMusicState, characters, generation, music, progression, traps,
};

#[cfg(test)]
use super::CAMPAIGN_ROOM_CREATE_HEALTH;

pub(super) fn campaign_level_type(level: u32) -> u32 {
    match level {
        5..=8 => 1,
        9..=12 => 2,
        13..=15 => 3,
        16 => 4,
        _ => 0,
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
        Ok(Self::generate_first_room(Self::try_shell(seed, rules)?))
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
        Ok(Self::generate_first_room(Self::shell_with_algorithm(
            seed, rules, algorithm,
        )?))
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
        Ok(Self::prepare_tutorial(Self::try_shell(seed, rules)?))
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
        self.player.bombs = 0.0;
        self.player.ropes = 2.0;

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

    /// scrClearGlobals changes run globals without replacing the current room,
    /// actor callbacks, selected character, profile, or random stream.
    pub(crate) fn clear_run_globals(&mut self) {
        // The lethal-step counters have been consumed by the score boundary
        // before Classic clears run globals on Game Over or a hub return.
        self.death_stats_snapshot = None;
        let tunnel = characters::selected(self) == characters::Character::TunnelMan;
        self.player.health = if tunnel { 2.0 } else { 4.0 };
        self.player.bombs = if tunnel { 0.0 } else { 4.0 };
        self.player.ropes = if tunnel { 0.0 } else { 4.0 };
        self.player.money = 0;
        self.player.equipment.clear();
        for flag in [
            "ghost_exists",
            "ghostExists",
            "ghost_warning",
            "gameStart",
            "entityGen",
            "drawHUD",
            "check_water",
            "checkWater",
            "wanted",
            "murderer",
            "shopkeepers_angry",
            "made_udjat_eye",
            "madeUdjatEye",
            "genUdjatEye",
            "made_market_entrance",
            "madeMarketEntrance",
            "genMarketEntrance",
            "marketEntrance",
            "made_black_market",
            "madeBlackMarket",
            "genBlackMarket",
            "made_moai",
            "madeMoai",
            "made_gold_entrance",
            "madeGoldEntrance",
            "genGoldEntrance",
            "goldEntrance",
            "city_of_gold",
            "cityOfGold",
            "damsel_rescued",
            "sacrificed_damsel",
            "udjat_blink",
        ] {
            self.flags.remove(flag);
        }
        self.flags
            .retain(|flag| !flag.starts_with("carry:") && !flag.starts_with("title_start:"));
        self.flags.insert("title_start:0".into());
        self.flags.insert("no_dark_level".into());
        for key in [
            "collect",
            "collectCounter",
            "shake",
            "shakeToggle",
            "yviewPrev",
            "xview",
            "yview",
            "waterCounter",
            "crapsPoint",
            "bloodLevel",
            "thiefLevel",
            "favor",
            "kaliGift",
            "kaliPunish",
            "exitX",
            "exitY",
            "arrows",
            "time",
            "kills",
            "damsels",
            "gold",
            "goldbar",
            "goldbars",
            "nuggets",
            "rubies",
            "bigrubies",
            "sapphires",
            "bigsapphires",
            "emeralds",
            "bigemeralds",
            "diamonds",
            "scarabs",
            "idols",
            "skulls",
            "xdamsels",
            "xmoney",
            "xtime",
            "bats",
            "snakes",
            "spiders",
            "skeletons",
            "frogs",
            "firefrogs",
            "piranhas",
            "mantraps",
            "yetis",
            "aliens",
            "ufos",
            "cavemen",
            "hawkmen",
            "monkeys",
            "zombies",
            "vampires",
            "deadfish",
            "alienbosses",
            "giantspiders",
            "yetikings",
            "megamouths",
            "tomblords",
            "shopkeepers",
            "damselsKilled",
            "levelType",
            "collect_counter",
            "shake_toggle",
            "water_counter",
            "kali_gift",
            "kali_punish",
            "pending_damsel_kisses",
        ] {
            self.data.insert(key.into(), 0.);
        }
        for (key, value) in [
            ("probDarkLevel", 12.),
            ("probSnakePit", 8.),
            ("probCemetary", 10.),
            ("probLake", 10.),
            ("probYetiLair", 6.),
            ("probAlien", 10.),
            ("probSacPit", 8.),
            ("marketChance", f64::from(DEFAULT_CAMPAIGN_CHANCE)),
            ("goldChance", f64::from(DEFAULT_CAMPAIGN_CHANCE)),
            ("flares", 3.),
            ("arrows", 0.),
            ("currLevel", 1.),
            ("levelType", 0.),
        ] {
            self.data.insert(key.into(), value);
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
        let (probabilities, market_chance, gold_chance) = match self.generation_revision {
            GenerationRevision::HistoricalV1 => (
                generation::SourceProbabilities::default(),
                DEFAULT_CAMPAIGN_CHANCE,
                DEFAULT_CAMPAIGN_CHANCE,
            ),
            GenerationRevision::SourceClassicV2 => (
                generation::SourceProbabilities::from_globals(&self.data),
                self.read_campaign_chance("marketChance", generation::MIN_SUPPORTED_MARKET_CHANCE),
                self.read_campaign_chance("goldChance", generation::MIN_SUPPORTED_SOURCE_CHANCE),
            ),
        };
        generation::GenerationState {
            revision: self.generation_revision,
            market_chance,
            gold_chance,
            made_market_entrance: self.flags.contains("made_market_entrance")
                || self.flags.contains("madeMarketEntrance"),
            probabilities,
        }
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
        let historical = self.generation_revision == GenerationRevision::HistoricalV1;
        let mut state = self.campaign_generation_state();
        #[cfg(test)]
        CAMPAIGN_ROOM_CREATE_HEALTH.with(|observed| {
            if observed.get().is_some() {
                observed.set(Some((level, self.player.health)));
            }
        });
        if !historical {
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
        if !historical {
            // scrInitLevel resets global.cemetary for the new room, then sets
            // it when the Jungle cemetery roll wins. Runtime Create callbacks
            // (leaves, branches, and idol traps) read this global after level
            // generation, so project the selected result out of the generator.
            self.flags.remove("cemetary");
            self.flags.remove("cemetery");
            if generated.cemetery_selected {
                self.flags.insert("cemetary".into());
            }
            // scrLevelGen resets the per-room sacrifice latch, selects the
            // pit before the City of Gold path override, and leaves the latch
            // set even if that override replaces one shaft cell.
            self.flags.remove("sacrifice_pit");
            self.flags.remove("sacrificePit");
            if generated.sacrifice_pit_selected {
                self.flags.insert("sacrifice_pit".into());
            }
        }
        self.world = generated.world;
        if !historical {
            // scrInitLevel runs scrEntityGen after terrain setup. Its final
            // statement clears global.cleanSolids after population, so the
            // exit-animation setting cannot leak into the newly loaded room.
            self.data.insert("cleanSolids".into(), 0.0);
        }
        // scrLevelGen sets global.madeMoai as soon as it schedules a Moai
        // room. Persist that source side effect with the generated room so a
        // hub start at level 9 suppresses another Moai on level 10.
        if !historical
            && self
                .world
                .entities
                .iter()
                .any(|entity| entity.alive && entity.object == "oMoai")
        {
            self.flags.insert("made_moai".into());
        }
        // `moai` only forces the room being generated. Once that request has
        // produced its terrain, consume it so it cannot override the
        // persistent `made_moai` guard on a later Ice level.
        self.flags.remove("moai");
        if !historical {
            self.data
                .insert("marketChance".into(), f64::from(state.market_chance));
            self.data
                .insert("goldChance".into(), f64::from(state.gold_chance));
            if state.made_market_entrance {
                self.flags.insert("made_market_entrance".into());
            }
        }
        // scrLevelGen sets madeBlackMarket before returning from the forced
        // layout. Keep that lifecycle edge synchronous with generation so a
        // persistent genBlackMarket cannot select the room again.
        if self.world.name == "Black Market" {
            self.flags.insert("made_black_market".into());
        }
    }

    pub fn next_level(&mut self) {
        progression::consume_tunnel_first_encounter(self);
        let carry = self.take_transition_carry();
        let kisses = self.take_pending_kisses();
        let next = self
            .data
            .remove("next_level")
            .unwrap_or(f64::from(self.world.level + 1)) as u32;
        // The transition room's Room End event grants the rescue kiss before
        // leaving for either another level or the campaign ending.
        self.apply_kisses(kisses);
        if next > 16 {
            self.state = RunState::Won;
            self.events.push(GameEvent::Won);
            return;
        }
        self.flags.retain(|f| {
            !matches!(
                f.as_str(),
                "black_market"
                    | "blackMarket"
                    | "snake_pit"
                    | "snakePit"
                    | "cemetery"
                    | "cemetary"
                    | "lake"
                    | "dark"
                    | "darkLevel"
                    | "yeti_lair"
                    | "yetiLair"
                    | "alien_ship"
                    | "alienCraft"
                    | "sacrifice_pit"
                    | "sacrificePit"
            )
        });
        // Classic resets the per-room special layout globals at the start of
        // scrLevelGen, before it selects the next room. Clear their previous
        // room values before passing flags into generation so they cannot
        // force the same special layout to repeat.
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
        for e in &self.world.entities {
            match e.object.as_str() {
                "oKey"
                    if e.alive
                        && self.generation_revision == GenerationRevision::SourceClassicV2 =>
                {
                    self.flags.insert("made_udjat_eye".into());
                }
                "oLockedChest" if self.generation_revision == GenerationRevision::HistoricalV1 => {
                    self.flags.insert("made_udjat_eye".into());
                }
                "oMoai" => {
                    self.flags.insert("made_moai".into());
                }
                "oXMarket" => {
                    self.flags.insert("made_market_entrance".into());
                }
                _ => {}
            }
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
