#[cfg(target_arch = "wasm32")]
use super::browser::{browser_window_attributes, set_browser_start_status};
use super::{
    App, Graphics, Screen, UserEvent, clock::simulation_clock_running, source_music_input_active,
};

use crate::{
    atlas::Atlas,
    input::classic_keyboard_key,
    performance::{FrameSample, start_timer},
    renderer::Renderer,
    viewport::Viewport,
};
use std::sync::Arc;
use winit::{
    application::ApplicationHandler,
    event::{MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow},
    keyboard::PhysicalKey,
    window::{Fullscreen, Window, WindowId},
};

#[cfg(target_arch = "wasm32")]
pub(super) use crate::timing::PresentationCadence as PresentationSchedule;

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub(super) struct PresentationSchedule {
    deadline: f64,
    previous_cap: Option<u32>,
}

#[cfg(not(target_arch = "wasm32"))]
impl PresentationSchedule {
    fn ready(&self, now: f64, _cap: Option<u32>) -> bool {
        crate::timing::presentation_deadline_reached(now, self.deadline)
    }

    fn presented(&mut self, frame_started: f64, cap: Option<u32>) {
        self.deadline = crate::timing::next_native_presentation_deadline(
            frame_started,
            self.deadline,
            self.previous_cap,
            cap,
        );
        self.previous_cap = cap;
    }

    fn seconds_until_ready(&self, now: f64) -> f64 {
        (self.deadline - now).max(0.)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn native_window_is_presentable(
    focused: bool,
    occluded: bool,
    width: u32,
    height: u32,
) -> bool {
    focused && !occluded && width > 0 && height > 0
}

pub(super) fn browser_frame_is_needed(ended: bool, focused: bool, occluded: bool) -> bool {
    !ended && focused && !occluded
}
pub(super) fn logical_pointer(x: f64, y: f64, width: u32, height: u32) -> [f32; 2] {
    Viewport::from_surface(width, height).logical_pointer(x, y)
}

/// Classic starts fullscreen. Browsers require a user gesture, so web startup
/// leaves the canvas in its already full-viewport layout and defers API entry.
pub(super) fn startup_fullscreen_attribute(
    browser_requires_gesture: bool,
    saved_preference: bool,
) -> Option<Fullscreen> {
    fullscreen_attribute(saved_preference && !browser_requires_gesture)
}

pub(super) fn fullscreen_attribute(saved_preference: bool) -> Option<Fullscreen> {
    saved_preference.then_some(Fullscreen::Borderless(None))
}

impl App {
    fn initialize_window(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        let attributes = Window::default_attributes()
            .with_title("Spelunky Classic - Rust")
            .with_fullscreen(startup_fullscreen_attribute(
                cfg!(target_arch = "wasm32"),
                self.store.data.settings.fullscreen,
            ));
        #[cfg(not(target_arch = "wasm32"))]
        let attributes = attributes.with_inner_size(winit::dpi::LogicalSize::new(960., 720.));
        #[cfg(target_arch = "wasm32")]
        let attributes = browser_window_attributes(attributes);
        let window = event_loop
            .create_window(attributes)
            .map_err(|error| error.to_string())?;
        let window = Arc::new(window);
        self.window = Some(window.clone());
        self.apply_source_cursor_visibility();
        #[cfg(target_arch = "wasm32")]
        {
            self.install_browser_shortcuts(&window);
            self.install_browser_listeners();
        }
        self.timing.reset(self.now());
        self.settings_changed();
        let atlas = Atlas::load()?;
        if let Some(proxy) = self.proxy.clone() {
            let task = async move {
                let result = Renderer::new(window, &atlas)
                    .await
                    .map(|renderer| Graphics { renderer, atlas });
                let _ = proxy.send_event(UserEvent::Ready(result));
            };
            #[cfg(not(target_arch = "wasm32"))]
            pollster::block_on(task);
            #[cfg(target_arch = "wasm32")]
            wasm_bindgen_futures::spawn_local(task);
        }
        Ok(())
    }
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            #[cfg(target_arch = "wasm32")]
            self.resume_browser_lifecycle();
        } else if let Err(error) = self.initialize_window(event_loop) {
            #[cfg(target_arch = "wasm32")]
            set_browser_start_status(Some(&error));
            self.toast(error);
            event_loop.exit();
        }
    }
    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        #[cfg(target_arch = "wasm32")]
        self.suspend_browser_lifecycle();
    }
    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Ready(Ok(mut graphics)) => {
                graphics.renderer.set_vsync(self.store.data.settings.vsync);
                if let Some(window) = &self.window {
                    let size = window.inner_size();
                    graphics.renderer.resize(size.width, size.height);
                }
                self.timing.reset(self.now());
                self.graphics = Some(graphics);
                #[cfg(target_arch = "wasm32")]
                set_browser_start_status(None);
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            UserEvent::Ready(Err(error)) => {
                eprintln!("Graphics initialization failed: {error}");
                #[cfg(target_arch = "wasm32")]
                set_browser_start_status(Some(&error));
                event_loop.exit()
            }
            #[cfg(target_arch = "wasm32")]
            UserEvent::BrowserFullscreenChanged(fullscreen) => {
                self.browser_fullscreen_changed(fullscreen)
            }
            #[cfg(target_arch = "wasm32")]
            UserEvent::BrowserWindowFocusChanged(focused) => self.set_focused(focused),
            #[cfg(target_arch = "wasm32")]
            UserEvent::Import(result) => {
                use crate::editor_io::{Import, Picker};
                match result {
                    Ok(Import::Level(name, text)) => self.import_level(name, text),
                    Ok(Import::Stats(report)) => self.import_classic_stats(&report),
                    Ok(Import::Folder(files)) => match self.import_level_directory(files) {
                        Ok(count) => self.toast(format!("IMPORTED {count} LEVELS")),
                        Err(error) => self.editor_error(error),
                    },
                    Err((Picker::Stats, error)) => self.toast(error),
                    Err((_, error)) => self.editor_error(error),
                }
            }
        }
    }
    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        // Winit emits LoopExiting for a non-persisted browser pagehide. That
        // path does not produce WindowEvent::CloseRequested, so flush the
        // latest source counters directly before the browser destroys WASM.
        if !self.exit_requested {
            self.exit_requested = true;
            self.persist_exit_state();
        }
    }
    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        if self.exit_requested {
            self.shutdown(event_loop);
            return;
        }
        if self
            .window
            .as_ref()
            .is_some_and(|window| window.id() != window_id)
        {
            return;
        }
        match event {
            WindowEvent::CloseRequested => self.shutdown(event_loop),
            WindowEvent::Resized(size) => {
                if let Some(graphics) = &mut self.graphics {
                    graphics.renderer.resize(size.width, size.height);
                }
                // A resize changes the editor's inverse projection even if
                // the mouse is stationary. End the old stroke before remapping.
                self.cancel_pointer_gestures(self.screen.settings_origin());
                if let Some([x, y]) = self.cursor_physical {
                    self.cursor = logical_pointer(x, y, size.width, size.height);
                }
            }
            WindowEvent::Focused(focused) => self.set_focused(focused),
            WindowEvent::Occluded(occluded) => {
                let was_occluded = std::mem::replace(&mut self.occluded, occluded);
                self.update_suspension(was_occluded != occluded);
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.control = modifiers.state().control_key()
            }
            // Winit restores held keys on focus gain. Ignore synthetic presses so a
            // previous Escape cannot resume play, but always process releases.
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } if let PhysicalKey::Code(physical_key) = event.physical_key
                && !(is_synthetic && event.state.is_pressed()) =>
            {
                let key = classic_keyboard_key(&event.logical_key, physical_key);
                let pressed = event.state.is_pressed();
                if pressed {
                    self.audio.unlock();
                }
                self.input.music_key(
                    key,
                    pressed,
                    event.repeat,
                    is_synthetic,
                    source_music_input_active(self.screen, &self.game),
                );
                if matches!(
                    self.screen,
                    Screen::Playing | Screen::Donation | Screen::Pause
                ) {
                    self.input.key(key, pressed, event.repeat);
                }
                if pressed && !event.repeat {
                    #[cfg(target_arch = "wasm32")]
                    let shortcut_control = self.browser_hooks.shortcut_control(physical_key);
                    #[cfg(not(target_arch = "wasm32"))]
                    let shortcut_control = None;
                    self.key(key, event.text.as_deref(), shortcut_control);
                    if self.exit_requested {
                        self.shutdown(event_loop);
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_physical = Some([position.x, position.y]);
                if let Some(window) = &self.window {
                    let size = window.inner_size();
                    self.cursor = logical_pointer(position.x, position.y, size.width, size.height);
                    self.pointer();
                }
            }
            WindowEvent::CursorLeft { .. } => self.window_cursor_left(),
            WindowEvent::MouseInput { state, button, .. } => {
                let pressed = state.is_pressed();
                let left_changed = button == MouseButton::Left && self.mouse_left != pressed;
                if pressed {
                    self.audio.unlock();
                }
                match button {
                    MouseButton::Left => self.mouse_left = pressed,
                    MouseButton::Right => self.mouse_right = pressed,
                    _ => {}
                }
                self.pointer();
                if left_changed {
                    self.left_button(state);
                }
            }
            WindowEvent::MouseWheel { delta, .. } if self.screen == Screen::Editor => {
                let vertical = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(position) => position.y as f32,
                };
                self.editor.wheel(vertical);
            }
            #[cfg(not(target_arch = "wasm32"))]
            WindowEvent::DroppedFile(path) => {
                if self.screen == Screen::Stats {
                    match std::fs::read(&path) {
                        Ok(bytes) => {
                            let text = spelunky_core::level::decode_classic_text_bytes(&bytes);
                            self.import_classic_stats(&text);
                        }
                        Err(error) => self.toast(format!("IMPORT FAILED: {error}")),
                    }
                } else {
                    match crate::editor_io::read_native_level_contents(&path) {
                        Ok(text) => self.import_level(path.to_string_lossy().into_owned(), text),
                        Err(error) => self.toast(format!("IMPORT FAILED: {error}")),
                    }
                }
            }
            WindowEvent::RedrawRequested => self.redraw(event_loop),
            _ => {}
        }
    }
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        #[cfg(target_arch = "wasm32")]
        {
            // Winit's web request_redraw is requestAnimationFrame. Keep one RAF
            // chain instead of polling browser tasks between display frames.
            event_loop.set_control_flow(ControlFlow::Wait);
            if !browser_frame_is_needed(self.browser_ended, self.focused, self.occluded) {
                return;
            }
            if let Some(window) = &self.window {
                window.request_redraw();
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(window) = self.window.as_ref().filter(|window| {
                let size = window.inner_size();
                native_window_is_presentable(self.focused, self.occluded, size.width, size.height)
            }) else {
                // Classic freezes on focus loss. Do not keep requesting redraws
                // or rebuilding scenes when the native surface cannot be seen.
                // Focus/occlusion/resize events wake the loop and schedule the
                // next frame when the window becomes presentable again.
                event_loop.set_control_flow(ControlFlow::Wait);
                return;
            };
            let delay = self.presentation_schedule.seconds_until_ready(self.now());
            if delay > 0. {
                event_loop.set_control_flow(ControlFlow::WaitUntil(
                    std::time::Instant::now() + std::time::Duration::from_secs_f64(delay),
                ));
            } else {
                event_loop.set_control_flow(ControlFlow::Poll);
                window.request_redraw();
            }
        }
    }
}

impl App {
    fn redraw(&mut self, event_loop: &ActiveEventLoop) {
        if !browser_frame_is_needed(self.browser_ended, self.focused, self.occluded) {
            return;
        }
        let frame_started = self.now();
        #[cfg(target_arch = "wasm32")]
        if self.graphics.is_none() {
            // Renderer initialization is asynchronous in the browser.
            // Keep the source simulation frozen until the first renderer
            // is ready instead of consuming startup time in hidden frames.
            return;
        }
        if !self
            .presentation_schedule
            .ready(frame_started, self.store.data.settings.frame_cap)
        {
            // Sample browser controllers at display cadence. InputState keeps
            // their edges until the next presented frame updates the game.
            #[cfg(target_arch = "wasm32")]
            self.input.update_gamepad();
            return;
        }
        let profile = self.profiler.enabled;
        let mut sample = FrameSample::default();
        let elapsed_ms = start_timer(profile);
        self.update();
        sample.update_ms = elapsed_ms();
        if self.exit_requested {
            self.shutdown(event_loop);
            return;
        }
        // Sample once after simulation; scene and diagnostics share this fraction.
        let alpha = self.timing.render_alpha(
            self.now(),
            simulation_clock_running(
                self.screen,
                self.focused,
                self.occluded,
                self.audio.sfx_preload_ready(),
            ),
        );
        let elapsed_ms = start_timer(profile);
        let mut buffers = std::mem::take(&mut self.scene_buffers);
        self.draw(alpha, &mut buffers);
        sample.scene_ms = elapsed_ms();
        sample.quads = buffers.quads.len();
        #[cfg(target_arch = "wasm32")]
        self.publish_frame_diagnostics(alpha);
        if let Some(window) = &self.window {
            window.pre_present_notify();
        }
        let result = match &mut self.graphics {
            Some(graphics) => {
                graphics
                    .renderer
                    .render(&buffers.quads, [0.0, 0.0, 0.0, 1.0], profile)
            }
            None => Ok(Default::default()),
        };
        self.scene_buffers = buffers;
        if profile {
            sample.render = result.as_ref().copied().unwrap_or_default();
            self.profiler.record(frame_started, sample);
        }
        match result {
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                if let (Some(graphics), Some(window)) = (&mut self.graphics, &self.window) {
                    let size = window.inner_size();
                    graphics.renderer.resize(size.width, size.height)
                }
            }
            Err(wgpu::SurfaceError::OutOfMemory) => event_loop.exit(),
            _ => {}
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.presentation_schedule
            .presented(frame_started, self.store.data.settings.frame_cap);
    }
}
