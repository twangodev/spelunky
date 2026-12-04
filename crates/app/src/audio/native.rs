//! Rodio playback and the native output-device lifecycle.

use super::{
    assets::{AssetKind, AudioAsset, asset, effect_assets},
    mix::{PlaybackMix, VolumeScope, pan},
};
use rodio::{Decoder, OutputStream, OutputStreamBuilder, Sink, Source};
use std::{collections::HashMap, io::Cursor, sync::Arc};

mod stereo;
use stereo::{PanGains, PanSource};

struct Track {
    name: &'static str,
    sink: Sink,
    pan: Arc<PanGains>,
}
struct Effect {
    asset: &'static AudioAsset,
    sink: Sink,
    pan: Arc<PanGains>,
}
type NativeEffectSource = rodio::source::Buffered<Decoder<Cursor<&'static [u8]>>>;

fn native_effect_sources() -> &'static HashMap<&'static str, NativeEffectSource> {
    static SOURCES: std::sync::OnceLock<HashMap<&'static str, NativeEffectSource>> =
        std::sync::OnceLock::new();
    SOURCES.get_or_init(|| {
        effect_assets()
            .filter_map(|asset| {
                let source = Decoder::try_from(Cursor::new(asset.bytes)).ok()?.buffered();
                // Decode the full effect once before the first play. Clones
                // share Rodio's immutable sample spans and start at frame 0.
                let cached = source.clone();
                let mut decode = source;
                while decode.next().is_some() {}
                Some((asset.name, cached))
            })
            .collect()
    })
}

pub struct Audio {
    stream: Option<OutputStream>,
    effects: Vec<Effect>,
    tracks: Vec<Track>,
    pub(super) mix: PlaybackMix,
    paused: bool,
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
            mix: PlaybackMix::default(),
            paused: false,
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
        let Some(asset) = asset(name) else {
            return;
        };
        let name = asset.name;
        if only_if_idle
            && (self.effects.iter().any(|effect| effect.asset.name == name)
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
        let is_music = asset.kind == AssetKind::Music;
        let source = if is_music {
            None
        } else {
            native_effect_sources().get(name).cloned()
        };
        if !is_music && source.is_none() {
            return;
        }
        let position = self.mix.position(name, pan(position));
        let pan = PanGains::new(position);
        let sink = Sink::connect_new(mixer);
        sink.set_volume(self.mix.resource_gain(asset));
        if is_music {
            sink.set_speed(self.mix.playback_rate(name));
        }
        if let Some(source) = source {
            sink.append(PanSource::new(source, pan.clone()));
        } else if let Ok(source) = Decoder::try_from(Cursor::new(asset.bytes)) {
            sink.append(PanSource::new(source, pan.clone()));
        }
        self.effects.push(Effect { asset, sink, pan });
    }
    fn stop_effect_voices(&mut self, name: &'static str) {
        self.effects.retain(|effect| {
            if effect.asset.name == name {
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
    }
    /// Stop the named loaded resource across both playback paths.
    pub fn stop_sound(&mut self, name: &str) {
        let Some(asset) = asset(name) else {
            return;
        };
        self.stop_effect_voices(asset.name);
        self.stop_named_track(asset.name);
    }
    /// Source SS_SetSoundPan updates the single loaded voice for this handle.
    pub fn set_sound_pan(&mut self, name: &str, position: f32) {
        if let Some(asset) = asset(name) {
            let name = asset.name;
            let position = self.mix.set_position(name, position);
            for effect in &self.effects {
                if effect.asset.name == name {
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
    pub(super) fn apply_music_rate(&self, name: &str, rate: f32, include_literal_music: bool) {
        for track in &self.tracks {
            if track.name == name {
                track.sink.set_speed(rate);
            }
        }
        if include_literal_music {
            for effect in &self.effects {
                if effect.asset.name == name {
                    effect.sink.set_speed(rate);
                }
            }
        }
    }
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
        let Some(asset) = asset(name) else {
            return;
        };
        let name = asset.name;
        if !if_idle {
            // Source literal playSound ignores its second argument.
            self.play_with_mixer(mixer, name, 0.0, false);
            return;
        }
        if self
            .effects
            .iter()
            .any(|effect| effect.asset.name == name && !effect.sink.empty())
            || self
                .tracks
                .iter()
                .any(|track| track.name == name && !track.sink.empty())
        {
            return;
        }
        if looping {
            // Vorbis can expose an initial empty span. Source::repeat_infinite
            // buffers that span as EOF; the decoder loop reads through it
            // and rewinds the seekable embedded clip after real EOF.
            let Ok(source) = Decoder::builder()
                .with_data(Cursor::new(asset.bytes))
                .with_byte_len(asset.bytes.len() as u64)
                .with_seekable(true)
                .build_looped()
            else {
                return;
            };
            self.start_music_source(mixer, name, source);
        } else if let Ok(source) = Decoder::try_from(Cursor::new(asset.bytes)) {
            self.start_music_source(mixer, name, source);
        }
    }
    fn start_music_source<S>(&mut self, mixer: &rodio::mixer::Mixer, name: &'static str, source: S)
    where
        S: Source<Item = f32> + Send + 'static,
    {
        // Rapid transitions should not accumulate an unbounded number of decoders.
        while self.tracks.len() >= 3 {
            self.tracks.remove(0).sink.stop();
        }
        let sink = Sink::connect_new(mixer);
        sink.set_speed(self.mix.playback_rate(name));
        sink.set_volume(self.mix.music_gain());
        let position = self.mix.position(name, 0.0);
        let pan = PanGains::new(position);
        sink.append(PanSource::new(source, pan.clone()));
        if self.paused {
            sink.pause();
        }
        self.tracks.push(Track { name, sink, pan });
    }
    pub fn stop_music(&mut self) {
        for track in self.tracks.drain(..) {
            track.sink.stop();
        }
    }
    pub(super) fn refresh_playback_volumes(&self, scope: VolumeScope) {
        if scope.includes_tracks() {
            let gain = self.mix.music_gain();
            for track in &self.tracks {
                track.sink.set_volume(gain);
            }
        }
        for effect in &self.effects {
            if scope.includes_effect(effect.asset) {
                effect.sink.set_volume(self.mix.resource_gain(effect.asset));
            }
        }
    }
    pub fn pause(&mut self, paused: bool) {
        self.paused = paused;
        for sink in self
            .tracks
            .iter()
            .map(|track| &track.sink)
            .chain(self.effects.iter().map(|effect| &effect.sink))
        {
            if paused {
                sink.pause();
            } else {
                sink.play();
            }
        }
    }
    pub fn update(&mut self) {
        self.effects.retain(|effect| !effect.sink.empty());
    }
}

#[cfg(test)]
mod tests;
