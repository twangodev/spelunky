use super::{App, Screen, pause::SourceControllerStep};
use crate::{input::InputState, timing::FixedClock, viewport::Viewport};
use spelunky_core::{Game, RunState};

/// Presentation history becomes usable only after a tick in the current room.
/// A frame sampled before a menu action must not advance a newly resumed game.
pub(super) struct HostTiming {
    clock: FixedClock,
    last_frame: f64,
    generation: u64,
    alpha: f64,
    alpha_sample: Option<f64>,
    history_ready: bool,
}
impl Default for HostTiming {
    fn default() -> Self {
        Self {
            clock: FixedClock::new(),
            last_frame: 0.,
            generation: 0,
            alpha: 0.,
            alpha_sample: None,
            history_ready: false,
        }
    }
}
#[derive(Clone, Copy)]
pub(super) struct HostFrame {
    pub(super) sampled_at: f64,
    pub(super) elapsed: f64,
    generation: u64,
}
impl HostTiming {
    pub(super) fn reset(&mut self, now: f64) {
        self.clock.reset();
        self.last_frame = now;
        self.generation = self.generation.wrapping_add(1);
        self.history_ready = false;
        self.alpha_sample = None;
    }
    pub(super) fn reset_for_suspension(
        &mut self,
        now: f64,
        input: &mut InputState,
        source_controller_step: &mut SourceControllerStep,
    ) {
        self.reset(now);
        input.clear_for_suspension();
        source_controller_step.clear();
    }
    pub(super) fn begin_frame(&mut self, now: f64) -> HostFrame {
        let frame = HostFrame {
            sampled_at: now,
            elapsed: (now - self.last_frame).max(0.),
            generation: self.generation,
        };
        self.last_frame = now;
        frame
    }
    #[cfg(test)]
    pub(super) fn advance(&mut self, frame: HostFrame) -> crate::timing::FrameStep {
        self.advance_with_presentation_cap(frame, None)
    }
    pub(super) fn advance_with_presentation_cap(
        &mut self,
        frame: HostFrame,
        cap: Option<u32>,
    ) -> crate::timing::FrameStep {
        let elapsed = if frame.generation == self.generation {
            frame.elapsed
        } else {
            0.
        };
        let step = self.clock.advance_with_presentation_cap(elapsed, cap);
        self.alpha = step.alpha;
        self.alpha_sample = (frame.generation == self.generation && frame.sampled_at.is_finite())
            .then_some(frame.sampled_at);
        step
    }
    pub(super) fn advance_source_resume_tick(
        &mut self,
        sampled_at: f64,
        cap: Option<u32>,
    ) -> crate::timing::FrameStep {
        // Classic resolves Start/F1 in oScreen's Begin Step, then continues
        // into oGame's Step on that same logical source tick. screen() has
        // already reset the clock generation, so give only that admitted
        // source tick to the resumed game; never reuse the stale HostFrame's
        // elapsed time from before the transition.
        let frame = HostFrame {
            sampled_at,
            elapsed: 1. / f64::from(spelunky_core::TICK_RATE),
            generation: self.generation,
        };
        self.advance_with_presentation_cap(frame, cap)
    }
    pub(super) fn mark_history_ready(&mut self) {
        self.history_ready = true;
    }

    #[cfg(test)]
    pub(super) fn with_interpolation_for_test(alpha: f64) -> Self {
        Self {
            alpha,
            history_ready: true,
            ..Self::default()
        }
    }

    #[cfg(test)]
    pub(super) fn alpha_sample_for_test(&self) -> Option<f64> {
        self.alpha_sample
    }

    #[cfg(test)]
    pub(super) fn generation_for_test(&self) -> u64 {
        self.generation
    }

    pub(super) fn alpha(&self) -> f64 {
        if self.history_ready { self.alpha } else { 1. }
    }
    /// Account for update work without consuming it from the fixed clock.
    /// The next advance still receives the complete elapsed frame interval.
    pub(super) fn render_alpha(&self, now: f64, running: bool) -> f64 {
        let alpha = self.alpha();
        if !running || !self.history_ready {
            return alpha;
        }
        let Some(sampled_at) = self.alpha_sample else {
            return alpha;
        };
        if !now.is_finite() || now < sampled_at {
            return alpha;
        }
        (alpha + (now - sampled_at) * f64::from(spelunky_core::TICK_RATE)).clamp(0., 1.)
    }
}

pub(super) fn render_clock_running(
    screen: Screen,
    focused: bool,
    occluded: bool,
    game: Option<&Game>,
) -> bool {
    focused && !occluded && screen_ticks_world(screen, game)
}

fn screen_ticks_world(screen: Screen, game: Option<&Game>) -> bool {
    screen == Screen::Playing
        || (screen == Screen::Finished && game.is_some_and(|game| game.state == RunState::Dead))
}

pub(super) fn simulation_clock_running(
    screen: Screen,
    focused: bool,
    occluded: bool,
    game: Option<&Game>,
    sfx_preload_ready: bool,
) -> bool {
    sfx_preload_ready && render_clock_running(screen, focused, occluded, game)
}

/// Keep simulation activation aligned with the currently rendered world view.
/// Classic still advances at its fixed source tick rate; this only controls
/// which actors are in the viewport's active region on each admitted tick.
pub(super) fn configure_simulation_view(game: &mut Game, screen: Screen, viewport: Viewport) {
    let (width, height) = if screen_ticks_world(screen, Some(game)) {
        (f64::from(viewport.width), f64::from(viewport.height))
    } else {
        (spelunky_core::VIEW_WIDTH, spelunky_core::VIEW_HEIGHT)
    };
    game.set_simulation_view_extent(width, height)
        .expect("simulation view is a valid source-logical extent");
}

pub(super) fn ui_tick_clock_running(screen: Screen, focused: bool, occluded: bool) -> bool {
    focused
        && !occluded
        && matches!(
            screen,
            Screen::Pause | Screen::Settings | Screen::Editor | Screen::Donation
        )
}

pub(super) fn apply_sfx_startup_gate(
    screen: Screen,
    sfx_preload_ready: bool,
    preload_was_ready: &mut bool,
    now: f64,
    timing: &mut HostTiming,
    input: &mut InputState,
    source_controller_step: &mut SourceControllerStep,
) {
    let gameplay_screen = matches!(screen, Screen::Playing | Screen::Finished);
    if gameplay_screen {
        // Retire elapsed time during SFX warm-up and the frame sampled just
        // before the final decode. Discard input only while still loading.
        if !sfx_preload_ready {
            input.clear_gameplay();
            source_controller_step.clear();
        }
        if !sfx_preload_ready || !*preload_was_ready {
            timing.reset(now);
        }
    }
    *preload_was_ready = sfx_preload_ready;
}

impl App {
    pub(super) fn now(&self) -> f64 {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.epoch.elapsed().as_secs_f64()
        }
        #[cfg(target_arch = "wasm32")]
        {
            web_sys::window()
                .and_then(|w| w.performance())
                .map(|p| p.now() / 1000.)
                .unwrap_or_else(|| js_sys::Date::now() / 1000.)
        }
    }
}
