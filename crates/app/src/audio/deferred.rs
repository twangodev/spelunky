//! Browser playback gates shared with the platform-independent policy tests.

use super::assets::{AudioAsset, effect_assets};

pub(super) fn effect_assets_ready(mut is_terminal: impl FnMut(&'static str) -> bool) -> bool {
    effect_assets().all(|asset| is_terminal(asset.name))
}

pub(super) fn effect_preload_ready(
    preload_required: bool,
    context_available: bool,
    is_terminal: impl FnMut(&'static str) -> bool,
) -> bool {
    !preload_required || !context_available || effect_assets_ready(is_terminal)
}

pub(super) fn require_effect_preload_if_available(required: bool, context_available: bool) -> bool {
    required || context_available
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EffectSchedule {
    Immediate,
    Deferred,
}

pub(super) fn effect_schedule(
    context_available: bool,
    unlocked: bool,
    buffer_ready: bool,
    queue_empty: bool,
) -> EffectSchedule {
    if context_available && unlocked && buffer_ready && queue_empty {
        EffectSchedule::Immediate
    } else {
        EffectSchedule::Deferred
    }
}

pub(super) struct QueuedEffect {
    pub(super) asset: &'static AudioAsset,
    pub(super) position: f32,
    pub(super) requested_at_ms: f64,
}

pub(super) fn defer_effect(
    queue: &mut std::collections::VecDeque<QueuedEffect>,
    asset: &'static AudioAsset,
    position: f32,
    requested_at_ms: f64,
) {
    // Classic's loaded handle owns one voice, so a retrigger replaces its
    // pending voice and resets that voice's start time.
    queue.retain(|queued| queued.asset.name != asset.name);
    queue.push_back(QueuedEffect {
        asset,
        position,
        requested_at_ms,
    });
}

pub(super) fn pending_effect_offset(
    duration_seconds: f64,
    requested_at_ms: f64,
    now_ms: f64,
) -> Option<f64> {
    let elapsed_seconds = ((now_ms - requested_at_ms) / 1000.0).max(0.0);
    (elapsed_seconds.is_finite() && elapsed_seconds < duration_seconds).then_some(elapsed_seconds)
}

pub(super) fn resumed_unlock_state(previously_unlocked: bool, resume_succeeded: bool) -> bool {
    previously_unlocked || resume_succeeded
}
