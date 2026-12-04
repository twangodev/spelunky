//! Web Audio node ownership and streamed media state.

use js_sys::Reflect;
use std::{cell::Cell, rc::Rc};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    AudioBuffer, AudioBufferSourceNode, AudioContext, AudioNode, AudioScheduledSourceNode,
    GainNode, HtmlAudioElement, HtmlMediaElement, MediaElementAudioSourceNode, StereoPannerNode,
};

/// The source, panner and gain node are connected and released as one voice.
pub(super) struct Voice {
    pub(super) source: PlaybackSource,
    gain: GainNode,
    panner: StereoPannerNode,
}

impl Voice {
    pub(super) fn new(source: PlaybackSource, gain: GainNode, panner: StereoPannerNode) -> Self {
        Self {
            source,
            gain,
            panner,
        }
    }

    pub(super) fn set_gain(&self, gain: f32) {
        self.gain.gain().set_value(gain);
    }

    pub(super) fn set_pan(&self, position: f32) {
        self.panner.pan().set_value(position);
    }

    pub(super) fn connect(&self, context: &AudioContext) -> Result<(), JsValue> {
        self.source
            .audio_node()
            .connect_with_audio_node(&self.panner)?;
        self.panner.connect_with_audio_node(&self.gain)?;
        self.gain.connect_with_audio_node(&context.destination())?;
        Ok(())
    }

    pub(super) fn disconnect(&self) {
        self.source.disconnect();
        let _ = self.panner.disconnect();
        let _ = self.gain.disconnect();
    }

    pub(super) fn stop(&self) {
        self.source.stop();
        self.disconnect();
    }

    pub(super) fn mute_and_stop(&self) {
        self.set_gain(0.0);
        self.stop();
    }
}

pub(super) enum PlaybackSource {
    Buffer {
        node: AudioBufferSourceNode,
        offset_seconds: f64,
        ends_at: f64,
    },
    Streamed(StreamedPlayback),
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum StreamState {
    Pending,
    Playing,
    Paused,
    Rejected,
    Finished,
}
pub(super) struct StreamedPlayback {
    element: HtmlAudioElement,
    source: MediaElementAudioSourceNode,
    state: Rc<Cell<StreamState>>,
    generation: Rc<Cell<u64>>,
}
impl StreamedPlayback {
    fn play(&self) {
        self.state.set(StreamState::Pending);
        let generation = self.generation.get().wrapping_add(1);
        self.generation.set(generation);
        let media: &HtmlMediaElement = self.element.unchecked_ref();
        let Ok(promise) = media.play() else {
            self.state.set(StreamState::Rejected);
            return;
        };
        let state = Rc::clone(&self.state);
        let current_generation = Rc::clone(&self.generation);
        spawn_local(async move {
            let started = JsFuture::from(promise).await.is_ok();
            if current_generation.get() == generation && state.get() == StreamState::Pending {
                state.set(if started {
                    StreamState::Playing
                } else {
                    StreamState::Rejected
                });
            }
        });
    }
    fn pause(&self) {
        if matches!(
            self.state.get(),
            StreamState::Rejected | StreamState::Finished
        ) {
            return;
        }
        self.generation.set(self.generation.get().wrapping_add(1));
        self.state.set(StreamState::Paused);
        let media: &HtmlMediaElement = self.element.unchecked_ref();
        let _ = media.pause();
    }
    fn resume(&self) {
        if self.state.get() == StreamState::Paused {
            self.play();
        }
    }
    fn stop(&self) {
        self.generation.set(self.generation.get().wrapping_add(1));
        self.state.set(StreamState::Finished);
        let media: &HtmlMediaElement = self.element.unchecked_ref();
        let _ = media.pause();
    }
    fn disconnect(&self) {
        self.stop();
        let _ = self.source.disconnect();
        let media: &HtmlMediaElement = self.element.unchecked_ref();
        media.set_src("");
        media.load();
    }
    fn is_finished(&self) -> bool {
        let media: &HtmlMediaElement = self.element.unchecked_ref();
        matches!(
            self.state.get(),
            StreamState::Rejected | StreamState::Finished
        ) || media.ended()
    }
    fn set_playback_rate(&self, rate: f32) {
        let media: &HtmlMediaElement = self.element.unchecked_ref();
        media.set_playback_rate(f64::from(rate));
    }
}
impl PlaybackSource {
    pub(super) fn buffered(
        context: &AudioContext,
        buffer: &AudioBuffer,
        now: f64,
        offset_seconds: f64,
    ) -> Option<Self> {
        let node = context.create_buffer_source().ok()?;
        node.set_buffer(Some(buffer));
        node.playback_rate().set_value(1.0);
        Some(Self::Buffer {
            node,
            offset_seconds,
            ends_at: now + (buffer.duration() - offset_seconds).max(0.0),
        })
    }

    pub(super) fn streamed(
        context: &AudioContext,
        url: &str,
        looping: bool,
        rate: f32,
    ) -> Option<Self> {
        let element = HtmlAudioElement::new().ok()?;
        let media: &HtmlMediaElement = element.unchecked_ref();
        media.set_preload("auto");
        media.set_loop(looping);
        media.set_playback_rate(f64::from(rate));
        let media_value: &wasm_bindgen::JsValue = media.as_ref();
        let _ = Reflect::set(
            media_value,
            &wasm_bindgen::JsValue::from_str("preservesPitch"),
            &wasm_bindgen::JsValue::FALSE,
        );
        media.set_src(url);
        media.load();
        let source = context.create_media_element_source(media).ok()?;
        Some(Self::Streamed(StreamedPlayback {
            element,
            source,
            state: Rc::new(Cell::new(StreamState::Pending)),
            generation: Rc::new(Cell::new(0)),
        }))
    }

    fn stop(&self) {
        match self {
            Self::Buffer { node, .. } => {
                let _ = AudioScheduledSourceNode::stop(node.unchecked_ref());
            }
            Self::Streamed(source) => source.stop(),
        }
    }
    fn disconnect(&self) {
        match self {
            Self::Buffer { node, .. } => {
                let _ = node.disconnect();
            }
            Self::Streamed(source) => source.disconnect(),
        }
    }
    pub(super) fn pause(&self) {
        if let Self::Streamed(source) = self {
            source.pause();
        }
    }
    pub(super) fn resume(&self) {
        if let Self::Streamed(source) = self {
            source.resume();
        }
    }
    pub(super) fn rejected(&self) -> bool {
        matches!(self, Self::Streamed(stream) if stream.state.get() == StreamState::Rejected)
    }

    pub(super) fn is_finished(&self, now: f64) -> bool {
        match self {
            Self::Buffer { ends_at, .. } => *ends_at <= now,
            Self::Streamed(source) => source.is_finished(),
        }
    }
    pub(super) fn set_stream_rate(&self, rate: f32) {
        if let Self::Streamed(source) = self {
            source.set_playback_rate(rate);
        }
    }
    pub(super) fn is_playing(&self) -> bool {
        match self {
            Self::Buffer { .. } => true,
            Self::Streamed(source) => source.state.get() == StreamState::Playing,
        }
    }
    fn audio_node(&self) -> &AudioNode {
        match self {
            Self::Buffer { node, .. } => node.unchecked_ref(),
            Self::Streamed(source) => source.source.unchecked_ref(),
        }
    }
    pub(super) fn start(&self) -> Result<(), wasm_bindgen::JsValue> {
        match self {
            Self::Buffer {
                node,
                offset_seconds,
                ..
            } if *offset_seconds > 0.0 => {
                node.start_with_when_and_grain_offset(0.0, *offset_seconds)
            }
            Self::Buffer { node, .. } => node.start(),
            Self::Streamed(source) => {
                source.play();
                if source.state.get() == StreamState::Rejected {
                    Err(wasm_bindgen::JsValue::NULL)
                } else {
                    Ok(())
                }
            }
        }
    }
}
