//! Classic mixer settings and DirectSound gain and pan curves.

use super::assets::{AssetKind, AudioAsset};
use std::collections::HashMap;

const DEFAULT_MUSIC_HZ: u32 = 44_100;

/// Source settings belong to the loaded resource and outlive its voices.
#[derive(better_default::Default)]
pub(super) struct PlaybackMix {
    #[default(0.65)]
    pub(super) music_volume: f32,
    #[default(0.8)]
    pub(super) effects_volume: f32,
    pub(super) music_muted: bool,
    pub(super) sound_pans: HashMap<&'static str, f32>,
    pub(super) effect_volume_overrides: HashMap<&'static str, f32>,
    pub(super) music_frequencies: HashMap<&'static str, u32>,
}

impl PlaybackMix {
    fn effective_music_volume(&self) -> f32 {
        if self.music_muted {
            0.0
        } else {
            self.music_volume
        }
    }

    pub(super) fn music_gain(&self) -> f32 {
        source_volume_gain(self.effective_music_volume())
    }

    pub(super) fn resource_volume(&self, asset: &AudioAsset) -> f32 {
        match asset.kind {
            AssetKind::Music => self.effective_music_volume(),
            AssetKind::Effect => self
                .effect_volume_overrides
                .get(asset.name)
                .copied()
                .unwrap_or(self.effects_volume),
        }
    }

    pub(super) fn resource_gain(&self, asset: &AudioAsset) -> f32 {
        source_volume_gain(self.resource_volume(asset))
    }

    pub(super) fn position(&self, name: &str, fallback: f32) -> f32 {
        self.sound_pans.get(name).copied().unwrap_or(fallback)
    }

    pub(super) fn playback_rate(&self, name: &str) -> f32 {
        let hz = self
            .music_frequencies
            .get(name)
            .copied()
            .unwrap_or(DEFAULT_MUSIC_HZ);
        playback_rate(hz)
    }
}

pub(super) fn playback_rate(hz: u32) -> f32 {
    hz as f32 / DEFAULT_MUSIC_HZ as f32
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
