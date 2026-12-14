//! Rodio playback and the native output-device lifecycle.

use super::{
    assets::{AssetKind, AudioAsset, asset, effect_assets},
    mix::{PlaybackMix, pan},
};
use rodio::{Decoder, OutputStream, OutputStreamBuilder, Sink, Source};
use std::{collections::HashMap, io::Cursor, sync::Arc};

mod stereo;
use stereo::{PanGains, PanSource};

pub(super) struct Playback {
    pub(super) asset: &'static AudioAsset,
    sink: Sink,
    pan: Arc<PanGains>,
}

impl Playback {
    pub(super) fn set_gain(&self, gain: f32) {
        self.sink.set_volume(gain);
    }

    pub(super) fn set_rate(&self, rate: f32) {
        self.sink.set_speed(rate);
    }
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
    pub(super) effects: Vec<Playback>,
    pub(super) tracks: Vec<Playback>,
    pub(super) mix: PlaybackMix,
    paused: bool,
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
    pub fn unlock(&mut self) {}
    pub fn sfx_preload_ready(&self) -> bool {
        let _ = native_effect_sources();
        true
    }
    pub(super) fn play_resource(&mut self, name: &str, position: f32, only_if_idle: bool) {
        if let Some(stream) = &self.stream {
            self.play_with_mixer(&stream.mixer().clone(), name, position, only_if_idle);
        }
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
                    .any(|track| track.asset.name == name && !track.sink.empty()))
        {
            return;
        }
        if !only_if_idle {
            self.stop_voices(name);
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
        self.effects.push(Playback { asset, sink, pan });
    }
    fn stop_voices(&mut self, name: &str) {
        for lane in [&mut self.effects, &mut self.tracks] {
            for voice in lane.extract_if(.., |voice| voice.asset.name == name) {
                voice.sink.stop();
            }
        }
    }
    /// Stop the named loaded resource across both playback paths.
    pub fn stop_sound(&mut self, name: &str) {
        if let Some(asset) = asset(name) {
            self.stop_voices(asset.name);
        }
    }
    pub(super) fn apply_pan(&mut self, asset: &AudioAsset, position: f32) {
        for voice in self.effects.iter().chain(&self.tracks) {
            if voice.asset.name == asset.name {
                voice.pan.set(position);
            }
        }
    }
    pub fn source_music(&mut self, name: &str, looping: bool, if_idle: bool) {
        if let Some(stream) = &self.stream {
            self.source_music_with_mixer(&stream.mixer().clone(), name, looping, if_idle);
        }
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
            .chain(&self.tracks)
            .any(|voice| voice.asset.name == name && !voice.sink.empty())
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
            self.start_music_source(mixer, asset, source);
        } else if let Ok(source) = Decoder::try_from(Cursor::new(asset.bytes)) {
            self.start_music_source(mixer, asset, source);
        }
    }
    fn start_music_source<S>(
        &mut self,
        mixer: &rodio::mixer::Mixer,
        asset: &'static AudioAsset,
        source: S,
    ) where
        S: Source<Item = f32> + Send + 'static,
    {
        // Rapid transitions should not accumulate an unbounded number of decoders.
        while self.tracks.len() >= 3 {
            self.tracks.remove(0).sink.stop();
        }
        let name = asset.name;
        let sink = Sink::connect_new(mixer);
        sink.set_speed(self.mix.playback_rate(name));
        sink.set_volume(self.mix.music_gain());
        let position = self.mix.position(name, 0.0);
        let pan = PanGains::new(position);
        sink.append(PanSource::new(source, pan.clone()));
        if self.paused {
            sink.pause();
        }
        self.tracks.push(Playback { asset, sink, pan });
    }
    pub fn stop_music(&mut self) {
        for track in self.tracks.drain(..) {
            track.sink.stop();
        }
    }
    pub fn pause(&mut self, paused: bool) {
        self.paused = paused;
        for voice in self.tracks.iter().chain(&self.effects) {
            if paused {
                voice.sink.pause();
            } else {
                voice.sink.play();
            }
        }
    }
    pub fn update(&mut self) {
        self.effects.retain(|effect| !effect.sink.empty());
    }
}

#[cfg(test)]
mod tests;
