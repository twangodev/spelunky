//! Browser playback scheduling, autoplay recovery, and context lifecycle.

use super::{
    assets::{AssetKind, AudioAsset, asset, effect_assets},
    deferred::{
        EffectSchedule, QueuedEffect, defer_effect, effect_preload_ready, effect_schedule,
        pending_effect_offset, resumed_unlock_state,
    },
    mix::{PlaybackMix, pan, web_panner_controls},
};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet, VecDeque, hash_map::Entry},
    rc::Rc,
};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{AudioBuffer, AudioContext, Blob, BlobPropertyBag, Url};

mod voice;
use voice::Voice;

fn browser_now_ms() -> f64 {
    web_sys::window()
        .and_then(|window| window.performance())
        .map_or_else(js_sys::Date::now, |performance| performance.now())
}

fn music_object_url(asset: &AudioAsset) -> Option<String> {
    let parts = js_sys::Array::new();
    parts.push(&js_sys::Uint8Array::from(asset.bytes));
    let options = BlobPropertyBag::new();
    options.set_type("audio/ogg");
    let blob = Blob::new_with_u8_array_sequence_and_options(parts.as_ref(), &options).ok()?;
    Url::create_object_url_with_blob(&blob).ok()
}

enum DecodeState {
    Pending,
    Ready(AudioBuffer),
    Failed,
}

type DecodeCache = HashMap<&'static str, DecodeState>;

fn finish_decode(cache: &mut DecodeCache, name: &'static str, buffer: Option<AudioBuffer>) {
    if let Some(state @ DecodeState::Pending) = cache.get_mut(name) {
        *state = buffer.map_or(DecodeState::Failed, DecodeState::Ready);
    }
}

pub(super) struct Playback {
    pub(super) asset: &'static AudioAsset,
    voice: Voice,
    pan_gain: f32,
}

impl Playback {
    pub(super) fn set_gain(&self, gain: f32) {
        self.voice.set_gain(gain * self.pan_gain);
    }

    pub(super) fn set_rate(&self, rate: f32) {
        self.voice.set_stream_rate(rate);
    }

    fn mute_and_stop(self) {
        self.voice.set_gain(0.0);
    }

    fn stop_named(lane: &mut Vec<Self>, name: &str) {
        for playback in lane.extract_if(.., |voice| voice.asset.name == name) {
            playback.mute_and_stop();
        }
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        self.voice.stop();
    }
}

pub struct Audio {
    context: Option<AudioContext>,
    cache: Rc<RefCell<DecodeCache>>,
    music_urls: HashMap<&'static str, String>,
    queued: VecDeque<QueuedEffect>,
    pub(super) effects: Vec<Playback>,
    pub(super) tracks: Vec<Playback>,
    requested_music: Option<(&'static str, bool)>,
    last_started_music: Option<&'static str>,
    failed_stream_music: HashSet<&'static str>,
    pub(super) mix: PlaybackMix,
    unlocked: Rc<Cell<bool>>,
    paused: bool,
    shutdown: bool,
}
impl Audio {
    pub fn new() -> Self {
        let mut audio = Self {
            context: None,
            cache: Rc::default(),
            music_urls: HashMap::new(),
            queued: VecDeque::new(),
            effects: Vec::new(),
            tracks: Vec::new(),
            requested_music: None,
            last_started_music: None,
            failed_stream_music: HashSet::new(),
            mix: PlaybackMix::default(),
            unlocked: Rc::new(Cell::new(false)),
            paused: false,
            shutdown: false,
        };
        audio.open_context();
        audio
    }
    pub fn is_unlocked(&self) -> bool {
        self.unlocked.get()
    }
    /// With an audio context, gameplay waits until every effect has decoded or failed.
    pub fn sfx_preload_ready(&self) -> bool {
        if self.shutdown {
            return true;
        }
        let cache = self.cache.borrow();
        effect_preload_ready(self.context.is_some(), |name| {
            matches!(
                cache.get(name),
                Some(DecodeState::Ready(_) | DecodeState::Failed)
            )
        })
    }
    fn open_context(&mut self) {
        let Ok(context) = AudioContext::new() else {
            return;
        };
        let mut cache = self.cache.borrow_mut();
        for asset in effect_assets() {
            let name = asset.name;
            let array = js_sys::Uint8Array::from(asset.bytes);
            let Ok(promise) = context.decode_audio_data(&array.buffer()) else {
                cache.insert(name, DecodeState::Failed);
                continue;
            };
            cache.insert(name, DecodeState::Pending);
            let pending = self.cache.clone();
            spawn_local(async move {
                let result = JsFuture::from(promise)
                    .await
                    .and_then(|value| value.dyn_into::<AudioBuffer>());
                finish_decode(&mut pending.borrow_mut(), name, result.ok());
            });
        }
        self.context = Some(context);
    }
    fn record_rejected_streams(&mut self) {
        for track in &self.tracks {
            if track.voice.rejected() {
                self.failed_stream_music.insert(track.asset.name);
                if self.last_started_music == Some(track.asset.name) {
                    self.last_started_music = None;
                }
            }
        }
    }
    /// Try to resume after a browser-accepted user gesture. Only a fulfilled
    /// resume opens the playback gate; rejected attempts stay queued.
    pub fn unlock(&mut self) {
        if self.shutdown {
            return;
        }
        if self.context.is_none() {
            self.open_context();
        }
        if !self.paused
            && let Some(context) = &self.context
            && let Ok(promise) = context.resume()
        {
            let unlocked = Rc::clone(&self.unlocked);
            spawn_local(async move {
                let resumed = JsFuture::from(promise).await.is_ok();
                unlocked.set(resumed_unlock_state(unlocked.get(), resumed));
            });
        }
        self.record_rejected_streams();
        // Rejected streamed tracks stay blocked between input events so
        // RAF cannot hammer play() under autoplay policy. Retry from this
        // trusted-input path, before the browser's activation expires.
        let retryable = &self.failed_stream_music;
        if !retryable.is_empty() {
            self.tracks
                .retain(|track| !retryable.contains(track.asset.name) || !track.voice.rejected());
            self.last_started_music = self
                .last_started_music
                .filter(|name| !retryable.contains(name));
            self.failed_stream_music.clear();
        }
        if !self.paused {
            self.start_requested_music();
        }
    }
    fn create_streamed_voice(&mut self, asset: &AudioAsset, looping: bool) -> Option<Voice> {
        let rate = self.mix.playback_rate(asset.name);
        let url = match self.music_urls.entry(asset.name) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(music_object_url(asset)?),
        };
        voice::stream(self.context.as_ref()?, url, looping, rate).ok()
    }
    pub(super) fn play_resource(&mut self, name: &str, position: f32, only_if_idle: bool) {
        if self.shutdown || self.paused {
            return;
        }
        let Some(asset) = asset(name) else {
            return;
        };
        if only_if_idle && self.resource_is_playing_or_queued(asset.name) {
            return;
        }
        let name = asset.name;
        self.stop_named_track(name);
        Playback::stop_named(&mut self.effects, name);
        let position = pan(position);
        let requested_at_ms = browser_now_ms();
        let buffer_ready = asset.kind == AssetKind::Music
            || matches!(self.cache.borrow().get(name), Some(DecodeState::Ready(_)));
        match effect_schedule(
            self.context.is_some(),
            self.unlocked.get(),
            buffer_ready,
            self.queued.is_empty(),
        ) {
            EffectSchedule::Immediate => self.start_effect(asset, position, 0.0),
            EffectSchedule::Deferred => {
                defer_effect(&mut self.queued, asset, position, requested_at_ms)
            }
        }
    }
    fn resource_is_playing_or_queued(&self, name: &str) -> bool {
        let now = self
            .context
            .as_ref()
            .map_or(0.0, AudioContext::current_time);
        self.queued.iter().any(|queued| queued.asset.name == name)
            || self
                .effects
                .iter()
                .chain(&self.tracks)
                .any(|playback| playback.asset.name == name && !playback.voice.is_finished(now))
    }
    /// Clearing queued playback prevents a pending decode from resurrecting
    /// the effect. Decode completion only populates the reusable buffer cache.
    pub fn stop_sound(&mut self, name: &str) {
        let Some(asset) = asset(name) else {
            return;
        };
        self.queued.retain(|queued| queued.asset.name != asset.name);
        Playback::stop_named(&mut self.effects, asset.name);
        self.stop_named_track(asset.name);
    }
    pub(super) fn apply_pan(&mut self, asset: &AudioAsset, position: f32) {
        let name = asset.name;
        let (panner_position, pan_gain) = web_panner_controls(position);
        for effect in &mut self.effects {
            if effect.asset.name == name {
                effect.pan_gain = pan_gain;
                effect.voice.set_pan(panner_position);
                effect.set_gain(self.mix.resource_gain(asset));
            }
        }
        for track in &self.tracks {
            if track.asset.name == name {
                track.voice.set_pan(panner_position);
            }
        }
    }
    pub fn source_music(&mut self, name: &str, looping: bool, if_idle: bool) {
        if self.shutdown {
            return;
        }
        if !if_idle {
            self.play(name, 0.0);
            return;
        }
        let Some(asset) = asset(name) else {
            return;
        };
        let name = asset.name;
        if self.resource_is_playing_or_queued(name)
            || (self
                .requested_music
                .is_some_and(|(pending, _)| pending == name)
                && self.last_started_music != Some(name))
        {
            return;
        }
        if self.last_started_music == Some(name) {
            self.last_started_music = None;
        }
        self.requested_music = Some((name, looping));
    }
    /// Clearing the track request also stops retries after this boundary.
    pub fn stop_music(&mut self) {
        self.requested_music = None;
        self.last_started_music = None;
        self.failed_stream_music.clear();
        for track in self.tracks.drain(..) {
            track.mute_and_stop();
        }
    }
    /// Stop playback and release decoded effects, streamed music URLs, and
    /// the AudioContext. Safe to call more than once during application exit.
    pub fn shutdown(&mut self) {
        if self.shutdown {
            return;
        }
        self.shutdown = true;
        self.paused = true;
        self.queued.clear();
        self.stop_music();
        for effect in self.effects.drain(..) {
            effect.mute_and_stop();
        }
        self.cache.borrow_mut().clear();
        for (_, url) in self.music_urls.drain() {
            let _ = Url::revoke_object_url(&url);
        }
        if let Some(context) = self.context.take() {
            let _ = context.close();
        }
    }
    pub fn pause(&mut self, paused: bool) {
        if self.paused == paused {
            return;
        }
        self.paused = paused;
        for playback in self.effects.iter().chain(&self.tracks) {
            if paused {
                playback.voice.pause();
            } else {
                playback.voice.resume();
            }
        }
        if let Some(context) = &self.context {
            let result = if paused {
                context.suspend()
            } else if self.unlocked.get() {
                context.resume()
            } else {
                return;
            };
            if let Ok(promise) = result {
                spawn_local(async move {
                    let _ = JsFuture::from(promise).await;
                });
            }
        }
    }
    fn start_effect(&mut self, asset: &'static AudioAsset, position: f32, offset_seconds: f64) {
        let Some(context) = self.context.clone() else {
            return;
        };
        let name = asset.name;
        self.stop_named_track(name);
        Playback::stop_named(&mut self.effects, name);
        let voice = if asset.kind == AssetKind::Music {
            self.create_streamed_voice(asset, false)
        } else {
            match self.cache.borrow().get(name) {
                Some(DecodeState::Ready(buffer)) => {
                    voice::buffered(&context, buffer, offset_seconds).ok()
                }
                _ => None,
            }
        };
        let Some(voice) = voice else {
            return;
        };
        let position = self.mix.position(name, position);
        let (pan, pan_gain) = web_panner_controls(position);
        let effect = Playback {
            asset,
            voice,
            pan_gain,
        };
        let gain = self.mix.resource_gain(asset) * pan_gain;
        if effect.voice.start(gain, pan).is_ok() {
            self.effects.push(effect);
        }
    }
    fn stop_named_track(&mut self, name: &str) {
        Playback::stop_named(&mut self.tracks, name);
        self.last_started_music.take_if(|started| *started == name);
        self.requested_music
            .take_if(|(requested, _)| *requested == name);
    }
    fn music_request_to_start(&self) -> Option<(&'static str, bool)> {
        self.requested_music.filter(|(name, _)| {
            self.last_started_music != Some(*name) && !self.failed_stream_music.contains(name)
        })
    }
    fn start_requested_music(&mut self) {
        let Some((name, looping)) = self.music_request_to_start() else {
            return;
        };
        let Some(asset) = asset(name) else {
            return;
        };
        let Some(voice) = self.create_streamed_voice(asset, looping) else {
            return;
        };
        let (pan, _) = web_panner_controls(self.mix.position(name, 0.0));
        let track = Playback {
            asset,
            voice,
            pan_gain: 1.0,
        };
        if track.voice.start(self.mix.music_gain(), pan).is_err() {
            if track.voice.rejected() {
                self.failed_stream_music.insert(name);
            }
            return;
        }
        while self.tracks.len() >= 3 {
            self.tracks.remove(0);
        }
        self.tracks.push(track);
        self.last_started_music = Some(name);
    }
    fn drain_effect_queue(&mut self) {
        // AudioContext time can be frozen while autoplay is blocked, so
        // advance queued SFX with the browser's monotonic wall clock.
        let now_ms = browser_now_ms();
        for _ in 0..self.queued.len() {
            let Some(queued) = self.queued.pop_front() else {
                break;
            };
            let asset = queued.asset;
            let offset = if asset.kind == AssetKind::Music {
                Some(0.0)
            } else {
                match self.cache.borrow().get(asset.name) {
                    Some(DecodeState::Ready(buffer)) => {
                        pending_effect_offset(buffer.duration(), queued.requested_at_ms, now_ms)
                    }
                    Some(DecodeState::Failed) => None,
                    Some(DecodeState::Pending) | None => {
                        self.queued.push_back(queued);
                        continue;
                    }
                }
            };
            if let Some(offset) = offset {
                self.start_effect(asset, queued.position, offset);
            }
        }
    }

    pub fn update(&mut self) {
        if self.shutdown {
            return;
        }
        self.record_rejected_streams();
        let Some(context) = &self.context else {
            return;
        };
        let now = context.current_time();
        if self.paused || !self.unlocked.get() {
            return;
        }
        self.effects.retain(|effect| !effect.voice.is_finished(now));
        self.start_requested_music();
        self.drain_effect_queue();
        self.tracks.retain(|track| !track.voice.is_finished(now));
    }
}
#[cfg(test)]
mod tests;

impl Drop for Audio {
    fn drop(&mut self) {
        self.shutdown();
    }
}
