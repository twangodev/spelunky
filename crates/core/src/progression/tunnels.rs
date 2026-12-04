//! Shortcut progress and the Tunnel Man's transition-room donation input.

use crate::model::{Game, GameEvent, InputFrame, RunState};

/// A source-cost shortcut donation offered after an area boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TunnelOffer {
    pub stage: u8,
    pub remaining: u32,
    pub destination: u32,
}

#[derive(Clone, Copy)]
struct TunnelStage(u8);

impl TunnelStage {
    const THIRD: Self = Self(3);
    const SHORTCUTS: [(Self, &'static str); 3] = [
        (Self(1), "shortcut_5"),
        (Self(2), "shortcut_9"),
        (Self::THIRD, "shortcut_13"),
    ];

    fn next_offer(game: &Game) -> Option<Self> {
        let (stage, _) = Self::SHORTCUTS
            .into_iter()
            .find(|(_, shortcut)| !game.flags.contains(*shortcut))?;
        (stage.boundary_level() == game.world.level).then_some(stage)
    }

    fn boundary_level(self) -> u32 {
        u32::from(self.0) * 4
    }

    fn destination(self) -> u32 {
        self.boundary_level() + 1
    }

    fn maximum_cost(self) -> u32 {
        u32::from(self.0) * 100_000
    }

    fn progress_key(self) -> String {
        format!("tunnel{}_remaining", self.0)
    }

    fn remaining(self, game: &Game) -> u32 {
        let maximum = self.maximum_cost();
        game.data
            .get(&self.progress_key())
            .copied()
            .unwrap_or(f64::from(maximum))
            .clamp(0., f64::from(maximum + 1)) as u32
    }
}

fn campaign_shortcuts_allowed(game: &Game) -> bool {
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
    let Some((stage, _)) = TunnelStage::SHORTCUTS
        .into_iter()
        .find(|(stage, _)| stage.boundary_level() == game.world.level)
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
        if stage.0 == 2 {
            let third = TunnelStage::THIRD;
            game.data
                .insert(third.progress_key(), f64::from(third.maximum_cost() + 1));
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
