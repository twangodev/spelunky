//! Derive edges for held-only callers at the admitted frame boundary.

use crate::{Game, InputFrame};

const LEFT: &str = "input_frame_left";
const RIGHT: &str = "input_frame_right";
const ATTACK: &str = "input_frame_attack";
const UP: &str = "input_frame_up";
const DOWN: &str = "input_frame_down";

impl Game {
    /// Retire adapter-held history when a host discards gameplay controls.
    /// Source controller keys stay cached until their next actual sample.
    pub fn clear_direction_input_history(&mut self) {
        for key in [LEFT, RIGHT, ATTACK, UP, DOWN] {
            self.data.remove(key);
        }
    }

    /// Normalize held-only callers against actual input frames, independently
    /// of whether the Player controller is active. Explicit device edges win.
    /// Repeating this on an already normalized frame is idempotent.
    pub(crate) fn normalize_direction_releases(&mut self, input: &InputFrame) -> InputFrame {
        let mut frame = *input;
        frame.left_released |= self.remember_held(LEFT, input.left) && !input.left;
        frame.right_released |= self.remember_held(RIGHT, input.right) && !input.right;
        frame
    }

    /// Held-only action compatibility belongs to admitted engine frames,
    /// never to a Player or cinematic callback cache. Explicit device edges
    /// remain independently authoritative, including short taps and OR holds.
    pub(crate) fn normalize_action_edges(&mut self, input: &InputFrame) -> InputFrame {
        let mut frame = *input;
        frame.attack_released |= self.remember_held(ATTACK, input.attack) && !input.attack;
        frame.up_pressed |= !self.remember_held(UP, input.up) && input.up;
        frame.down_pressed |= !self.remember_held(DOWN, input.down) && input.down;
        frame
    }

    fn remember_held(&mut self, key: &str, held: bool) -> bool {
        let previous = if held {
            self.data.insert(key.into(), 1.0)
        } else {
            self.data.remove(key)
        };
        previous == Some(1.0)
    }
}
