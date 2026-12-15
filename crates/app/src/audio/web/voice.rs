//! The browser owns the three linked nodes and their play promise.
use wasm_bindgen::prelude::*;
use web_sys::{AudioBuffer, AudioContext};

#[wasm_bindgen(module = "/src/audio/web/voice.js")]
extern "C" {
    pub(super) type Voice;
    #[wasm_bindgen(catch)]
    pub(super) fn buffered(
        context: &AudioContext,
        data: &AudioBuffer,
        offset: f64,
    ) -> Result<Voice, JsValue>;
    #[wasm_bindgen(catch)]
    pub(super) fn stream(
        context: &AudioContext,
        url: &str,
        looping: bool,
        rate: f32,
    ) -> Result<Voice, JsValue>;
    #[wasm_bindgen(method, catch)]
    pub(super) fn start(this: &Voice, gain: f32, pan: f32) -> Result<(), JsValue>;
    #[wasm_bindgen(method, js_name = setGain)]
    pub(super) fn set_gain(this: &Voice, gain: f32);
    #[wasm_bindgen(method, js_name = setPan)]
    pub(super) fn set_pan(this: &Voice, pan: f32);
    #[wasm_bindgen(method, js_name = setStreamRate)]
    pub(super) fn set_stream_rate(this: &Voice, rate: f32);
    #[wasm_bindgen(method, js_name = isFinished)]
    pub(super) fn is_finished(this: &Voice, now: f64) -> bool;
    #[wasm_bindgen(method)]
    pub(super) fn rejected(this: &Voice) -> bool;
    #[wasm_bindgen(method)]
    pub(super) fn pause(this: &Voice);
    #[wasm_bindgen(method)]
    pub(super) fn resume(this: &Voice);
    #[wasm_bindgen(method)]
    pub(super) fn stop(this: &Voice);
}

impl Voice {
    pub(super) fn mute_and_stop(&self) {
        self.set_gain(0.0);
        self.stop();
    }
}
