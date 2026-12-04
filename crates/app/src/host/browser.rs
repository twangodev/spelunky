use super::clear_control_on_focus_loss;
#[cfg(target_arch = "wasm32")]
use super::{App, Screen, UserEvent};

#[cfg(target_arch = "wasm32")]
type EventListener = wasm_bindgen::closure::Closure<dyn FnMut(web_sys::Event)>;

#[cfg(target_arch = "wasm32")]
#[derive(Default)]
pub(super) struct BrowserHooks {
    focus: Option<EventListener>,
    fullscreen: Option<EventListener>,
    shortcuts: Option<crate::browser_shortcuts::BrowserShortcutModifiers>,
}

#[cfg(target_arch = "wasm32")]
impl BrowserHooks {
    pub(super) fn shortcut_control(&self, key: winit::keyboard::KeyCode) -> Option<bool> {
        self.shortcuts
            .as_ref()
            .and_then(|observer| observer.take(key))
    }
}

#[cfg(target_arch = "wasm32")]
fn browser_document() -> Option<web_sys::Document> {
    web_sys::window().and_then(|window| window.document())
}

#[cfg(target_arch = "wasm32")]
fn browser_element(id: &str) -> Option<web_sys::Element> {
    browser_document()?.get_element_by_id(id)
}

#[cfg(target_arch = "wasm32")]
pub(super) fn browser_window_attributes(
    attributes: winit::window::WindowAttributes,
) -> winit::window::WindowAttributes {
    use wasm_bindgen::JsCast;
    use winit::platform::web::WindowAttributesExtWebSys;

    let canvas = browser_element("spelunky-canvas")
        .and_then(|element| element.dyn_into::<web_sys::HtmlCanvasElement>().ok());
    attributes.with_canvas(canvas).with_prevent_default(true)
}

#[cfg(target_arch = "wasm32")]
const PAUSE_MENU_STATE_EVENT: &str = "spelunky-pause-menu-state";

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
pub(super) fn publish_browser_pause_menu_state(screen: Screen, settings_return: Screen) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let open =
        screen == Screen::Pause || (screen == Screen::Settings && settings_return == Screen::Pause);
    let _ = js_sys::Reflect::set(
        &window,
        &wasm_bindgen::JsValue::from_str("__spelunkyPauseMenuOpen"),
        &wasm_bindgen::JsValue::from_bool(open),
    );
    if let Ok(event) = web_sys::Event::new(PAUSE_MENU_STATE_EVENT) {
        let _ = window.dispatch_event(&event);
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) fn set_browser_start_status(error: Option<&str>) {
    let Some(status) = browser_element("status") else {
        return;
    };
    if let Some(error) = error {
        status.set_text_content(Some(error));
        let _ = status.remove_attribute("hidden");
        let _ = status.set_attribute("class", "error");
    } else {
        let _ = status.set_attribute("hidden", "");
        let _ = status.remove_attribute("class");
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) fn set_browser_ended_status() {
    let Some(status) = browser_element("status") else {
        return;
    };
    status.set_text_content(Some(
        "The game has ended. You may close or reload this tab.",
    ));
    let _ = status.remove_attribute("hidden");
    let _ = status.set_attribute("class", "ended");
}

#[cfg(target_arch = "wasm32")]
pub(super) fn toggle_browser_fullscreen() {
    use wasm_bindgen::{JsCast, JsValue};
    let Some(document) = browser_document() else {
        return;
    };
    let active = browser_fullscreen_active_for(&document);
    let (target, methods): (JsValue, &[&str]) = if active {
        (
            document.clone().into(),
            &["exitFullscreen", "webkitExitFullscreen"],
        )
    } else if let Some(root) = document.document_element() {
        (
            root.into(),
            &[
                "requestFullscreen",
                "webkitRequestFullscreen",
                "webkitRequestFullScreen",
            ],
        )
    } else {
        return;
    };
    // web-sys 0.3.91's generated fullscreen methods discard the DOM Promise.
    // Invoke the platform method directly to retain and handle its rejection.
    // The fullscreenchange event, rather than the request itself, updates the
    // saved setting so rejected requests cannot leave it out of sync.
    let result = call_browser_fullscreen_method(&target, methods);
    match result {
        Ok(value) => {
            if let Ok(promise) = value.dyn_into::<js_sys::Promise>() {
                wasm_bindgen_futures::spawn_local(async move {
                    if wasm_bindgen_futures::JsFuture::from(promise).await.is_err() {
                        browser_fullscreen_failed();
                    }
                    focus_browser_canvas();
                });
            } else {
                focus_browser_canvas();
            }
        }
        Err(_) => {
            browser_fullscreen_failed();
            focus_browser_canvas();
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn call_browser_fullscreen_method(
    target: &wasm_bindgen::JsValue,
    methods: &[&str],
) -> Result<wasm_bindgen::JsValue, wasm_bindgen::JsValue> {
    use wasm_bindgen::JsCast;
    for method in methods {
        let value = js_sys::Reflect::get(target, &(*method).into())?;
        if let Ok(function) = value.dyn_into::<js_sys::Function>() {
            return function.call0(target);
        }
    }
    Err(wasm_bindgen::JsValue::from_str(
        "Fullscreen API is unavailable",
    ))
}

#[cfg(target_arch = "wasm32")]
pub(super) fn browser_fullscreen_active() -> bool {
    browser_document().is_some_and(|document| browser_fullscreen_active_for(&document))
}

#[cfg(target_arch = "wasm32")]
fn browser_fullscreen_active_for(document: &web_sys::Document) -> bool {
    use wasm_bindgen::JsValue;
    if document.fullscreen_element().is_some() {
        return true;
    }
    let document: JsValue = document.clone().into();
    js_sys::Reflect::get(&document, &"webkitFullscreenElement".into())
        .is_ok_and(|element| !element.is_null() && !element.is_undefined())
}

#[cfg(target_arch = "wasm32")]
fn browser_fullscreen_failed() {
    const MESSAGE: &str = "Could not change fullscreen. Use your browser's fullscreen controls.";
    if let Some(status) = browser_element("fullscreen-status") {
        status.set_text_content(Some(MESSAGE));
        let _ = status.remove_attribute("hidden");
    }
}

#[cfg(target_arch = "wasm32")]
fn browser_fullscreen_succeeded() {
    if let Some(status) = browser_element("fullscreen-status") {
        let _ = status.set_attribute("hidden", "");
        let _ = status.remove_attribute("class");
        status.set_text_content(None);
    }
}

#[cfg(target_arch = "wasm32")]
fn focus_browser_canvas() {
    use wasm_bindgen::JsCast;
    let Some(document) = browser_document() else {
        return;
    };
    if document.has_focus().unwrap_or(false) {
        if let Some(canvas) = document
            .get_element_by_id("spelunky-canvas")
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = canvas.focus();
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl App {
    pub(super) fn resume_browser_lifecycle(&mut self) {
        self.install_browser_listeners();
        if let Some(document) = browser_document() {
            self.occluded = document.hidden();
            if let Ok(document_focused) = document.has_focus() {
                use wasm_bindgen::JsCast;
                use winit::platform::web::WindowExtWebSys;

                let canvas_focused = self
                    .window
                    .as_ref()
                    .and_then(|window| window.canvas())
                    .zip(document.active_element())
                    .is_some_and(|(canvas, active_element)| {
                        let canvas: web_sys::Element = canvas.unchecked_into();
                        active_element == canvas
                    });
                self.focused = browser_resume_focus(document_focused, canvas_focused);
            }
        }
        self.reset_timing_for_suspension();
        self.apply_audio_policy();
        if !self.occluded
            && let Some(window) = &self.window
        {
            window.request_redraw();
        }
    }
    fn install_browser_focus_listener(&mut self) {
        use wasm_bindgen::JsCast;
        use winit::platform::web::WindowExtWebSys;

        if self.browser_hooks.focus.is_some() {
            return;
        }
        let Some(browser_window) = web_sys::window() else {
            return;
        };
        let Some(document) = browser_window.document() else {
            return;
        };
        let Some(canvas) = self.window.as_ref().and_then(|window| window.canvas()) else {
            return;
        };
        let canvas: web_sys::Element = canvas.unchecked_into();
        let focus_canvas = canvas.clone();
        let Some(proxy) = self.proxy.clone() else {
            return;
        };
        let listener =
            wasm_bindgen::closure::Closure::wrap(Box::new(move |event: web_sys::Event| {
                // The canvas can remain the active DOM element while its
                // browser window loses OS focus. Also observe canvas focus
                // directly: after a browser restore Winit can suppress a
                // focus event because its cached canvas state is stale.
                let focused = event.type_() == "focus"
                    && document.has_focus().unwrap_or(false)
                    && document
                        .active_element()
                        .is_some_and(|active_element| active_element == focus_canvas);
                let _ = proxy.send_event(UserEvent::BrowserWindowFocusChanged(focused));
            }) as Box<dyn FnMut(web_sys::Event)>);
        let callback = listener.as_ref().unchecked_ref();
        let registrations: [(&web_sys::EventTarget, &str, &str); 4] = [
            (browser_window.unchecked_ref(), "blur", "browser"),
            (browser_window.unchecked_ref(), "focus", "browser"),
            (canvas.unchecked_ref(), "blur", "game canvas"),
            (canvas.unchecked_ref(), "focus", "game canvas"),
        ];
        for (index, (target, event, scope)) in registrations.iter().copied().enumerate() {
            if let Err(error) = target.add_event_listener_with_callback(event, callback) {
                for &(target, event, _) in &registrations[..index] {
                    let _ = target.remove_event_listener_with_callback(event, callback);
                }
                self.toast(format!("Cannot observe {scope} focus state: {error:?}"));
                return;
            }
        }
        self.browser_hooks.focus = Some(listener);
    }
    fn install_browser_fullscreen_listener(&mut self) {
        use wasm_bindgen::JsCast;
        if self.browser_hooks.fullscreen.is_some() {
            return;
        }
        let Some(document) = browser_document() else {
            return;
        };
        let Some(proxy) = self.proxy.clone() else {
            return;
        };
        let listener =
            wasm_bindgen::closure::Closure::wrap(Box::new(move |_event: web_sys::Event| {
                let _ = proxy.send_event(UserEvent::BrowserFullscreenChanged(
                    browser_fullscreen_active(),
                ));
            }) as Box<dyn FnMut(web_sys::Event)>);
        let callback = listener.as_ref().unchecked_ref();
        if let Err(error) = document.add_event_listener_with_callback("fullscreenchange", callback)
        {
            self.toast(format!("Cannot observe fullscreen state: {error:?}"));
            return;
        }
        // Safari's prefixed event is still used by older WebKit fullscreen APIs.
        let _ = document.add_event_listener_with_callback("webkitfullscreenchange", callback);
        self.browser_hooks.fullscreen = Some(listener);
    }
    pub(super) fn install_browser_listeners(&mut self) {
        self.install_browser_fullscreen_listener();
        self.install_browser_focus_listener();
    }

    pub(super) fn install_browser_shortcuts(&mut self, window: &winit::window::Window) {
        use winit::platform::web::WindowExtWebSys;

        if let Some(canvas) = window.canvas() {
            match crate::browser_shortcuts::BrowserShortcutModifiers::new(canvas) {
                Ok(observer) => self.browser_hooks.shortcuts = Some(observer),
                Err(error) => self.toast(error),
            }
        }
    }

    pub(super) fn suspend_browser_lifecycle(&mut self) {
        // A persisted page can freeze before visibility or modifier events
        // arrive. Resumed will reconcile the document and canvas state.
        clear_control_for_browser_lifecycle_suspension(&mut self.control);
        self.occluded = true;
        self.reset_timing_for_suspension();
        self.apply_audio_policy();
    }

    pub(super) fn browser_fullscreen_changed(&mut self, fullscreen: bool) {
        if reconcile_fullscreen_preference(&mut self.store.data.settings.fullscreen, fullscreen) {
            if let Err(error) = self.store.save() {
                self.toast(error);
            }
        }
        browser_fullscreen_succeeded();
    }
}
