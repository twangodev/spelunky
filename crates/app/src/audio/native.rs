//! Rodio playback and the native output-device lifecycle.

use super::{
    assets::{asset, effect_assets, is_music_resource},
    mix::{PlaybackMix, VolumeScope, advance_fade, fade_step, pan, playback_rate},
};
use rodio::{Decoder, OutputStream, OutputStreamBuilder, Sink, Source};
use std::{collections::HashMap, io::Cursor, sync::Arc, time::Instant};

mod stereo;
use stereo::{PanGains, PanSource};

struct Track {
    name: &'static str,
    sink: Sink,
    pan: Arc<PanGains>,
    gain: f32,
    target: f32,
}
struct Effect {
    name: &'static str,
    sink: Sink,
    pan: Arc<PanGains>,
}
type NativeEffectSource = rodio::source::Buffered<Decoder<Cursor<&'static [u8]>>>;

fn native_effect_sources() -> &'static HashMap<&'static str, NativeEffectSource> {
    static SOURCES: std::sync::OnceLock<HashMap<&'static str, NativeEffectSource>> =
        std::sync::OnceLock::new();
    SOURCES.get_or_init(|| {
        effect_assets()
            .filter_map(|(name, bytes)| {
                let source = Decoder::try_from(Cursor::new(bytes)).ok()?.buffered();
                // Decode the full effect once before the first play. Clones
                // share Rodio's immutable sample spans and start at frame 0.
                let cached = source.clone();
                let mut decode = source;
                while decode.next().is_some() {}
                Some((name, cached))
            })
            .collect()
    })
}

pub struct Audio {
    stream: Option<OutputStream>,
    effects: Vec<Effect>,
    tracks: Vec<Track>,
    current: Option<&'static str>,
    mix: PlaybackMix,
    paused: bool,
    last_update: Instant,
}
impl Default for Audio {
    fn default() -> Self {
        Self::new()
    }
}
impl Audio {
    pub fn new() -> Self {
        // Classic's SS_LoadSound mode 0 loads WAV effects into memory at
        // startup. Keep OGG music on the streaming path below.
        let _ = native_effect_sources();
        let stream = OutputStreamBuilder::open_default_stream()
            .ok()
            .map(|mut stream| {
                stream.log_on_drop(false);
                stream
            });
        Self {
            stream,
            effects: Vec::new(),
            tracks: Vec::new(),
            current: None,
            mix: PlaybackMix::default(),
            paused: false,
            last_update: Instant::now(),
        }
    }
    /// Stop active playback and release the native output device.
    pub fn shutdown(&mut self) {
        self.paused = true;
        self.stop_music();
        for effect in self.effects.drain(..) {
            effect.sink.stop();
        }
        self.stream.take();
    }
    pub fn unlock(&mut self) {}
    pub fn sfx_preload_ready(&self) -> bool {
        let _ = native_effect_sources();
        true
    }
    pub fn play(&mut self, name: &str, position: f32) {
        let Some(mixer) = self.stream.as_ref().map(|stream| stream.mixer().clone()) else {
            return;
        };
        self.play_with_mixer(&mixer, name, position, false);
    }
    /// Source `SS_IsSoundPlaying` gate, based on actual mixer completion.
    pub fn play_if_idle(&mut self, name: &str, position: f32) {
        let Some(mixer) = self.stream.as_ref().map(|stream| stream.mixer().clone()) else {
            return;
        };
        self.play_with_mixer(&mixer, name, position, true);
    }
    fn play_with_mixer(
        &mut self,
        mixer: &rodio::mixer::Mixer,
        name: &str,
        position: f32,
        only_if_idle: bool,
    ) {
        if self.paused {
            return;
        }
        self.effects.retain(|effect| !effect.sink.empty());
        let Some((name, bytes)) = asset(name) else {
            return;
        };
        if only_if_idle
            && (self.effects.iter().any(|effect| effect.name == name)
                || self
                    .tracks
                    .iter()
                    .any(|track| track.name == name && !track.sink.empty()))
        {
            return;
        }
        if !only_if_idle {
            self.stop_effect_voices(name);
            self.stop_named_track(name);
        }
        let source = if is_music_resource(name) {
            None
        } else {
            native_effect_sources().get(name).cloned()
        };
        if !is_music_resource(name) && source.is_none() {
            return;
        }
        let position = self.mix.position(name, pan(position));
        let pan = PanGains::new(position);
        let sink = Sink::connect_new(mixer);
        sink.set_volume(self.mix.resource_gain(name));
        if is_music_resource(name) {
            sink.set_speed(self.mix.playback_rate(name));
        }
        if let Some(source) = source {
            sink.append(PanSource::new(source, pan.clone()));
        } else if let Ok(source) = Decoder::try_from(Cursor::new(bytes)) {
            sink.append(PanSource::new(source, pan.clone()));
        }
        self.effects.push(Effect { name, sink, pan });
    }
    fn stop_effect_voices(&mut self, name: &'static str) {
        self.effects.retain(|effect| {
            if effect.name == name {
                effect.sink.stop();
                false
            } else {
                true
            }
        });
    }
    fn stop_named_track(&mut self, name: &'static str) {
        self.tracks.retain(|track| {
            if track.name == name {
                track.sink.stop();
                false
            } else {
                true
            }
        });
        if self.current == Some(name) {
            self.current = None;
        }
    }
    /// Stop the named loaded resource across both playback paths.
    pub fn stop_sound(&mut self, name: &str) {
        let Some((name, _)) = asset(name) else {
            return;
        };
        self.stop_effect_voices(name);
        self.stop_named_track(name);
    }
    /// Source SS_SetSoundPan updates the single loaded voice for this handle.
    pub fn set_sound_pan(&mut self, name: &str, position: f32) {
        if let Some((name, _)) = asset(name) {
            let position = self.mix.set_position(name, position);
            for effect in &self.effects {
                if effect.name == name {
                    effect.pan.set(position);
                }
            }
            for track in &self.tracks {
                if track.name == name {
                    track.pan.set(position);
                }
            }
        }
    }
    /// Apply a positive source frequency only to matching music tracks,
    /// including the next start. Zero is outside this bounded contract.
    pub fn set_music_frequency(&mut self, name: &str, hz: u32) {
        let Some((name, _)) = asset(name) else {
            return;
        };
        if hz == 0 {
            return;
        }
        self.mix.set_frequency(name, hz);
        for track in &self.tracks {
            if track.name == name {
                track.sink.set_speed(playback_rate(hz));
            }
        }
    }
    /// Source named-resource setting also owns literal music playSound voices.
    pub fn set_source_music_frequency(&mut self, name: &str, hz: u32) {
        let Some((name, _)) = asset(name) else {
            return;
        };
        if hz == 0 {
            return;
        }
        self.set_music_frequency(name, hz);
        for effect in &self.effects {
            if effect.name == name && is_music_resource(name) {
                effect.sink.set_speed(playback_rate(hz));
            }
        }
    }
    /// An actual source producer, distinct from presentation polling.
    pub fn source_music(&mut self, name: &str, looping: bool, if_idle: bool) {
        let Some(mixer) = self.stream.as_ref().map(|stream| stream.mixer().clone()) else {
            return;
        };
        self.source_music_with_mixer(&mixer, name, looping, if_idle);
    }
    fn source_music_with_mixer(
        &mut self,
        mixer: &rodio::mixer::Mixer,
        name: &str,
        looping: bool,
        if_idle: bool,
    ) {
        let Some((name, _)) = asset(name) else {
            return;
        };
        if !if_idle {
            // Source literal playSound ignores its second argument.
            self.play_with_mixer(mixer, name, 0.0, false);
            return;
        }
        if self
            .effects
            .iter()
            .any(|effect| effect.name == name && !effect.sink.empty())
            || self
                .tracks
                .iter()
                .any(|track| track.name == name && !track.sink.empty())
        {
            return;
        }
        if self.current == Some(name) {
            self.current = None;
        }
        self.music_with_mixer_policy(mixer, name, looping, false);
    }
    /// Empty name fades out. Repeating a selection never restarts a completed one-shot.
    pub fn music(&mut self, name: &str, looping: bool) {
        if name.is_empty() {
            self.current = None;
            for track in &mut self.tracks {
                track.target = 0.0;
            }
            return;
        }
        let Some(mixer) = self.stream.as_ref().map(|stream| stream.mixer().clone()) else {
            return;
        };
        self.music_with_mixer(&mixer, name, looping);
    }
    fn music_with_mixer(&mut self, mixer: &rodio::mixer::Mixer, name: &str, looping: bool) {
        self.music_with_mixer_policy(mixer, name, looping, true);
    }
    fn music_with_mixer_policy(
        &mut self,
        mixer: &rodio::mixer::Mixer,
        name: &str,
        looping: bool,
        fade_in: bool,
    ) {
        let Some((name, bytes)) = asset(name) else {
            return;
        };
        if self.current == Some(name) {
            return;
        }
        if looping {
            // Vorbis can expose an initial empty span. Source::repeat_infinite
            // buffers that span as EOF; the decoder loop reads through it
            // and rewinds the seekable embedded clip after real EOF.
            let Ok(source) = Decoder::builder()
                .with_data(Cursor::new(bytes))
                .with_byte_len(bytes.len() as u64)
                .with_seekable(true)
                .build_looped()
            else {
                return;
            };
            self.start_music_source_policy(mixer, name, source, fade_in);
        } else {
            let Ok(source) = Decoder::try_from(Cursor::new(bytes)) else {
                return;
            };
            self.start_music_source_policy(mixer, name, source, fade_in);
        }
    }
    fn start_music_source<S>(&mut self, mixer: &rodio::mixer::Mixer, name: &'static str, source: S)
    where
        S: Source<Item = f32> + Send + 'static,
    {
        self.start_music_source_policy(mixer, name, source, true);
    }
    fn start_music_source_policy<S>(
        &mut self,
        mixer: &rodio::mixer::Mixer,
        name: &'static str,
        source: S,
        fade_in: bool,
    ) where
        S: Source<Item = f32> + Send + 'static,
    {
        if fade_in {
            for track in &mut self.tracks {
                track.target = 0.0;
            }
        }
        // Rapid transitions should not accumulate an unbounded number of decoders.
        while self.tracks.len() >= 3 {
            self.tracks.remove(0).sink.stop();
        }
        let sink = Sink::connect_new(mixer);
        sink.set_speed(self.mix.playback_rate(name));
        let gain = if fade_in { 0.0 } else { 1.0 };
        sink.set_volume(gain * self.mix.music_gain());
        let position = self.mix.position(name, 0.0);
        let pan = PanGains::new(position);
        sink.append(PanSource::new(source, pan.clone()));
        if self.paused {
            sink.pause();
        }
        self.tracks.push(Track {
            name,
            sink,
            pan,
            gain,
            target: 1.0,
        });
        self.current = Some(name);
    }
    /// Source `stopAllMusic`: stop every track immediately, including any
    /// outgoing crossfade. Effects, pause state, and volume are unaffected.
    pub fn stop_music(&mut self) {
        self.current = None;
        for track in self.tracks.drain(..) {
            track.sink.stop();
        }
    }
    pub fn set_volumes(&mut self, music: f32, effects: f32) {
        self.mix.set_volumes(music, effects);
        self.refresh_playback_volumes(VolumeScope::AllVoices);
    }
    fn refresh_playback_volumes(&self, scope: VolumeScope) {
        for track in &self.tracks {
            track.sink.set_volume(track.gain * self.mix.music_gain());
        }
        for effect in &self.effects {
            if scope.includes_effect(effect.name) {
                effect.sink.set_volume(self.mix.resource_gain(effect.name));
            }
        }
    }
    pub fn set_music_volume(&mut self, music: f32) {
        self.mix.set_music_volume(music);
        self.refresh_playback_volumes(VolumeScope::MusicVoices);
    }
    /// Classic's live effects slider changes the named sound resource only.
    pub fn set_effect_volume(&mut self, name: &str, effects: f32) {
        let Some((name, _)) = asset(name) else {
            return;
        };
        if is_music_resource(name) {
            return;
        }
        self.mix.set_effect_volume(name, effects);
        for effect in &self.effects {
            if effect.name == name {
                effect.sink.set_volume(self.mix.resource_gain(name));
            }
        }
    }
    /// Mute only music resources while preserving their playback clocks and
    /// leaving ordinary sound effects audible. Used by the in-game menu.
    pub fn set_music_muted(&mut self, muted: bool) {
        if !self.mix.set_music_muted(muted) {
            return;
        }
        self.refresh_playback_volumes(VolumeScope::AllVoices);
    }
    pub fn pause(&mut self, paused: bool) {
        self.paused = paused;
        self.last_update = Instant::now();
        for track in &self.tracks {
            if paused {
                track.sink.pause();
            } else {
                track.sink.play();
            }
        }
        for effect in &self.effects {
            if paused {
                effect.sink.pause();
            } else {
                effect.sink.play();
            }
        }
    }
    pub fn update(&mut self) {
        let now = Instant::now();
        let delta = now.duration_since(self.last_update).as_secs_f64();
        self.last_update = now;
        self.effects.retain(|effect| !effect.sink.empty());
        if self.paused {
            return;
        }
        let step = fade_step(delta);
        for track in &mut self.tracks {
            track.gain = advance_fade(track.gain, track.target, step);
            track.sink.set_volume(track.gain * self.mix.music_gain());
        }
        self.tracks.retain(|track| {
            let keep = track.target > 0.0 || track.gain > 0.0;
            if !keep {
                track.sink.stop();
            }
            keep
        });
    }
}

#[cfg(test)]
mod tests;
