//! Native Chromium child view in a GPUI Fast composition surface.
//! Integration follows zebkit's `examples/gpui-browser`: X11 pixels,
//! AppKit points, Win32 pixels; all engine work stays on the main thread.
use futures::{FutureExt, StreamExt};
use gpui_kit::{App, Bounds, Pixels, Task, Window, WindowCompositionSurface};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{cell::Cell, path::Path, time::Duration};

pub fn start(profile: &Path, mut args: Vec<String>, cx: &mut App) -> Result<Task<()>, String> {
    std::fs::create_dir_all(profile).map_err(|e| e.to_string())?;
    if cfg!(target_os = "linux") {
        args.push("--ozone-platform=x11".into());
    }
    let (wake, mut messages) = futures::channel::mpsc::unbounded();
    zebkit::set_wakeup(move |delay| {
        let _ = wake.unbounded_send(std::time::Instant::now() + delay);
    });
    let settings = serde_json::json!({"profileDirectory":profile,"applicationIntegration":false});
    zebkit::init_with_settings(args, &settings.to_string()).map_err(|e| e.to_string())?;
    Ok(cx.spawn(async move |cx| {
        loop {
            zebkit::pump();
            // X11's engine connection also needs regular dispatch for input.
            let mut deadline = std::time::Instant::now() + Duration::from_millis(16);
            loop {
                let timer = cx
                    .background_executor()
                    .timer(deadline.saturating_duration_since(std::time::Instant::now()));
                futures::select_biased! {
                    message = messages.next() => match message {
                        Some(at) => deadline = deadline.min(at),
                        None => return,
                    },
                    _ = timer.fuse() => break,
                }
                if deadline <= std::time::Instant::now() {
                    break;
                }
            }
        }
    }))
}

pub struct Browser {
    pub view: zebkit::View,
    surface: Option<WindowCompositionSurface>,
    bounds: Cell<Option<(i32, i32, i32, i32)>>,
    visible: Cell<bool>,
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    window: usize,
    #[cfg(target_os = "linux")]
    keys: Option<(std::sync::Arc<x11rb::rust_connection::RustConnection>, u32)>,
}

impl Browser {
    pub fn new(window: &mut Window) -> Result<Self, String> {
        let surface = if cfg!(target_os = "windows") {
            None
        } else {
            Some(
                window
                    .enable_window_composition()
                    .and_then(|composition| composition.create_native_surface())
                    .map_err(|e| format!("Cannot create the browser composition surface: {e}"))?,
            )
        };
        let own = window
            .window_handle()
            .ok()
            .and_then(|h| native_handle(&h.as_raw()))
            .ok_or("This desktop window has no supported native handle")?;
        let parent = match &surface {
            Some(surface) => {
                let handle = surface
                    .platform_surface()
                    .and_then(|s| s.platform_handle())
                    .map_err(|e| e.to_string())?;
                handle
                    .downcast_ref::<RawWindowHandle>()
                    .and_then(native_handle)
                    .or_else(|| handle.downcast_ref::<usize>().copied())
                    .ok_or("Unsupported browser composition handle")?
            }
            None => own,
        };
        // Initialize the native Chromium widget before moving it to the host
        // on Win32 and AppKit. Its temporary window is hidden on attachment.
        let options = if cfg!(any(target_os = "windows", target_os = "macos")) {
            r#"{"show":true}"#
        } else {
            r#"{"show":false}"#
        };
        let view = zebkit::View::new_with_options(None, options).map_err(|e| e.to_string())?;
        view.attach_native(parent, 0, 0, 1, 1)
            .map_err(|e| e.to_string())?;
        view.set_visible(false);
        Ok(Self {
            view,
            surface,
            bounds: Cell::new(None),
            visible: Cell::new(false),
            window: own,
            #[cfg(target_os = "linux")]
            keys: keyboard_proxy(own as u32),
        })
    }

    pub fn layout(&self, area: Bounds<Pixels>, scale: f32) {
        let physical = area.to_device_pixels(scale);
        if let Some(surface) = &self.surface {
            if let Ok(surface) = surface.platform_surface() {
                let _ = surface.set_bounds(physical);
            }
        }
        let bounds = if self.surface.is_some() {
            if cfg!(target_os = "macos") {
                (
                    0,
                    0,
                    f32::from(area.size.width) as i32,
                    f32::from(area.size.height) as i32,
                )
            } else {
                (0, 0, physical.size.width.0, physical.size.height.0)
            }
        } else {
            (
                physical.origin.x.0,
                physical.origin.y.0,
                physical.size.width.0,
                physical.size.height.0,
            )
        };
        if self.bounds.get() != Some(bounds) {
            self.bounds.set(Some(bounds));
            self.view
                .set_bounds(bounds.0, bounds.1, bounds.2.max(1), bounds.3.max(1));
        }
    }

    pub fn visible(&self, visible: bool) {
        if self.visible.replace(visible) == visible {
            return;
        }
        self.view.set_visible(visible);
        if let Some(surface) = &self.surface {
            if let Ok(surface) = surface.platform_surface() {
                let _ = surface.set_visible(visible);
            }
        }
        // A hidden page must not keep the keyboard: hand it back to the app,
        // otherwise shortcuts and typing are lost after leaving a definition.
        if !visible {
            self.focus_ui();
        }
    }

    /// GPUI already focuses its native window on pointer input. Preserve that
    /// focus so a menu opened by this same click does not receive a late blur.
    pub fn focus_ui_on_pointer(&self) {
        #[cfg(target_os = "linux")]
        if let Some((connection, _)) = &self.keys {
            use x11rb::protocol::xproto::ConnectionExt;
            if connection
                .get_input_focus()
                .ok()
                .and_then(|reply| reply.reply().ok())
                .is_some_and(|reply| reply.focus == self.window as u32)
            {
                return;
            }
        }
        self.focus_ui();
    }

    pub fn focus_ui(&self) {
        #[cfg(target_os = "linux")]
        if let Some((connection, keys)) = &self.keys {
            use x11rb::{
                connection::Connection,
                protocol::xproto::{ConnectionExt, InputFocus},
            };
            if connection
                .get_input_focus()
                .ok()
                .and_then(|reply| reply.reply().ok())
                .is_some_and(|reply| reply.focus == *keys)
            {
                return;
            }
            let _ = connection.set_input_focus(InputFocus::NONE, x11rb::NONE, x11rb::CURRENT_TIME);
            let _ = connection.set_input_focus(InputFocus::PARENT, *keys, x11rb::CURRENT_TIME);
            let _ = connection.flush();
        }
        #[cfg(target_os = "windows")]
        unsafe {
            #[link(name = "user32")]
            unsafe extern "system" {
                fn SetFocus(window: usize) -> usize;
            }
            SetFocus(self.window);
        }
        #[cfg(target_os = "macos")]
        unsafe {
            use objc2::{msg_send, runtime::AnyObject};
            let view = self.window as *mut AnyObject;
            let window: *mut AnyObject = msg_send![view, window];
            let _: bool = msg_send![window, makeFirstResponder: view];
        }
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        // On Windows the engine closes the view after GPUI has released its window.
        #[cfg(not(target_os = "windows"))]
        self.view.close();
        #[cfg(target_os = "linux")]
        if let Some((connection, keys)) = &self.keys {
            use x11rb::{connection::Connection, protocol::xproto::ConnectionExt};
            let _ = connection.destroy_window(*keys);
            let _ = connection.flush();
        }
    }
}

fn native_handle(handle: &RawWindowHandle) -> Option<usize> {
    match handle {
        RawWindowHandle::AppKit(h) => Some(h.ns_view.as_ptr() as usize),
        RawWindowHandle::Win32(h) => Some(h.hwnd.get() as usize),
        RawWindowHandle::Xlib(h) => Some(h.window as usize),
        RawWindowHandle::Xcb(h) => Some(h.window.get() as usize),
        _ => None,
    }
}

// A focused X11 parent gives keys to the child under the pointer. Give the
// GPUI inputs a sibling input-only window and forward its key events instead.
#[cfg(target_os = "linux")]
fn keyboard_proxy(
    parent: u32,
) -> Option<(std::sync::Arc<x11rb::rust_connection::RustConnection>, u32)> {
    use x11rb::{
        connection::Connection,
        protocol::{Event, xproto::*},
    };
    let (connection, _) = x11rb::connect(None).ok()?;
    let id = connection.generate_id().ok()?;
    let events = EventMask::KEY_PRESS | EventMask::KEY_RELEASE | EventMask::STRUCTURE_NOTIFY;
    connection
        .create_window(
            0,
            id,
            parent,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &CreateWindowAux::new().event_mask(events),
        )
        .ok()?;
    connection.map_window(id).ok()?;
    connection.flush().ok()?;
    let connection = std::sync::Arc::new(connection);
    let reader = connection.clone();
    std::thread::spawn(move || {
        while let Ok(event) = reader.wait_for_event() {
            let (mut key, mask) = match event {
                Event::KeyPress(key) => (key, EventMask::KEY_PRESS),
                Event::KeyRelease(key) => (key, EventMask::KEY_RELEASE),
                Event::DestroyNotify(_) => break,
                _ => continue,
            };
            key.event = parent;
            key.child = x11rb::NONE;
            let _ = reader.send_event(false, parent, mask, key);
            let _ = reader.flush();
        }
    });
    Some((connection, id))
}
