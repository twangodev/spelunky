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

impl Audio {
    /// Source stopAllMusic addresses named resources, including literal
    /// playSound(musTitle) voices. `stop_music` remains lane-local for host
    /// transitions that do not represent a source stopAllMusic call.
    pub fn stop_all_music(&mut self) {
        self.stop_music();
        for name in assets::MUSIC_RESOURCES {
            self.stop_sound(name);
        }
    }
}
