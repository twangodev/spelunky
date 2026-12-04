//! Source run progression callbacks. Filesystem loading belongs to the host.

mod door_unlocks;
mod exits;
mod game_over;
mod revival;
mod room;
mod tunnels;

#[cfg(test)]
use crate::model::{Area, RunState, Vec2};
use crate::model::{Game, InputFrame};

pub(crate) use door_unlocks::{final_boss_step, gold_door_collision};
pub(crate) use exits::{player_actions, player_deposits, record_damsel_rescue};
pub use game_over::{GameOverDestination, GameOverState, acknowledge_game_over};
pub(crate) use revival::player_revival;
pub(crate) use room::{game_alarm, game_step, initialize_level, level_music_step};
pub use tunnels::{
    CAMPAIGN_TUNNELS, CampaignTunnel, TunnelOffer, donate_to_tunnel, payable_tunnel_balance,
    reset_tunnel_balances, reset_tunnel_profile, tunnel_offer, tunnel_shortcut_flag,
};
pub(crate) use tunnels::{
    TunnelStage, apply_donation, campaign_shortcuts_allowed, consume_tunnel_first_encounter,
    tunnel_step,
};

pub(crate) fn money_count_increment(remaining: u32) -> u32 {
    match remaining {
        1001.. => 1000,
        101.. => 100,
        _ => remaining,
    }
}

fn active_family_entities(game: &Game, family: &str) -> Vec<u64> {
    use crate::dispatcher::{self, Instance};

    dispatcher::descendant_instances(game, family)
        .into_iter()
        .filter_map(|instance| match instance {
            Instance::Entity(id) if dispatcher::is_active(game, instance) => Some(id),
            _ => None,
        })
        .collect()
}

/// Compatibility adapter for direct system callers. Game's authoritative
/// dispatcher calls the source event slices at their original boundaries.
pub fn tick(game: &mut Game, input: &InputFrame) {
    initialize_level(game);
    game_step(game, input);
    if game.generation_revision == crate::GenerationRevision::HistoricalV1 {
        final_boss_step(game, None);
    } else {
        crate::dispatcher::register_instances(game);
        for instance in crate::dispatcher::descendant_instances(game, "oFinalBoss") {
            if let crate::dispatcher::Instance::Entity(id) = instance {
                if crate::dispatcher::is_active(game, instance) {
                    final_boss_step(game, Some(id));
                }
            }
        }
    }
    player_actions(game, input);
    player_revival(game);
    player_deposits(game);
    door_unlocks::gold_door_collisions(game);
    tunnel_step(game, input);
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "udjat_cached_distance_tests.rs"]
mod udjat_cached_distance_tests;

#[cfg(test)]
#[path = "progression_exit_receiver_tests.rs"]
mod exit_receiver_tests;
