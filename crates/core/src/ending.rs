//! Source ending and inter-level cinematic controllers.
use crate::{
    items::collectibles::pay_pending_collection,
    model::{Game, InputFrame, RunState, Vec2},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

mod actors;
mod controller;
mod credits;
mod events;
mod rooms;
mod transition;

#[cfg(test)]
mod ball2_cached_distance_tests;
#[cfg(test)]
mod direct_transition_action_compatibility;
#[cfg(test)]
mod explicit_transition_direction_edge_tests;
#[cfg(test)]
mod tests;

use actors::spawn;
pub use events::tick;
pub(crate) use events::tick_with_normalized_input;
use rooms::enter;
pub use rooms::load_room;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EndingKind {
    Campaign,
    Custom,
    TitleCredits,
    Transition,
    HubPortal,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EndingStage {
    Exit,
    Chamber,
    Volcano,
    Landing,
    Transition,
    Summary,
    Credits,
    Complete,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EndingState {
    pub kind: EndingKind,
    pub stage: EndingStage,
    pub stage_tick: u64,
    pub draw_status: u8,
    pub money_count: u32,
    pub fade_level: f64,
    #[serde(default)]
    pub previous_fade_level: f64,
    pub fade_in: bool,
    pub fade_out: bool,
    pub credits_page: u8,
    pub source_time_ms: u64,
    pub shortcut_used: bool,
    pub bonus_awarded: bool,
    pub record_ready: bool,
    pub draw_loot: i8,
    pub is_loot: bool,
    pub is_kills: bool,
    pub level_time_ms: u64,
    pub completed_level: u32,
    pub completed_name: String,
    pub music: String,
    /// Source playMusic argument1; false requests one playback, not a loop.
    #[serde(default = "EndingState::default_music_looping")]
    pub music_looping: bool,
    #[serde(default)]
    pub portal: Option<crate::hub::HubPortal>,
    alarms: [i32; 12],
    actor_alarms: BTreeMap<u64, [i32; 12]>,
    #[serde(default)]
    animation_order: Vec<u64>,
    bonus_scheduled: bool,
    hurry_up: bool,
    draw_pos: Vec2,
    level_money: u32,
    pickup_item: String,
    scrolling: bool,
    scroll_started: bool,
    previous_up: bool,
    previous_down: bool,
    transition_tunnel: bool,
}
impl EndingState {
    fn default_music_looping() -> bool {
        true
    }
    pub fn level_money(&self) -> u32 {
        self.level_money
    }
    pub(crate) fn is_live_exit(&self) -> bool {
        self.stage == EndingStage::Exit && self.kind != EndingKind::TitleCredits
    }

    fn read_exit_times(&mut self, counters: &BTreeMap<String, f64>) {
        self.source_time_ms = source_time(counters, "time");
        self.level_time_ms = source_time(counters, "xtime");
    }

    fn advance_fade_out(&mut self) -> bool {
        if !self.fade_out {
            return false;
        }
        if self.fade_level < 1. {
            self.fade_level += 0.1;
            return false;
        }
        true
    }

    fn play_once(&mut self, game: &mut Game, track: &str) {
        self.music = track.into();
        self.music_looping = false;
        crate::music::play(game, track, false);
    }

    pub fn new(game: &Game, kind: EndingKind, stage: EndingStage) -> Self {
        Self {
            kind,
            stage,
            stage_tick: 0,
            draw_status: 0,
            money_count: 0,
            fade_level: 0.,
            previous_fade_level: 0.,
            fade_in: false,
            fade_out: false,
            credits_page: 0,
            source_time_ms: source_time(&game.data, "time"),
            shortcut_used: game.flags.contains("used_shortcut")
                || game.flags.contains("usedShortcut"),
            bonus_awarded: false,
            record_ready: false,
            draw_loot: -2,
            is_loot: false,
            is_kills: false,
            level_time_ms: source_time(&game.data, "xtime"),
            completed_level: game.world.level,
            completed_name: if game.flags.contains("custom") {
                game.world.name.clone()
            } else {
                String::new()
            },
            music: String::new(),
            music_looping: true,
            portal: None,
            alarms: [-1; 12],
            actor_alarms: BTreeMap::new(),
            animation_order: Vec::new(),
            bonus_scheduled: false,
            hurry_up: false,
            draw_pos: transition::LOOT_START,
            level_money: game.data.get("xmoney").copied().unwrap_or(0.).max(0.) as u32,
            pickup_item: game
                .player
                .held
                .and_then(|id| game.world.entity(id))
                .map(|entity| entity.object.as_str())
                .or_else(|| game.transition_carry())
                .unwrap_or_default()
                .to_owned(),
            scrolling: false,
            scroll_started: false,
            previous_up: false,
            previous_down: false,
            transition_tunnel: false,
        }
    }
}

fn source_time(counters: &BTreeMap<String, f64>, counter: &str) -> u64 {
    counters.get(counter).copied().unwrap_or(0.).max(0.) as u64
}

pub fn begin_exit(game: &mut Game, kind: EndingKind) {
    let ending = EndingState::new(game, kind, EndingStage::Exit);
    let sprite = selected_sprite(game, "sPExit", "sDamselExit", "sTunnelExit");
    game.player.set_sprite(sprite);
    game.player.set_image_speed(0.5);
    game.player.data.insert("active".into(), 0.);
    game.player.data.insert("depth".into(), 999.);
    game.player.invincible = 999;
    game.ending = Some(ending);
    game.state = RunState::Ending;
}
pub fn begin_hub_exit(game: &mut Game, portal: crate::hub::HubPortal) {
    begin_exit(game, EndingKind::HubPortal);
    game.ending.as_mut().unwrap().portal = Some(portal);
}
pub fn begin_custom(game: &mut Game) {
    if game
        .ending
        .as_ref()
        .is_some_and(|s| s.kind == EndingKind::Custom)
    {
        return;
    }
    let mut ending = EndingState::new(game, EndingKind::Custom, EndingStage::Summary);
    if let Some(previous) = &game.ending {
        ending.completed_name = previous.completed_name.clone();
        ending.completed_level = previous.completed_level;
        ending.source_time_ms = previous.source_time_ms;
        ending.level_time_ms = previous.level_time_ms;
        ending.shortcut_used = previous.shortcut_used;
        ending.pickup_item = previous.pickup_item.clone();
    }
    enter(game, &mut ending, EndingStage::Summary, "rEndCustom");
    game.ending = Some(ending);
    game.state = RunState::Ending;
}
pub fn begin_title_credits(game: &mut Game) {
    let mut ending = EndingState::new(game, EndingKind::TitleCredits, EndingStage::Exit);
    // Classic creates this actor during Player Step; the later resource-order
    // oPDummy5 Step moves it up immediately. Start at that end-of-tick position.
    let id = spawn(
        game,
        &mut ending,
        "oPDummy5",
        Vec2::new(game.player.pos.x, game.player.pos.y - 1.0),
    );
    let tunnel = crate::characters::selected(game) == crate::characters::Character::TunnelMan;
    let actor = game.world.entity_mut(id).unwrap();
    // The original has two independent ifs; the second else overwrites the
    // Damsel sprite. Preserve that source behavior in this title-only dummy.
    actor.sprite = if tunnel { "sTunnelClimb2" } else { "sClimbUp2" }.into();
    actor.vel.y = -1.;
    actor.data.insert("animation_speed".into(), 0.6);
    game.player.data.insert("hidden".into(), 1.);
    game.player.data.insert("active".into(), 0.);
    crate::dispatcher::destroy_player_instance(game);
    game.ending = Some(ending);
    game.state = RunState::Ending;
}
fn selected_sprite<'a>(
    game: &Game,
    explorer: &'a str,
    damsel: &'a str,
    tunnel: &'a str,
) -> &'a str {
    match crate::characters::selected(game) {
        crate::characters::Character::Explorer => explorer,
        crate::characters::Character::Damsel => damsel,
        crate::characters::Character::TunnelMan => tunnel,
    }
}

/// Called after the live room has completed its original Step events during
/// the player's exit animation. Keep its events, clocks and previous poses.
pub(crate) fn live_exit_step(game: &mut Game) {
    if let Some(s) = game.ending.as_mut().filter(|s| s.is_live_exit()) {
        s.stage_tick += 1;
        s.read_exit_times(&game.data);
    }
}

/// Source Animation End callback after the common engine animation phase has
/// advanced and wrapped the player's image_index exactly once.
pub(crate) fn player_animation_end(game: &mut Game) {
    let Some(mut s) = game.ending.take() else {
        return;
    };
    if !s.is_live_exit() {
        game.ending = Some(s);
        return;
    }
    pay_pending_collection(game);
    game.player.held = None;
    // Classic writes global.cleanSolids at the end of every Player Animation
    // End exit branch. Keep it before portal completion, which may return for
    // an in-place character change or hand control to a direct hub destination.
    game.data.insert("cleanSolids".into(), 1.0);
    if let Some(portal) = s.portal {
        if portal == crate::hub::HubPortal::End {
            // Classic xEND follows the shared exit animation directly into
            // rEnd; it is not a normal title-start portal.
            s.kind = EndingKind::Campaign;
        } else {
            crate::hub::complete_portal(game, portal);
            return;
        }
    }
    // oPlayer1 Animation End: the ordinary exit advances currLevel before
    // this callback, so City remains active until the level-16 transition.
    if s.kind == EndingKind::Transition && game.data.get("next_level") == Some(&16.) {
        game.flags.remove("city_of_gold");
        game.flags.remove("cityOfGold");
    }
    if game.flags.contains("editor_test") {
        // Classic Animation End clears run globals before returning a
        // testLevel session to rLevelEditor. Keep editor_test itself so the
        // host can route the transition to that editor.
        game.clear_run_globals();
        game.state = RunState::Transition;
        return;
    }
    if s.kind == EndingKind::Campaign {
        enter(game, &mut s, EndingStage::Chamber, "rEnd");
    } else {
        let room = transition::transition_room(game);
        enter(game, &mut s, EndingStage::Transition, room);
    }
    // Animation End replaces the departing, nonpersistent Player/Game with
    // the authored cinematic controller even if lava killed that player.
    // Keep global life/death consequences; this selects the new room's Step.
    game.state = RunState::Ending;
    game.ending = Some(s);
}

fn action(input: &InputFrame) -> bool {
    input.attack_pressed || input.start_pressed
}

fn finish(game: &mut Game, s: &mut EndingState) {
    s.stage = EndingStage::Complete;
    s.stage_tick = 0;
    s.music.clear();
    match s.kind {
        EndingKind::Campaign => {
            s.record_ready = true;
            game.state = RunState::Won;
            game.flags.insert("won".into());
            game.events.push(crate::model::GameEvent::Won);
        }
        EndingKind::Custom => game.state = RunState::Ending,
        EndingKind::TitleCredits => {
            game.flags.insert("app_exit_requested".into());
            game.state = RunState::Ending;
        }
        EndingKind::Transition => {
            game.state = RunState::Transition;
            game.flags.insert("transition_cinematic_complete".into());
        }
        EndingKind::HubPortal => {
            if let Some(portal) = s.portal {
                crate::hub::complete_portal(game, portal);
            }
        }
    }
}
