use super::clear_control_on_focus_loss;
#[cfg(target_arch = "wasm32")]
use super::{App, Screen, UserEvent};

#[cfg(any(target_arch = "wasm32", test))]
pub(super) fn browser_resume_focus(document_focused: bool, active_element_is_canvas: bool) -> bool {
    document_focused && active_element_is_canvas
}

#[cfg(any(test, target_arch = "wasm32"))]
pub(super) fn clear_control_for_browser_lifecycle_suspension(control: &mut bool) {
    clear_control_on_focus_loss(control, false);
}

#[cfg(any(test, target_arch = "wasm32"))]
pub(super) fn reconcile_fullscreen_preference(saved: &mut bool, actual: bool) -> bool {
    let changed = *saved != actual;
    *saved = actual;
    changed
}

#[cfg(target_arch = "wasm32")]
pub(super) use platform::*;

#[cfg(target_arch = "wasm32")]
mod platform {
    use super::*;
    use wasm_bindgen::prelude::*;
    use web_sys::HtmlCanvasElement;
    use winit::platform::web::{WindowAttributesExtWebSys, WindowExtWebSys};

    type Observer = Closure<dyn FnMut(bool)>;

    #[wasm_bindgen(module = "/src/browser.js")]
    extern "C" {
        #[wasm_bindgen(js_name = observeFocus, catch)]
        fn observe_focus(
            canvas: &HtmlCanvasElement,
            focus: &Observer,
        ) -> Result<js_sys::Function, JsValue>;
        #[wasm_bindgen(js_name = observeFullscreen, catch)]
        fn observe_fullscreen(fullscreen: &Observer) -> Result<js_sys::Function, JsValue>;
        #[wasm_bindgen(js_name = fullscreenActive)]
        pub(in super::super) fn browser_fullscreen_active() -> bool;
        #[wasm_bindgen(js_name = toggleFullscreen)]
        pub(in super::super) fn toggle_browser_fullscreen();
        #[wasm_bindgen(js_name = publishPause)]
        fn publish_pause(open: bool);
        #[wasm_bindgen(js_name = setStatus)]
        fn set_status(message: &str, kind: &str);
    }

    struct WindowObserver {
        unsubscribe: js_sys::Function,
        _callback: Observer,
    }

    impl Drop for WindowObserver {
        fn drop(&mut self) {
            let _ = self.unsubscribe.call0(&JsValue::UNDEFINED);
        }
    }

    #[derive(Default)]
    pub(in super::super) struct BrowserHooks {
        focus: Option<WindowObserver>,
        fullscreen: Option<WindowObserver>,
        shortcuts: Option<crate::browser_shortcuts::BrowserShortcutModifiers>,
    }

    impl BrowserHooks {
        pub(in super::super) fn shortcut_control(
            &self,
            key: winit::keyboard::KeyCode,
        ) -> Option<bool> {
            self.shortcuts
                .as_ref()
                .and_then(|observer| observer.take(key))
        }
    }

    pub(in super::super) fn browser_window_attributes(
        attributes: winit::window::WindowAttributes,
    ) -> winit::window::WindowAttributes {
        let canvas = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.get_element_by_id("spelunky-canvas"))
            .and_then(|element| element.dyn_into::<HtmlCanvasElement>().ok());
        attributes.with_canvas(canvas).with_prevent_default(true)
    }

    pub(in super::super) fn publish_browser_pause_menu_state(screen: Screen) {
        publish_pause(screen.pause_menu_open());
    }

    pub(in super::super) fn set_browser_start_status(error: Option<&str>) {
        match error {
            Some(error) => set_status(error, "error"),
            None => set_status("", ""),
        }
    }

    pub(in super::super) fn set_browser_ended_status() {
        set_status(
            "The game has ended. You may close or reload this tab.",
            "ended",
        );
    }

    impl App {
        pub(in super::super) fn resume_browser_lifecycle(&mut self) {
            self.install_browser_listeners();
            if let Some(document) = web_sys::window().and_then(|window| window.document()) {
                self.occluded = document.hidden();
                if let Ok(document_focused) = document.has_focus() {
                    let canvas_focused = self
                        .window
                        .as_ref()
                        .and_then(|window| window.canvas())
                        .zip(document.active_element())
                        .is_some_and(|(canvas, active)| {
                            canvas.unchecked_into::<web_sys::Element>() == active
                        });
                    self.focused = browser_resume_focus(document_focused, canvas_focused);
                }
            }
            self.reset_timing_for_suspension();
            self.publish_lifecycle_diagnostics();
            self.apply_audio_policy();
            if !self.occluded
                && let Some(window) = &self.window
            {
                window.request_redraw();
            }
        }

        pub(in super::super) fn install_browser_listeners(&mut self) {
            let Some(proxy) = self.proxy.clone() else {
                return;
            };
            if self.browser_hooks.fullscreen.is_none() {
                let sender = proxy.clone();
                let callback = Observer::new(move |value| {
                    let _ = sender.send_event(UserEvent::BrowserFullscreenChanged(value));
                });
                match observe_fullscreen(&callback) {
                    Ok(unsubscribe) => {
                        self.browser_hooks.fullscreen = Some(WindowObserver {
                            unsubscribe,
                            _callback: callback,
                        })
                    }
                    Err(error) => self.toast(format!("Cannot observe fullscreen state: {error:?}")),
                }
            }
            if self.browser_hooks.focus.is_none()
                && let Some(canvas) = self.window.as_ref().and_then(|window| window.canvas())
            {
                let callback = Observer::new(move |value| {
                    let _ = proxy.send_event(UserEvent::BrowserWindowFocusChanged(value));
                });
                match observe_focus(&canvas, &callback) {
                    Ok(unsubscribe) => {
                        self.browser_hooks.focus = Some(WindowObserver {
                            unsubscribe,
                            _callback: callback,
                        })
                    }
                    Err(error) => {
                        self.toast(format!("Cannot observe browser focus state: {error:?}"))
                    }
                }
            }
        }

        pub(in super::super) fn install_browser_shortcuts(
            &mut self,
            window: &winit::window::Window,
        ) {
            if let Some(canvas) = window.canvas() {
                match crate::browser_shortcuts::BrowserShortcutModifiers::new(canvas) {
                    Ok(observer) => self.browser_hooks.shortcuts = Some(observer),
                    Err(error) => self.toast(error),
                }
            }
        }

        pub(in super::super) fn suspend_browser_lifecycle(&mut self) {
            clear_control_for_browser_lifecycle_suspension(&mut self.control);
            self.occluded = true;
            self.reset_timing_for_suspension();
            self.publish_lifecycle_diagnostics();
            self.apply_audio_policy();
        }

        pub(in super::super) fn browser_fullscreen_changed(&mut self, fullscreen: bool) {
            if reconcile_fullscreen_preference(&mut self.store.data.settings.fullscreen, fullscreen)
            {
                if let Err(error) = self.store.save() {
                    self.toast(error);
                }
            }
        }
    }
}
