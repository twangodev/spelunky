//! Authored Classic title, records, and challenge rooms.
//! Room instances come from the original XML; source controllers use 30 Hz alarms.

mod authored;
mod challenges;
mod portals;
mod scores;

use crate::{Game, GenerationRevision, InputFrame, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[cfg(test)]
use crate::{GameEvent, PlayerState, RngAlgorithm, RulesPreset, RunState};

pub use authored::world;
pub(crate) use authored::{
    add_instance, authored_world, initialize_brick_variants, setup_wall_sprites,
};
pub(crate) use challenges::{
    bat_target_collision, bat_target_step, challenge_alarm, challenge_alarm_resource,
    create_bat_target, create_target, player_death_step, target_collision, target_step,
};
pub use portals::{HubPortal, complete_portal};
pub(crate) use portals::{begin_title_exit, player_portal_actions};
pub use scores::record_unlocks;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HubKind {
    Title,
    Scores,
    Sun,
    Moon,
    Stars,
}

impl HubKind {
    pub fn key(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Scores => "scores",
            Self::Sun => "sun",
            Self::Moon => "moon",
            Self::Stars => "stars",
        }
    }
    fn room(self) -> &'static str {
        match self {
            Self::Title => "rTitle",
            Self::Scores => "rHighscores",
            Self::Sun => "rSun",
            Self::Moon => "rMoon",
            Self::Stars => "rStars",
        }
    }
    fn active(game: &Game) -> Option<Self> {
        if !game.flags.contains("hub") {
            return None;
        }
        // Retain precedence for old snapshots with more than one room flag.
        for (flag, kind) in [
            ("hub_sun", Self::Sun),
            ("hub_moon", Self::Moon),
            ("hub_stars", Self::Stars),
            ("hub_scores", Self::Scores),
        ] {
            if game.flags.contains(flag) {
                return Some(kind);
            }
        }
        Some(Self::Title)
    }

    pub fn challenge(self) -> bool {
        matches!(self, Self::Sun | Self::Moon | Self::Stars)
    }
}

/// Call after assigning/resetting the authored world. Preserves persistent unlocks.
pub fn initialize(game: &mut Game, kind: HubKind) {
    game.flags.retain(|f| !f.starts_with("hub_") && f != "hub");
    game.flags.insert("hub".into());
    game.flags.insert(format!("hub_{}", kind.key()));
    game.data.retain(|key, _| {
        !key.starts_with("hub_")
            && !matches!(key.as_str(), "points" | "baskets" | "timer" | "stars_kills")
    });
    reset_run_on_entry(game, kind);
    let source_start = start_flag(&game.flags, "scores_start:");
    let title_start = start_flag(&game.flags, "title_start:");
    game.flags
        .retain(|f| !f.starts_with("scores_start:") && !f.starts_with("title_start:"));
    // These Create-event resets apply on every visit, including living returns
    // from a challenge. They are independent of the death inventory reset.
    if kind == HubKind::Title {
        game.flags.remove("lake");
        game.flags.remove("cemetary");
        game.flags.remove("cemetery");
        scores::clear_new_record_markers(&mut game.flags);
    }
    if kind == HubKind::Scores {
        scores::initialize(game, source_start);
    }
    if kind == HubKind::Title {
        if let Some((pos, facing)) = match title_start {
            Some(1) => Some((Vec2::new(440.0, 184.0), 1)),
            Some(3) => Some((Vec2::new(344.0, 184.0), 1)),
            _ => None,
        } {
            game.player.pos = pos;
            game.player.previous_pos = pos;
            game.player.facing = facing;
        } else {
            game.player.facing = -1;
        }
    }
    let authored_walls = if game.generation_revision == GenerationRevision::SourceClassicV2 {
        authored::initialize_authored_room_creates(game, kind)
    } else {
        initialize_brick_variants(game);
        crate::generation::initialize_authored_setup_walls(
            &mut game.world,
            &mut game.rng,
            game.generation_revision,
            !game.flags.contains("low_graphics"),
            false,
            false,
        )
    };
    if !authored_walls {
        if !game.flags.contains("low_graphics") {
            crate::generation::initialize_hub_fringe(&mut game.world, &mut game.rng);
        }
        crate::generation::initialize_hub_canopy(&mut game.world, game.generation_revision);
    }
    game.data.insert("hub_draw_status".into(), 0.0);
    if kind.challenge() {
        challenges::initialize(game, kind);
    }
    // Selecting a source title spawn bypasses the purely cinematic first entrance.
    if kind == HubKind::Title {
        game.camera = Vec2::new(320.0, 0.0);
        game.previous_camera = game.camera;
        crate::opening::begin_title(game, title_start.unwrap_or(2));
    }
    if game.generation_revision == GenerationRevision::SourceClassicV2 {
        // Authored room entities enter through World::spawn rather than
        // Game::spawn, so apply the inherited oItem Create depth after the
        // room's own setup while retaining any explicit producer override.
        let has_spectacles = game.player.has("Spectacles");
        for entity in &mut game.world.entities {
            crate::items::initialize_inherited_depth(entity, has_spectacles);
        }
    }
}

fn reset_run_on_entry(game: &mut Game, kind: HubKind) {
    // Death returns clear run inventory in scrClearGlobals. load_hub resets
    // RunState before this hook, so health retains the evidence of that death.
    let reset_tutorial_run = kind == HubKind::Title && game.flags.remove("reset_run_on_title");
    let reset_dead_run = game.flags.remove("reset_run_on_hub");
    if game.player.health <= 0.0 || reset_tutorial_run || reset_dead_run {
        let selected = crate::characters::selected(game);
        crate::characters::apply(game, selected);
        game.player.money = 0;
        game.player.equipment.clear();
        game.flags.insert("no_dark_level".into());
        game.flags.retain(|flag| {
            !matches!(
                flag.as_str(),
                "wanted"
                    | "murderer"
                    | "shopkeepers_angry"
                    | "damsel_rescued"
                    | "sacrificed_damsel"
                    | "made_udjat_eye"
                    | "made_moai"
                    | "made_market_entrance"
                    | "made_black_market"
                    | "made_gold_entrance"
                    | "genUdjatEye"
                    | "genMarketEntrance"
                    | "genGoldEntrance"
                    | "marketEntrance"
                    | "goldEntrance"
                    | "ghost_exists"
                    | "ghost_warning"
                    | "udjat_blink"
                    | "olmec_dead"
                    | "boss_door_open"
                    | "won"
                    | "black_market"
                    | "genBlackMarket"
                    | "blackMarket"
                    | "city_of_gold"
                    | "cityOfGold"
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
            ) && !flag.starts_with("carry:")
        });
        for key in [
            "kills",
            "damsels",
            "collect",
            "collect_counter",
            "collectCounter",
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
            "xmoney",
            "xdamsels",
            "crapsPoint",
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
            "favor",
            "kaliGift",
            "kaliPunish",
            "kali_gift",
            "kali_punish",
            "arrows",
            "darkness",
            "bloodLevel",
            "thiefLevel",
            "pending_damsel_kisses",
            "time",
            "xtime",
        ] {
            game.data.remove(key);
        }
        if reset_dead_run {
            // Player Step calls scrClearGlobals before routing an acknowledged
            // death to rHighscores. Mirror that whole run reset here as the
            // host's room-transition boundary, after the hub's world exists.
            game.clear_run_globals();
        }
    }
    if reset_tutorial_run {
        // The tutorial's manual xTITLE return calls scrClearGlobals before
        // setting these room-specific values. Match that full run reset here
        // because load_hub is where the destination room is assembled.
        game.clear_run_globals();
        game.flags.retain(|flag| !flag.starts_with("title_start:"));
        game.flags.insert("title_start:3".into());
        game.data.insert("message_timer".into(), 0.0);
        for key in ["mini1", "mini2", "mini3"] {
            game.data.insert(key.into(), 0.0);
        }
    }
}

fn start_flag(flags: &BTreeSet<String>, prefix: &str) -> Option<u8> {
    flags
        .iter()
        .find_map(|flag| flag.strip_prefix(prefix)?.parse().ok())
}

pub fn tick(game: &mut Game, _input: &InputFrame) {
    let Some(kind) = HubKind::active(game) else {
        // The authored tutorial also contains an oXStart-derived return door.
        // It uses the same portal input branch as the title and records rooms.
        if !game.dispatcher.running {
            player_portal_actions(game);
        }
        return;
    };
    let draw = match game.level_tick {
        0..=29 => 0.0,
        30..=59 => 1.0,
        60..=69 => 2.0,
        _ => 3.0,
    };
    let source_challenge_alarms = game.dispatcher.running
        && kind.challenge()
        && game.generation_revision == GenerationRevision::SourceClassicV2;
    if !source_challenge_alarms {
        game.data.insert("hub_draw_status".into(), draw);
    }
    match kind {
        HubKind::Title => {}
        HubKind::Scores => scores::step(game),
        challenge => challenges::step(game, challenge),
    }
    if !game.dispatcher.running {
        challenges::step_legacy_objects(game);
        player_portal_actions(game);
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "stars_alarm11_eager_tests.rs"]
mod stars_alarm11_eager_tests;
