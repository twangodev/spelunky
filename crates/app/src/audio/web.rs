//! Browser playback scheduling, autoplay recovery, and context lifecycle.

use super::{
    assets::{asset, effect_assets, is_music_resource, needs_pcm_decode},
    deferred::{
        EffectSchedule, QueuedEffect, defer_effect, effect_preload_ready, effect_schedule,
        pending_effect_offset, require_effect_preload_if_available, resumed_unlock_state,
    },
    mix::{
        PlaybackMix, VolumeScope, advance_fade, fade_step, pan, playback_rate, web_panner_controls,
    },
};
use spelunky_core::audio_policy::{
    keep_music_track, pending_music_start, should_cancel_waiting_music_track,
    waiting_crossfade_targets,
};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet, VecDeque},
    rc::Rc,
};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{AudioBuffer, AudioContext, Blob, BlobPropertyBag, Url};

mod voice;
use voice::{PlaybackSource, Voice};

fn browser_now_ms() -> f64 {
    web_sys::window()
        .and_then(|window| window.performance())
        .map_or_else(js_sys::Date::now, |performance| performance.now())
}

struct Cache<Buffer = AudioBuffer> {
    buffers: HashMap<&'static str, Buffer>,
    pending: HashSet<&'static str>,
    failed: HashSet<&'static str>,
    shutdown: bool,
}
impl<Buffer> Default for Cache<Buffer> {
    fn default() -> Self {
        Self {
            buffers: HashMap::new(),
            pending: HashSet::new(),
            failed: HashSet::new(),
            shutdown: false,
        }
    }
}
impl<Buffer> Cache<Buffer> {
    fn shutdown(&mut self) {
        self.shutdown = true;
        self.pending.clear();
        self.failed.clear();
        self.buffers.clear();
    }

    fn finish_decode(&mut self, name: &'static str) -> bool {
        self.pending.remove(name);
        !self.shutdown
    }
}
struct Effect {
    name: &'static str,
    voice: Voice,
    position: f32,
    end: f64,
}
struct Track {
    name: &'static str,
    voice: Voice,
    position: f32,
    gain: f32,
    target: f32,
    wait_for_playback: bool,
    end: f64,
}
pub struct Audio {
    context: Option<AudioContext>,
    cache: Rc<RefCell<Cache>>,
    music_urls: HashMap<&'static str, String>,
    sfx_preload_required: bool,
    queued: VecDeque<QueuedEffect>,
    effects: Vec<Effect>,
    tracks: Vec<Track>,
    requested_music: Option<(&'static str, bool, bool)>,
    current_music: Option<&'static str>,
    failed_stream_music: HashSet<&'static str>,
    mix: PlaybackMix,
    unlocked: Rc<Cell<bool>>,
    paused: bool,
    shutdown: bool,
    last_update: f64,
}
impl Default for Audio {
    fn default() -> Self {
        Self::new()
    }
}
impl Audio {
    pub fn new() -> Self {
        let context = AudioContext::new().ok();
        let sfx_preload_required = context.is_some();
        let audio = Self {
            context,
            cache: Rc::default(),
            music_urls: HashMap::new(),
            sfx_preload_required,
            queued: VecDeque::new(),
            effects: Vec::new(),
            tracks: Vec::new(),
            requested_music: None,
            current_music: None,
            failed_stream_music: HashSet::new(),
            mix: PlaybackMix::default(),
            unlocked: Rc::new(Cell::new(false)),
            paused: false,
            shutdown: false,
            last_update: 0.0,
        };
        audio.preload_effects();
        audio
    }
    pub fn is_unlocked(&self) -> bool {
        self.unlocked.get()
    }
    /// Keep gameplay from advancing until every effect has decoded or failed.
    /// A missing context fails open; `unlock` arms the gate if it later
    /// succeeds in creating one.
    pub fn sfx_preload_ready(&self) -> bool {
        if self.shutdown {
            return true;
        }
        let cache = self.cache.borrow();
        effect_preload_ready(self.sfx_preload_required, self.context.is_some(), |name| {
            cache.buffers.contains_key(name) || cache.failed.contains(name)
        })
    }
    fn preload_effects(&self) {
        if self.context.is_some() {
            for (name, _) in effect_assets() {
                self.decode(name);
            }
        }
    }
    fn record_rejected_streams(&mut self) {
        let mut current_rejected = false;
        for track in &self.tracks {
            if track.voice.source.rejected() {
                self.failed_stream_music.insert(track.name);
                current_rejected |= self.current_music == Some(track.name);
            }
        }
        if current_rejected {
            self.current_music = None;
        }
    }
    fn cancel_stale_waiting_tracks(&mut self, requested: Option<&'static str>) {
        let current_music = self.current_music;
        let mut canceled_current = false;
        self.tracks.retain(|track| {
            let stale =
                should_cancel_waiting_music_track(track.wait_for_playback, track.name, requested);
            if stale {
                canceled_current |= current_music == Some(track.name);
                track.voice.stop();
            }
            !stale
        });
        if canceled_current {
            self.current_music = None;
        }
    }
    /// Try to resume after a browser-accepted user gesture. Only a fulfilled
    /// resume opens the playback gate; rejected attempts stay queued.
    pub fn unlock(&mut self) {
        if self.shutdown {
            return;
        }
        if self.context.is_none() {
            self.context = AudioContext::new().ok();
            if self.context.is_some() {
                // Context creation can fail before a user gesture. If the
                // gesture recovers it, wait for this first decode batch.
                self.sfx_preload_required = require_effect_preload_if_available(
                    self.sfx_preload_required,
                    self.context.is_some(),
                );
                self.preload_effects();
            }
        }
        if let Some(context) = &self.context {
            if !self.paused {
                if let Ok(promise) = context.resume() {
                    let unlocked = Rc::clone(&self.unlocked);
                    spawn_local(async move {
                        let resumed = JsFuture::from(promise).await.is_ok();
                        unlocked.set(resumed_unlock_state(unlocked.get(), resumed));
                    });
                }
            }
        }
        self.record_rejected_streams();
        // Rejected streamed tracks stay blocked between input events so
        // RAF cannot hammer play() under autoplay policy. Retry from this
        // trusted-input path, before the browser's activation expires.
        let retryable: HashSet<_> = self.failed_stream_music.drain().collect();
        if !retryable.is_empty() {
            self.tracks.retain(|track| {
                let rejected = retryable.contains(&track.name) && track.voice.source.rejected();
                if rejected {
                    track.voice.stop();
                }
                !rejected
            });
            if self
                .current_music
                .is_some_and(|name| retryable.contains(name))
            {
                self.current_music = None;
            }
        }
        if !self.paused {
            self.start_requested_music();
        }
    }
    fn decode(&self, name: &'static str) {
        if self.shutdown {
            return;
        }
        if !needs_pcm_decode(name) {
            return;
        }
        let Some(context) = &self.context else {
            return;
        };
        let mut cache = self.cache.borrow_mut();
        if cache.buffers.contains_key(name)
            || cache.pending.contains(name)
            || cache.failed.contains(name)
        {
            return;
        }
        let Some((_, bytes)) = asset(name) else {
            return;
        };
        let array = js_sys::Uint8Array::from(bytes);
        let Ok(promise) = context.decode_audio_data(&array.buffer()) else {
            cache.failed.insert(name);
            return;
        };
        cache.pending.insert(name);
        let cache = self.cache.clone();
        spawn_local(async move {
            let result = JsFuture::from(promise)
                .await
                .and_then(|value| value.dyn_into::<AudioBuffer>());
            let mut cache = cache.borrow_mut();
            if !cache.finish_decode(name) {
                return;
            }
            match result {
                Ok(buffer) => {
                    cache.buffers.insert(name, buffer);
                }
                Err(_) => {
                    cache.failed.insert(name);
                }
            }
        });
    }
    fn music_object_url(&mut self, name: &'static str) -> Option<String> {
        if let Some(url) = self.music_urls.get(name) {
            return Some(url.clone());
        }
        let (_, bytes) = asset(name)?;
        let parts = js_sys::Array::new();
        let data = js_sys::Uint8Array::from(bytes);
        parts.push(data.as_ref());
        let options = BlobPropertyBag::new();
        options.set_type("audio/ogg");
        let blob = Blob::new_with_u8_array_sequence_and_options(parts.as_ref(), &options).ok()?;
        let url = Url::create_object_url_with_blob(&blob).ok()?;
        self.music_urls.insert(name, url.clone());
        Some(url)
    }
    fn create_streamed_source(
        &mut self,
        name: &'static str,
        looping: bool,
        rate: f32,
    ) -> Option<PlaybackSource> {
        let url = self.music_object_url(name)?;
        let context = self.context.as_ref()?;
        PlaybackSource::streamed(context, &url, looping, rate)
    }
    pub fn play(&mut self, name: &str, position: f32) {
        if self.shutdown {
            return;
        }
        if self.paused {
            return;
        }
        let Some((name, _)) = asset(name) else {
            return;
        };
        self.stop_named_track(name);
        self.stop_effect_voice(name);
        let position = pan(position);
        let requested_at_ms = browser_now_ms();
        let buffer_ready = if needs_pcm_decode(name) {
            self.decode(name);
            self.cache.borrow().buffers.contains_key(name)
        } else {
            true
        };
        match effect_schedule(
            self.context.is_some(),
            self.unlocked.get(),
            buffer_ready,
            self.queued.is_empty(),
        ) {
            EffectSchedule::Immediate => self.start_effect(name, position, 0.0),
            EffectSchedule::Deferred => {
                defer_effect(&mut self.queued, name, position, requested_at_ms)
            }
        }
    }
    /// Gate on the audio clock and pending playback, so asynchronous decode
    /// cannot turn repeated per-tick requests into a burst of duplicates.
    pub fn play_if_idle(&mut self, name: &str, position: f32) {
        if self.shutdown {
            return;
        }
        let Some((name, _)) = asset(name) else {
            return;
        };
        if self.resource_is_playing_or_queued(name) {
            return;
        }
        self.play(name, position);
    }
    fn resource_is_playing_or_queued(&self, name: &str) -> bool {
        let now = self
            .context
            .as_ref()
            .map_or(0.0, AudioContext::current_time);
        self.queued.iter().any(|queued| queued.name == name)
            || self.effects.iter().any(|effect| {
                effect.name == name && !effect.voice.source.is_finished(effect.end, now)
            })
            || self
                .tracks
                .iter()
                .any(|track| track.name == name && !track.voice.source.is_finished(track.end, now))
    }
    /// Clearing queued playback prevents a pending decode from resurrecting
    /// the effect. Decode completion only populates the reusable buffer cache.
    pub fn stop_sound(&mut self, name: &str) {
        let Some((name, _)) = asset(name) else {
            return;
        };
        self.queued.retain(|queued| queued.name != name);
        self.stop_effect_voice(name);
        self.stop_named_track(name);
    }
    /// Source SS_SetSoundPan updates the single loaded voice for this handle.
    pub fn set_sound_pan(&mut self, name: &str, position: f32) {
        if let Some((name, _)) = asset(name) {
            let position = self.mix.set_position(name, position);
            for effect in &mut self.effects {
                if effect.name == name {
                    effect.position = position;
                    let (panner_position, _) = web_panner_controls(position);
                    effect.voice.set_pan(panner_position);
                    effect
                        .voice
                        .set_gain(self.mix.web_effect_gain(effect.name, position));
                }
            }
            let (panner_position, _) = web_panner_controls(position);
            for track in &mut self.tracks {
                if track.name == name {
                    track.position = position;
                    track.voice.set_pan(panner_position);
                }
            }
        }
    }
    /// Persist positive source frequency through deferred streamed playback.
    pub fn set_music_frequency(&mut self, name: &str, hz: u32) {
        let Some((name, _)) = asset(name) else {
            return;
        };
        if hz == 0 {
            return;
        }
        let old_hz = self.mix.set_frequency(name, hz);
        let now = self
            .context
            .as_ref()
            .map_or(0.0, AudioContext::current_time);
        for track in &mut self.tracks {
            if track.name == name {
                track.voice.source.set_playback_rate(playback_rate(hz));
                track.end = now + (track.end - now).max(0.0) * f64::from(old_hz) / f64::from(hz);
            }
        }
    }
    pub fn set_source_music_frequency(&mut self, name: &str, hz: u32) {
        let Some((name, _)) = asset(name) else {
            return;
        };
        if hz == 0 {
            return;
        }
        let old_hz = self.mix.frequency(name);
        self.set_music_frequency(name, hz);
        let now = self
            .context
            .as_ref()
            .map_or(0.0, AudioContext::current_time);
        for effect in &mut self.effects {
            if effect.name == name && is_music_resource(name) {
                effect.voice.source.set_playback_rate(playback_rate(hz));
                effect.end = now + (effect.end - now).max(0.0) * f64::from(old_hz) / f64::from(hz);
            }
        }
    }
    pub fn source_music(&mut self, name: &str, looping: bool, if_idle: bool) {
        if self.shutdown {
            return;
        }
        let Some((name, _)) = asset(name) else {
            return;
        };
        if !if_idle {
            self.play(name, 0.0);
            return;
        }
        if self.resource_is_playing_or_queued(name)
            || (self
                .requested_music
                .is_some_and(|(pending, _, _)| pending == name)
                && self.current_music != Some(name))
        {
            return;
        }
        if self.current_music == Some(name) {
            self.current_music = None;
        }
        self.cancel_stale_waiting_tracks(Some(name));
        self.requested_music = Some((name, looping, false));
    }
    pub fn music(&mut self, name: &str, looping: bool) {
        if self.shutdown {
            return;
        }
        if name.is_empty() {
            self.cancel_stale_waiting_tracks(None);
            self.requested_music = None;
            self.current_music = None;
            self.failed_stream_music.clear();
            for track in &mut self.tracks {
                track.target = 0.0;
            }
        } else if let Some((name, _)) = asset(name) {
            self.cancel_stale_waiting_tracks(Some(name));
            self.requested_music = Some((name, looping, true));
        }
    }
    /// Source `stopAllMusic`, without waiting for a presentation-driven
    /// fade. Clearing the request prevents a pending decode from restarting
    /// music after this boundary.
    pub fn stop_music(&mut self) {
        self.requested_music = None;
        self.current_music = None;
        self.failed_stream_music.clear();
        for track in self.tracks.drain(..) {
            track.voice.mute_and_stop();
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
            effect.voice.mute_and_stop();
        }
        {
            let mut cache = self.cache.borrow_mut();
            cache.shutdown();
        }
        for (_, url) in self.music_urls.drain() {
            let _ = Url::revoke_object_url(&url);
        }
        if let Some(context) = self.context.take() {
            let _ = context.close();
        }
    }
    pub fn set_volumes(&mut self, music: f32, effects: f32) {
        self.mix.set_volumes(music, effects);
        self.refresh_playback_volumes(VolumeScope::AllVoices);
    }
    fn refresh_playback_volumes(&self, scope: VolumeScope) {
        for track in &self.tracks {
            track.voice.set_gain(track.gain * self.mix.music_gain());
        }
        for effect in &self.effects {
            if scope.includes_effect(effect.name) {
                effect
                    .voice
                    .set_gain(self.mix.web_effect_gain(effect.name, effect.position));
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
                effect
                    .voice
                    .set_gain(self.mix.web_effect_gain(name, effect.position));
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
        if self.paused == paused {
            return;
        }
        self.paused = paused;
        for effect in &self.effects {
            if paused {
                effect.voice.source.pause();
            } else {
                effect.voice.source.resume();
            }
        }
        for track in &self.tracks {
            if paused {
                track.voice.source.pause();
            } else {
                track.voice.source.resume();
            }
        }
        if let Some(context) = &self.context {
            self.last_update = context.current_time();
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
    fn start_effect(&mut self, name: &'static str, position: f32, offset_seconds: f64) {
        let Some(context) = self.context.clone() else {
            return;
        };
        self.stop_named_track(name);
        self.stop_effect_voice(name);
        let now = context.current_time();
        let rate = if is_music_resource(name) {
            self.mix.playback_rate(name)
        } else {
            1.0
        };
        let source = if is_music_resource(name) {
            self.create_streamed_source(name, false, rate)
        } else {
            let buffer = self.cache.borrow().buffers.get(name).cloned();
            buffer.and_then(|buffer| {
                let source = context.create_buffer_source().ok()?;
                source.set_buffer(Some(&buffer));
                source.playback_rate().set_value(rate);
                Some(PlaybackSource::Buffer(source))
            })
        };
        let Some(source) = source else {
            return;
        };
        let (Ok(gain), Ok(panner)) = (context.create_gain(), context.create_stereo_panner()) else {
            return;
        };
        let position = self.mix.position(name, position);
        let (panner_position, _) = web_panner_controls(position);
        let voice = Voice::new(source, gain, panner);
        voice.set_gain(self.mix.web_effect_gain(name, position));
        voice.set_pan(panner_position);
        if voice.connect(&context).is_err() || voice.source.start_at(offset_seconds).is_err() {
            voice.disconnect();
            return;
        }
        let end = match &voice.source {
            PlaybackSource::Buffer(buffer) => {
                now + buffer.buffer().map_or(0.0, |buffer| {
                    (buffer.duration() - offset_seconds).max(0.0) / f64::from(rate)
                })
            }
            PlaybackSource::Streamed(_) => f64::INFINITY,
        };
        self.effects.push(Effect {
            name,
            voice,
            position,
            end,
        });
    }
    fn stop_effect_voice(&mut self, name: &'static str) {
        self.effects.retain(|effect| {
            if effect.name == name {
                effect.voice.mute_and_stop();
                false
            } else {
                true
            }
        });
    }
    fn stop_named_track(&mut self, name: &'static str) {
        self.tracks.retain(|track| {
            if track.name == name {
                track.voice.mute_and_stop();
                false
            } else {
                true
            }
        });
        if self.current_music == Some(name) {
            self.current_music = None;
        }
        if self
            .requested_music
            .is_some_and(|(requested, _, _)| requested == name)
        {
            self.requested_music = None;
        }
    }
    fn start_requested_music(&mut self) {
        if let Some((name, looping, fade_in)) = pending_music_start(
            self.requested_music,
            self.current_music,
            &self.failed_stream_music,
        ) {
            self.start_music(name, looping, fade_in);
        }
    }

    fn start_music(&mut self, name: &'static str, looping: bool, fade_in: bool) {
        let Some(context) = self.context.clone() else {
            return;
        };
        let rate = self.mix.playback_rate(name);
        let Some(source) = self.create_streamed_source(name, looping, rate) else {
            return;
        };
        let Ok(gain_node) = context.create_gain() else {
            return;
        };
        let Ok(panner) = context.create_stereo_panner() else {
            return;
        };
        let position = self.mix.position(name, 0.0);
        let (panner_position, _) = web_panner_controls(position);
        let voice = Voice::new(source, gain_node, panner);
        voice.set_pan(panner_position);
        let gain = if fade_in { 0.0 } else { 1.0 };
        voice.set_gain(gain * self.mix.music_gain());
        if voice.connect(&context).is_err() || voice.source.start().is_err() {
            if voice.source.rejected() {
                self.failed_stream_music.insert(name);
                if self.current_music == Some(name) {
                    self.current_music = None;
                }
            }
            voice.disconnect();
            return;
        }
        let wait_for_playback = fade_in && !voice.source.is_playing();
        if fade_in && !wait_for_playback {
            for track in &mut self.tracks {
                track.target = 0.0;
            }
        }
        // A newer request supersedes any older not-yet-audible stream,
        // including an immediate (non-fading) replacement.
        self.cancel_stale_waiting_tracks(Some(name));
        while self.tracks.len() >= 3 {
            let old = self.tracks.remove(0);
            old.voice.stop();
        }
        self.tracks.push(Track {
            name,
            voice,
            position,
            gain,
            target: if wait_for_playback { 0.0 } else { 1.0 },
            wait_for_playback,
            end: f64::INFINITY,
        });
        self.current_music = Some(name);
    }
    fn drain_effect_queue(&mut self) {
        let count = self.queued.len();
        // AudioContext time can be frozen while autoplay is blocked, so
        // advance queued SFX with the browser's monotonic wall clock.
        let now_ms = browser_now_ms();
        for _ in 0..count {
            if let Some(queued) = self.queued.pop_front() {
                let QueuedEffect {
                    name,
                    position,
                    requested_at_ms,
                } = queued;
                if !needs_pcm_decode(name) || self.cache.borrow().buffers.contains_key(name) {
                    let offset_seconds = if is_music_resource(name) {
                        0.0
                    } else {
                        let duration = self
                            .cache
                            .borrow()
                            .buffers
                            .get(name)
                            .map_or(0.0, |buffer| buffer.duration());
                        let Some(offset) = pending_effect_offset(duration, requested_at_ms, now_ms)
                        else {
                            continue;
                        };
                        offset
                    };
                    self.start_effect(name, position, offset_seconds);
                } else if !self.cache.borrow().failed.contains(name) {
                    self.decode(name);
                    self.queued.push_back(queued);
                }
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
        let delta = (now - self.last_update).max(0.0);
        self.last_update = now;
        if self.paused || !self.unlocked.get() {
            return;
        }
        self.effects.retain(|effect| {
            if !effect.voice.source.is_finished(effect.end, now) {
                true
            } else {
                effect.voice.stop();
                false
            }
        });
        self.start_requested_music();
        let incoming = self.tracks.iter().enumerate().find_map(|(index, track)| {
            waiting_crossfade_targets(
                track.wait_for_playback,
                track.voice.source.is_playing(),
                self.current_music == Some(track.name),
            )
            .map(|targets| (index, targets))
        });
        if let Some((incoming, (outgoing_target, incoming_target))) = incoming {
            for (index, track) in self.tracks.iter_mut().enumerate() {
                track.wait_for_playback = false;
                track.target = if index == incoming {
                    incoming_target
                } else {
                    outgoing_target
                };
            }
        }
        self.drain_effect_queue();
        let step = fade_step(delta);
        for track in &mut self.tracks {
            track.gain = advance_fade(track.gain, track.target, step);
            track.voice.set_gain(track.gain * self.mix.music_gain());
        }
        self.tracks.retain(|track| {
            let keep = keep_music_track(
                track.wait_for_playback,
                track.voice.source.is_finished(track.end, now),
                track.target,
                track.gain,
            );
            if !keep {
                track.voice.stop();
            }
            keep
        });
    }
}
#[cfg(test)]
mod tests;

impl Drop for Audio {
    fn drop(&mut self) {
        self.shutdown();
    }
}
