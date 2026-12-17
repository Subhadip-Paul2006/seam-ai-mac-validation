use seam_core::{Cancel, CaptureError, Frame};

#[cfg(any(target_os = "macos", target_os = "windows", test))]
mod apple_windows;
#[cfg(target_os = "linux")]
mod wayland;
#[cfg(target_os = "linux")]
mod x11;

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub type Source = apple_windows::Source;
#[cfg(target_os = "linux")]
pub type Source = Option<u32>;

pub fn wayland() -> bool {
    cfg!(target_os = "linux")
        && (std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE").is_ok_and(|s| s.eq_ignore_ascii_case("wayland")))
}
pub fn scope() -> &'static str {
    if wayland() {
        "System-selected source"
    } else {
        "Focused window"
    }
}
pub fn snapshot() -> Result<Source, CaptureError> {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        apple_windows::selected_window()
    }
    #[cfg(target_os = "linux")]
    {
        if wayland() {
            Ok(None)
        } else {
            x11::snapshot().map(Some)
        }
    }
}
pub fn is_vscode_source(_source: &Source) -> bool {
    #[cfg(target_os = "windows")]
    {
        return apple_windows::is_vscode_source(_source);
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}
pub fn capture(source: Source, cancel: &Cancel) -> Result<(Frame, Option<u64>), CaptureError> {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        apple_windows::capture(source, cancel).map(|frame| (frame, None))
    }
    #[cfg(target_os = "linux")]
    {
        match source {
            Some(xid) => x11::capture(xid, cancel).map(|frame| (frame, None)),
            None => wayland::capture(cancel).map(|(frame, picker)| (frame, Some(picker))),
        }
    }
}
#[cfg(target_os = "linux")]
pub fn bind_portal(app: &tauri::AppHandle) {
    use tauri::{Emitter, Manager};
    let trigger = app.clone();
    let status = app.clone();
    let session = wayland::shortcuts(
        move || super::begin(&trigger),
        move |message| {
            let e = status.state::<super::Shared>();
            let mut cfg = e.settings.lock().unwrap();
            cfg.shortcut = message;
            let _ = status.emit_to("main", "settings-updated", cfg.clone());
        },
    );
    app.manage(std::sync::Mutex::new(Some(session)));
}
#[cfg(not(target_os = "linux"))]
pub fn bind_portal(_: &tauri::AppHandle) {}

#[cfg(target_os = "linux")]
pub fn unbind_portal(app: &tauri::AppHandle) {
    use tauri::Manager;
    if let Some(lock) = app.try_state::<std::sync::Mutex<Option<wayland::ShortcutSession>>>() {
        if let Ok(mut guard) = lock.lock() {
            guard.take();
        }
    }
}
#[cfg(not(target_os = "linux"))]
pub fn unbind_portal(_: &tauri::AppHandle) {}
