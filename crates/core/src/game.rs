//! Advance the fixed simulation tick and expose deterministic state readback.

use crate::{
    Game, GenerationRevision, HISTORICAL_SIMULATION_VERSION, InputFrame, PlayerState, RunState,
    SIMULATION_VERSION, characters, dispatcher, ending, items, opening,
};

mod campaign;
mod input_history;
mod rooms;
pub(crate) mod run_globals;
mod view;

pub(crate) use rooms::{clear_level_layout_flags, set_custom_exit_target, set_transition_carry};

#[cfg(test)]
use crate::*;
#[cfg(test)]
use campaign::campaign_level_type;

#[cfg(test)]
std::thread_local! {
    static CAMPAIGN_ROOM_CREATE_HEALTH: std::cell::Cell<Option<(u32, f64)>> =
        const { std::cell::Cell::new(None) };
}

impl Game {
    pub(crate) fn player_is_dead(&self) -> bool {
        self.player.state == PlayerState::Dead || self.state == RunState::Dead
    }

    pub(crate) fn player_is_incapacitated(&self) -> bool {
        self.player_is_dead() || self.player.is_stunned()
    }

    pub(crate) fn player_can_act(&self) -> bool {
        self.player.controller_active() && !self.player_is_incapacitated()
    }

    /// Advance exactly one original 1/30-second tick.
    pub fn step(&mut self, input: &InputFrame) {
        let input = &self.normalize_input_edges(input);
        self.capture_render_history();
        if self.opening.is_some() {
            opening::tick(self, input);
            return;
        }
        let live_exit = self
            .ending
            .as_ref()
            .is_some_and(ending::EndingState::is_live_exit);
        if self.state == RunState::Ending && !live_exit {
            ending::tick_with_normalized_input(self, input);
            return;
        }
        if !matches!(self.state, RunState::Playing | RunState::Dead) && !live_exit {
            return;
        }
        if self.flags.contains("hub_title") || self.flags.contains("hub_scores") {
            self.player.health = if characters::selected(self) == characters::Character::TunnelMan {
                2.0
            } else {
                4.0
            };
            if self.state == RunState::Dead {
                self.state = RunState::Playing;
                self.data.remove("death_ticks");
            }
            if self.player.state == PlayerState::Dead {
                self.player.state = PlayerState::Falling;
            }
        }
        self.events.clear();
        self.flags.remove("render_discontinuity");
        items::explosives::migrate_legacy_stash(self);
        dispatcher::step(self, input);
        self.update_frame_cameras();
    }

    pub fn simulation_version(&self) -> u32 {
        match self.generation_revision {
            GenerationRevision::HistoricalV1 => HISTORICAL_SIMULATION_VERSION,
            GenerationRevision::SourceClassicV2 => SIMULATION_VERSION,
        }
    }

    /// Stable replay digest of the serialized authoritative state.
    pub fn state_hash(&self) -> u64 {
        serde_json::to_vec(self)
            .expect("finite game state")
            .into_iter()
            .fold(0xcbf29ce484222325, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
            })
    }

    /// Classic's recorded clock adds room_speed (30) per live level tick,
    /// then floors the accumulated source units by 1000 at record time.
    pub fn source_elapsed_ms(&self) -> u64 {
        self.ending
            .as_ref()
            .filter(|ending| ending.stage != crate::ending::EndingStage::Exit)
            .map(|ending| ending.source_time_ms)
            .unwrap_or_else(|| self.data.get("time").copied().unwrap_or(0.).max(0.) as u64)
    }

    pub fn source_elapsed_seconds(&self) -> u64 {
        self.source_elapsed_ms() / 1000
    }
}

#[cfg(test)]
mod damsel_room_end_order_tests;

#[cfg(test)]
mod classic_score_eligibility_tests;

#[cfg(test)]
mod scores_hub_terminal_entry_tests;

#[cfg(test)]
mod campaign_cemetery_runtime_flag_tests;

#[cfg(test)]
mod source_probability_global_tests;

#[cfg(test)]
#[path = "source_gold_chance_tests.rs"]
mod source_gold_chance_tests;

#[cfg(test)]
mod boss_terrain_spectacles_context_tests;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod source_room_entry_tests;

#[cfg(test)]
mod jungle_version_contract_tests;

#[cfg(test)]
#[path = "jungle_public_contract_tests.rs"]
mod jungle_public_contract_tests;

#[cfg(test)]
#[path = "selectors_public_tests.rs"]
mod selectors_public_tests;

// Exercise admitted action frames while the Player callback is skipped.
#[cfg(test)]
mod admitted_action_frame_controls;

#[cfg(test)]
mod public_action_entry_compatibility;
