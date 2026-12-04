//! Embedded Classic audio with nonfatal native and browser backends.

mod assets;
#[cfg(any(test, target_arch = "wasm32"))]
mod deferred;
mod mix;

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(target_arch = "wasm32")]
mod web;

#[cfg(not(target_arch = "wasm32"))]
pub use native::Audio;
#[cfg(target_arch = "wasm32")]
pub use web::Audio;

#[cfg(test)]
mod policy_tests;
#[cfg(test)]
mod tests;

use assets::{AssetKind, asset};
use mix::{VolumeScope, playback_rate};

impl Audio {
    /// Source stopAllMusic addresses named resources, including literal
    /// playSound(musTitle) voices. `stop_music` remains lane-local for host
    /// transitions that do not represent a source stopAllMusic call.
    pub fn stop_all_music(&mut self) {
        self.stop_music();
        for name in spelunky_core::music::RESOURCES {
            self.stop_sound(name);
        }
    }

    pub fn set_volumes(&mut self, music: f32, effects: f32) {
        self.mix.set_volumes(music, effects);
        self.refresh_playback_volumes(VolumeScope::AllVoices);
    }

    pub fn set_music_volume(&mut self, music: f32) {
        self.mix.set_music_volume(music);
        self.refresh_playback_volumes(VolumeScope::MusicVoices);
    }

    /// Classic's live effects slider changes the named sound resource only.
    pub fn set_effect_volume(&mut self, name: &str, effects: f32) {
        let Some(asset) = asset(name) else {
            return;
        };
        if asset.kind == AssetKind::Effect {
            self.mix.set_effect_volume(asset.name, effects);
            self.refresh_playback_volumes(VolumeScope::NamedEffect(asset.name));
        }
    }

    pub fn set_music_muted(&mut self, muted: bool) {
        if self.mix.set_music_muted(muted) {
            self.refresh_playback_volumes(VolumeScope::AllVoices);
        }
    }

    #[cfg(test)]
    fn set_music_frequency(&mut self, name: &str, hz: u32) {
        self.set_resource_frequency(name, hz, false);
    }

    /// Source frequency changes also affect literal `playSound` music voices.
    pub fn set_source_music_frequency(&mut self, name: &str, hz: u32) {
        self.set_resource_frequency(name, hz, true);
    }

    fn set_resource_frequency(&mut self, name: &str, hz: u32, include_literal_music: bool) {
        let Some(asset) = asset(name) else {
            return;
        };
        if hz == 0 {
            return;
        }
        self.mix.set_frequency(asset.name, hz);
        self.apply_music_rate(
            asset.name,
            playback_rate(hz),
            include_literal_music && asset.kind == AssetKind::Music,
        );
    }
}
