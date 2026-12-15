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
use native as backend;
#[cfg(target_arch = "wasm32")]
use web as backend;

pub use backend::Audio;

#[cfg(test)]
mod policy_tests;
#[cfg(test)]
mod tests;

use assets::{AssetKind, asset};
use mix::{pan, playback_rate, volume};

impl Default for Audio {
    fn default() -> Self {
        Self::new()
    }
}

impl Audio {
    pub fn play(&mut self, name: &str, position: f32) {
        self.play_resource(name, position, false);
    }

    /// Classic's idle check includes voices queued for browser decoding.
    pub fn play_if_idle(&mut self, name: &str, position: f32) {
        self.play_resource(name, position, true);
    }

    /// Source SS_SetSoundPan updates the single loaded voice for this handle.
    pub fn set_sound_pan(&mut self, name: &str, position: f32) {
        if let Some(asset) = asset(name) {
            let position = pan(position);
            self.mix.sound_pans.insert(asset.name, position);
            self.apply_pan(asset, position);
        }
    }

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
        self.mix.music_volume = volume(music);
        self.mix.effects_volume = volume(effects);
        self.refresh_volumes();
    }

    pub fn set_music_volume(&mut self, music: f32) {
        self.mix.music_volume = volume(music);
        let gain = self.mix.music_gain();
        for voice in self.music_voices() {
            voice.set_gain(gain);
        }
    }

    /// Classic's live effects slider changes the named sound resource only.
    pub fn set_effect_volume(&mut self, name: &str, effects: f32) {
        if let Some(asset) = asset(name)
            && asset.kind == AssetKind::Effect
        {
            let level = volume(effects);
            self.mix.effect_volume_overrides.insert(asset.name, level);
            for effect in &self.effects {
                if effect.asset.name == asset.name {
                    effect.set_gain(self.mix.resource_gain(asset));
                }
            }
        }
    }

    pub fn set_music_muted(&mut self, muted: bool) {
        if self.mix.music_muted != muted {
            self.mix.music_muted = muted;
            self.refresh_volumes();
        }
    }

    /// Source frequency changes also affect literal `playSound` music voices.
    pub fn set_source_music_frequency(&mut self, name: &str, hz: u32) {
        if hz != 0
            && let Some(asset) = asset(name)
        {
            self.mix.music_frequencies.insert(asset.name, hz);
            let rate = playback_rate(hz);
            for voice in self.music_voices() {
                if voice.asset.name == asset.name {
                    voice.set_rate(rate);
                }
            }
        }
    }

    fn music_voices(&self) -> impl Iterator<Item = &backend::Playback> {
        let literal_music = self
            .effects
            .iter()
            .filter(|voice| voice.asset.kind == AssetKind::Music);
        self.tracks.iter().chain(literal_music)
    }

    fn refresh_volumes(&self) {
        let gain = self.mix.music_gain();
        for track in &self.tracks {
            track.set_gain(gain);
        }
        for effect in &self.effects {
            effect.set_gain(self.mix.resource_gain(effect.asset));
        }
    }
}
