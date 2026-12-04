//! Classic mixer settings and DirectSound gain and pan curves.

use super::assets::{AssetKind, AudioAsset};
use std::collections::HashMap;

const CROSSFADE_SECONDS: f64 = 0.35;
const DEFAULT_MUSIC_HZ: u32 = 44_100;

#[derive(Clone, Copy)]
pub(super) enum VolumeScope {
    AllVoices,
    MusicVoices,
    NamedEffect(&'static str),
}

impl VolumeScope {
    pub(super) fn includes_tracks(self) -> bool {
        !matches!(self, Self::NamedEffect(_))
    }

    pub(super) fn includes_effect(self, asset: &AudioAsset) -> bool {
        match self {
            Self::AllVoices => true,
            Self::MusicVoices => asset.kind == AssetKind::Music,
            Self::NamedEffect(effect) => effect == asset.name,
        }
    }
}

/// Source settings belong to the loaded resource and outlive its voices.
pub(super) struct PlaybackMix {
    pub(super) music_volume: f32,
    pub(super) effects_volume: f32,
    pub(super) music_muted: bool,
    pub(super) sound_pans: HashMap<&'static str, f32>,
    effect_volume_overrides: HashMap<&'static str, f32>,
    pub(super) music_frequencies: HashMap<&'static str, u32>,
}

impl Default for PlaybackMix {
    fn default() -> Self {
        Self {
            music_volume: 0.65,
            effects_volume: 0.8,
            music_muted: false,
            sound_pans: HashMap::new(),
            effect_volume_overrides: HashMap::new(),
            music_frequencies: HashMap::new(),
        }
    }
}

impl PlaybackMix {
    pub(super) fn set_volumes(&mut self, music: f32, effects: f32) {
        self.music_volume = volume(music);
        self.effects_volume = volume(effects);
    }

    pub(super) fn set_music_volume(&mut self, music: f32) {
        self.music_volume = volume(music);
    }

    pub(super) fn set_music_muted(&mut self, muted: bool) -> bool {
        let changed = self.music_muted != muted;
        self.music_muted = muted;
        changed
    }

    pub(super) fn music_gain(&self) -> f32 {
        music_gain(self.music_volume, self.music_muted)
    }

    pub(super) fn resource_gain(&self, asset: &AudioAsset) -> f32 {
        source_volume_gain(resource_volume_with_override(
            asset.kind,
            self.music_volume,
            self.effects_volume,
            self.music_muted,
            self.effect_volume_overrides.get(asset.name).copied(),
        ))
    }

    pub(super) fn set_effect_volume(&mut self, name: &'static str, effects: f32) {
        self.effect_volume_overrides.insert(name, volume(effects));
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn web_effect_gain(&self, asset: &AudioAsset, position: f32) -> f32 {
        let (_, pan_gain) = web_panner_controls(position);
        self.resource_gain(asset) * pan_gain
    }

    pub(super) fn position(&self, name: &str, fallback: f32) -> f32 {
        self.sound_pans.get(name).copied().unwrap_or(fallback)
    }

    pub(super) fn set_position(&mut self, name: &'static str, position: f32) -> f32 {
        let position = pan(position);
        self.sound_pans.insert(name, position);
        position
    }

    pub(super) fn set_frequency(&mut self, name: &'static str, hz: u32) {
        self.music_frequencies.insert(name, hz);
    }

    pub(super) fn frequency(&self, name: &str) -> u32 {
        self.music_frequencies
            .get(name)
            .copied()
            .unwrap_or(DEFAULT_MUSIC_HZ)
    }

    pub(super) fn playback_rate(&self, name: &str) -> f32 {
        playback_rate(self.frequency(name))
    }
}

pub(super) fn playback_rate(hz: u32) -> f32 {
    hz as f32 / DEFAULT_MUSIC_HZ as f32
}

pub(super) fn fade_step(delta_seconds: f64) -> f32 {
    (delta_seconds / CROSSFADE_SECONDS) as f32
}

pub(super) fn advance_fade(gain: f32, target: f32, step: f32) -> f32 {
    if target > gain {
        (gain + step).min(target)
    } else {
        (gain - step).max(target)
    }
}

pub(super) fn volume(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}
pub(super) fn source_volume_gain(value: f32) -> f32 {
    let value = volume(value);
    if value == 0.0 {
        0.0
    } else {
        // Classic passes (10000 * value) - 10000 to DirectSound, where volume
        // is hundredths of a decibel. Convert that attenuation to linear gain.
        10.0_f32.powf((value - 1.0) * 5.0)
    }
}
pub(super) fn pan(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}
pub(super) fn source_pan_gains(value: f32) -> [f32; 2] {
    let value = pan(value);
    let attenuated = 10.0_f32.powf(-5.0 * value.abs());
    if value < 0.0 {
        [1.0, attenuated]
    } else {
        [attenuated, 1.0]
    }
}

#[cfg(any(test, target_arch = "wasm32"))]
/// Map Classic's dB pan curve onto Web Audio's equal-power panner plus gain.
pub(super) fn web_panner_controls(value: f32) -> (f32, f32) {
    let [left, right] = source_pan_gains(value);
    let angle = right.atan2(left);
    let left_equal_power = angle.cos();
    let right_equal_power = angle.sin();
    let compensation = 1.0 / left_equal_power.max(right_equal_power);
    let panner_position = angle * (4.0 / std::f32::consts::PI) - 1.0;
    (panner_position, compensation)
}

fn effective_music_volume(music: f32, music_muted: bool) -> f32 {
    if music_muted { 0.0 } else { music }
}

pub(super) fn music_gain(music: f32, music_muted: bool) -> f32 {
    source_volume_gain(effective_music_volume(music, music_muted))
}

#[cfg(test)]
pub(super) fn resource_volume(kind: AssetKind, music: f32, effects: f32, music_muted: bool) -> f32 {
    resource_volume_with_override(kind, music, effects, music_muted, None)
}

pub(super) fn resource_volume_with_override(
    kind: AssetKind,
    music: f32,
    effects: f32,
    music_muted: bool,
    effect_override: Option<f32>,
) -> f32 {
    match kind {
        AssetKind::Music => effective_music_volume(music, music_muted),
        AssetKind::Effect => effect_override.unwrap_or(effects),
    }
}
