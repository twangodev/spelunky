//! Shortcut progress and the Tunnel Man's transition-room donation input.

use std::collections::BTreeMap;

use crate::model::{Entity, Game, GameEvent, InputFrame, RunState};

/// A source-cost shortcut donation offered after an area boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TunnelOffer {
    pub stage: u8,
    pub remaining: u32,
    pub destination: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct TunnelStage(u8);

impl TunnelStage {
    const FIRST: Self = Self(1);
    const SECOND: Self = Self(2);
    const THIRD: Self = Self(3);
    const ACTOR_STAGE: &str = "tunnel_stage";
    const CAMPAIGN_STAGES: [(Self, &'static str, &'static str); 3] = [
        (Self::FIRST, "rTransition1x", "shortcut_5"),
        (Self::SECOND, "rTransition2x", "shortcut_9"),
        (Self::THIRD, "rTransition3x", "shortcut_13"),
    ];

    fn first_locked(game: &Game) -> Option<(Self, &'static str)> {
        Self::CAMPAIGN_STAGES
            .into_iter()
            .find(|(_, _, shortcut)| !game.flags.contains(*shortcut))
            .map(|(stage, room, _)| (stage, room))
    }

    fn next_offer(game: &Game) -> Option<Self> {
        let (stage, _) = Self::first_locked(game)?;
        (stage.boundary_level() == game.world.level).then_some(stage)
    }

    pub(crate) fn offer_for_room(game: &Game, room: &str) -> Option<Self> {
        let (stage, transition_room) = Self::first_locked(game)?;
        (transition_room == room).then_some(stage)
    }

    pub(crate) fn transition_room(destination: u32) -> Option<&'static str> {
        Self::CAMPAIGN_STAGES
            .into_iter()
            .find_map(|(stage, room, _)| (stage.destination() == destination).then_some(room))
    }

    pub(crate) fn is_shortcut_flag(flag: &str) -> bool {
        Self::CAMPAIGN_STAGES
            .into_iter()
            .any(|(_, _, shortcut)| flag == shortcut)
    }

    // Imported actors retain their numeric stage even outside the campaign table.
    pub(crate) fn from_actor(actor: &Entity) -> Self {
        Self(actor.value(Self::ACTOR_STAGE) as u8)
    }

    pub(crate) fn write_actor(self, actor: &mut Entity) {
        actor
            .data
            .insert(Self::ACTOR_STAGE.into(), f64::from(self.0));
    }

    pub(crate) fn number(self) -> u8 {
        self.0
    }

    fn boundary_level(self) -> u32 {
        u32::from(self.0) * 4
    }

    fn destination(self) -> u32 {
        self.boundary_level() + 1
    }

    pub(crate) fn maximum_cost(self) -> u32 {
        u32::from(self.0) * 100_000
    }

    pub(crate) fn progress_key(self) -> String {
        format!("tunnel{}_remaining", self.0)
    }

    pub(crate) fn legacy_progress_key(self) -> &'static str {
        if self == Self::SECOND {
            "tunnel2"
        } else {
            "tunnel1"
        }
    }

    pub(crate) fn raw_remaining(self, counters: &BTreeMap<String, f64>) -> f64 {
        counters
            .get(&self.progress_key())
            .copied()
            .unwrap_or_else(|| f64::from(self.maximum_cost()))
    }

    fn remaining(self, game: &Game) -> u32 {
        self.raw_remaining(&game.data)
            .clamp(0., f64::from(self.maximum_cost() + 1)) as u32
    }

    fn mark_first_encounter(self, game: &mut Game) {
        game.data
            .insert(self.progress_key(), f64::from(self.maximum_cost() + 1));
    }
}

pub(crate) fn reset_tunnel_balances(game: &mut Game) {
    TunnelStage::FIRST.mark_first_encounter(game);
    TunnelStage::SECOND.mark_first_encounter(game);
    game.data.remove(&TunnelStage::THIRD.progress_key());
}

pub(crate) fn campaign_shortcuts_allowed(game: &Game) -> bool {
    !["hub", "custom", "custom_level", "tutorial"]
        .iter()
        .any(|flag| game.flags.contains(*flag))
}

/// Inspect the source transition's offer without advancing the ended level.
pub fn tunnel_offer(game: &Game) -> Option<TunnelOffer> {
    let transition_cinematic = game.state == RunState::Ending
        && game.ending.as_ref().is_some_and(|ending| {
            ending.kind == crate::ending::EndingKind::Transition
                && ending.stage == crate::ending::EndingStage::Transition
        });
    if (game.state != RunState::Transition && !transition_cinematic)
        || !campaign_shortcuts_allowed(game)
    {
        return None;
    }
    let stage = TunnelStage::next_offer(game)?;
    let remaining = stage.remaining(game);
    // Classic's Transition Create consumes this reset-highscore sentinel and
    // skips creating Tunnel Man on that first encounter.
    if remaining > stage.maximum_cost() {
        return None;
    }
    Some(TunnelOffer {
        stage: stage.0,
        remaining,
        destination: stage.destination(),
    })
}

/// Model the source Transition-room Create when the host leaves its summary.
/// A reset highscore stores max+1 to suppress the first Tunnel Man encounter;
/// Classic decrements that marker before creating the next playable room.
pub(crate) fn consume_tunnel_first_encounter(game: &mut Game) {
    let Some((stage, _, _)) = TunnelStage::CAMPAIGN_STAGES
        .into_iter()
        .find(|(stage, _, _)| stage.boundary_level() == game.world.level)
    else {
        return;
    };
    let key = stage.progress_key();
    let maximum = f64::from(stage.maximum_cost());
    if game
        .data
        .get(&key)
        .is_some_and(|remaining| remaining.is_finite() && *remaining > maximum)
    {
        game.data.insert(key, maximum);
    }
}

pub(crate) fn apply_donation(game: &mut Game, stage: u8, requested: u32) -> u32 {
    let stage = TunnelStage(stage);
    let remaining = stage.remaining(game);
    // max+1 is the source's first-encounter marker, consumed by room Create
    // without spawning Tunnel Man. It is profile state, not a payable dollar.
    if remaining > stage.maximum_cost() {
        return 0;
    }
    let amount = requested.min(remaining).min(game.player.money);
    if amount == 0 {
        return 0;
    }
    game.player.money -= amount;
    game.data
        .insert(stage.progress_key(), f64::from(remaining - amount));
    if amount == remaining {
        // Classic reuses tunnel1 for the third tunnel after the second is
        // complete, initializing it to tunnel3Max + 1 so its first transition
        // encounter consumes the marker instead of creating Tunnel Man.
        if stage == TunnelStage::SECOND {
            TunnelStage::THIRD.mark_first_encounter(game);
        }
        game.flags
            .insert(format!("shortcut_{}", stage.destination()));
        game.events.push(GameEvent::Message(
            "THANKS! THE SHORTCUT IS COMPLETE!".into(),
        ));
    } else {
        game.events
            .push(GameEvent::Message("THANKS FOR THE DONATION!".into()));
    }
    amount
}

/// Pay only an eligible transition's offer, clamped to money and remaining cost.
/// Returns the amount actually paid; simulation, world and carried items stay intact.
pub fn donate_to_tunnel(game: &mut Game, amount: u32) -> u32 {
    let Some(offer) = tunnel_offer(game) else {
        return 0;
    };
    apply_donation(game, offer.stage, amount)
}

pub(crate) fn tunnel_step(game: &mut Game, input: &InputFrame) {
    if !campaign_shortcuts_allowed(game) {
        return;
    }
    let tunnel = game
        .world
        .entities
        .iter()
        .find(|e| e.alive && e.object == "oTunnelMan" && e.pos.distance(game.player.pos) < 32.)
        .map(|e| e.id);
    let Some(id) = tunnel else {
        return;
    };
    let Some(stage) = TunnelStage::next_offer(game) else {
        return;
    };
    let remaining = f64::from(stage.remaining(game));
    let entity = game.world.entity_mut(id).unwrap();
    let mut amount = entity.value("donate");
    // Preserve the 20-tick initial delay and 100-tick accelerated hold.
    let held = if input.up || input.down {
        entity.value("donation_hold") + 1.
    } else {
        0.
    };
    entity.data.insert("donation_hold".into(), held);
    if held > 20. {
        let delta = if held > 100. { 1000. } else { 100. };
        amount += if input.up { delta } else { -delta };
    }
    amount = amount.max(0.).min(remaining).min(game.player.money as f64);
    entity.data.insert("donate".into(), amount);
    if input.pay_pressed && amount > 0. {
        apply_donation(game, stage.0, amount as u32);
        game.world
            .entity_mut(id)
            .unwrap()
            .data
            .insert("donate".into(), 0.);
    }
}
