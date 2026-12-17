#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod platform;

use arboard::Clipboard;
use rfd::{FileDialog, MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use seam_core::{millis, tasks, Edit, Fault, Rejection, Session, Target, Times};
use seam_ocr::{Error as OcrError, Ocr};
use serde::Serialize;
use std::{
    fs::OpenOptions,
    io::Write,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

const IS_MAC: bool = cfg!(target_os = "macos");
#[derive(Clone, Serialize)]
struct Settings {
    scope: &'static str,
    shortcut: String,
    shortcuts: &'static [&'static str],
    portal: bool,
    readiness: &'static str,
    load_ms: Option<u64>,
    reader_problem: Option<&'static str>,
}
struct Engine {
    session: Mutex<Session>,
    settings: Mutex<Settings>,
    ocr: Mutex<Option<Ocr>>,
    clipboard: Mutex<Option<Clipboard>>,
    held: AtomicBool,
    confirming: AtomicBool,
    exiting: AtomicBool,
}
type Shared = Arc<Engine>;
#[tauri::command]
fn settings(engine: State<'_, Shared>) -> Settings {
    engine.settings.lock().unwrap().clone()
}
fn configure(app: &AppHandle, key: &str) -> Result<(), &'static str> {
    if platform::wayland() {
        return Err("Manage this shortcut in your desktop settings.");
    }
    if !seam_core::shortcut::presets(IS_MAC).contains(&key) {
        return Err("Unsupported shortcut.");
    }
    let e = app.state::<Shared>();
    let mut settings = e.settings.lock().unwrap();
    let old = settings.shortcut.clone();
    if old == key {
        return Ok(());
    }
    let manager = app.global_shortcut();
    manager
        .register(key)
        .map_err(|_| "Shortcut unavailable. Try another combination.")?;
    if !old.is_empty() && manager.unregister(old.as_str()).is_err() {
        let _ = manager.unregister(key);
        return Err("Could not release the previous shortcut.");
    }
    e.held.store(false, Ordering::Release);
    settings.shortcut = key.into();
    Ok(())
}
#[tauri::command]
fn remap(app: AppHandle, key: String) -> Result<(), &'static str> {
    configure(&app, &key)
}
#[tauri::command]
fn keep_in_background(app: AppHandle) -> Result<(), &'static str> {
    let engine = app.state::<Shared>();
    if engine.confirming.load(Ordering::Acquire) {
        return Err("Finish or cancel the confirmation first.");
    }
    app.get_webview_window("main")
        .ok_or("Seam window is unavailable.")?
        .minimize()
        .map_err(|_| "Could not minimize Seam. Use your desktop's minimize control.")
}

#[tauri::command]
fn quit(app: AppHandle) {
    let engine = app.state::<Shared>();
    engine.exiting.store(true, Ordering::Release);
    engine.session.lock().unwrap().clear();
    app.exit(0)
}
#[tauri::command]
fn dismiss(engine: State<'_, Shared>, id: u64) {
    let mut s = engine.session.lock().unwrap();
    if s.id() == Some(id) {
        s.clear()
    }
}
#[tauri::command]
fn presented(engine: State<'_, Shared>, id: u64) -> Option<Times> {
    engine.session.lock().unwrap().presented(id, Instant::now())
}
#[tauri::command]
fn revise(
    engine: State<'_, Shared>,
    id: u64,
    revision: u64,
    edit: Edit,
) -> Result<(), &'static str> {
    engine
        .session
        .lock()
        .unwrap()
        .edit(id, Instant::now(), revision, edit)
        .map_err(|_| "Could not apply this edit. Review length or try again.")
}
#[tauri::command]
fn reveal_text(engine: State<'_, Shared>, id: u64) -> Option<seam_core::Review> {
    engine
        .session
        .lock()
        .unwrap()
        .reveal_text(id, Instant::now())
}
#[tauri::command]
fn manual(app: AppHandle) {
    if platform::wayland() {
        begin(&app);
    }
}
fn reveal(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}
fn fail(app: &AppHandle, id: u64, fault: Fault) {
    let e = app.state::<Shared>();
    let mut s = e.session.lock().unwrap();
    if s.id() != Some(id) {
        return;
    }
    s.clear();
    drop(s);
    let _ = app.emit_to("main", "fault", (id, fault));
    reveal(app)
}
fn begin(app: &AppHandle) {
    let start = Instant::now();
    let e = app.state::<Shared>();
    if e.confirming.load(Ordering::Acquire) {
        return;
    }
    let job = e.session.lock().unwrap().begin(start);
    let id = job.id;
    let source = platform::snapshot();
    let _ = app.emit_to("main", "waiting", (id, false));
    let timer = app.clone();
    let token = job.cancel.clone();
    thread::spawn(move || {
        while !token.is_cancelled() {
            thread::sleep(Duration::from_millis(250))
        }
        if timer.state::<Shared>().session.lock().unwrap().id() == Some(id) {
            fail(&timer, id, Fault::Timeout)
        }
    });
    let app = app.clone();
    thread::spawn(move || {
        let engine = app.state::<Shared>();
        let execute = || {
            if job.cancel.is_cancelled() {
                return Err(Fault::Cancelled);
            }
            if engine.settings.lock().unwrap().readiness != "ready" {
                return Err(Fault::Model);
            }
            let source = source?;
            let vscode_owner = platform::is_vscode_source(&source);
            let (frame, picker) = platform::capture(source, &job.cancel)?;
            let capture = job.elapsed();
            let (width, height) = (frame.width, frame.height);
            let mut reader = engine.ocr.lock().map_err(|_| Fault::Model)?;
            let ocr_ref = reader.as_mut().ok_or(Fault::Model)?;
            if job.cancel.is_cancelled() {
                return Err(Fault::Cancelled);
            }
            let mut words = ocr_ref
                .recognize(&frame, &job.cancel)
                .map_err(|e| match e {
                    OcrError::Cancelled => Fault::Cancelled,
                    _ => Fault::Model,
                })?;
            let mut ocr = job.elapsed();
            if job.cancel.is_cancelled() {
                return Err(Fault::Cancelled);
            }
            let mut route = tasks::classify(&words, width, height);
            if vscode_owner && route.is_unknown() {
                match seam_ocr::reread_windows_vscode_git(
                    ocr_ref,
                    &frame,
                    &words,
                    &job.cancel,
                    vscode_owner,
                ) {
                    Ok(Some(rechecked)) => {
                        let retry = tasks::classify(&rechecked, width, height);
                        if retry.is_terminal() {
                            words = rechecked;
                            route = retry;
                        }
                    }
                    Err(OcrError::Cancelled) => return Err(Fault::Cancelled),
                    Ok(None) | Err(_) => {}
                }
                ocr = job.elapsed();
            }
            // Retry the alternate OCR polarity only on Windows when no task matched.
            // Retain the same OCR words as the chosen route for opt-in text review.
            if cfg!(target_os = "windows") && route.is_unknown() {
                if let Some(alt) = seam_ocr::fallback_polarity(&frame) {
                    let alt_words =
                        ocr_ref
                            .recognize_with(&frame, &job.cancel, alt)
                            .map_err(|e| match e {
                                OcrError::Cancelled => Fault::Cancelled,
                                _ => Fault::Model,
                            })?;
                    ocr = job.elapsed();
                    if job.cancel.is_cancelled() {
                        return Err(Fault::Cancelled);
                    }
                    let alt_route = tasks::classify(&alt_words, width, height);
                    if !alt_route.is_unknown() {
                        route = alt_route;
                        words = alt_words;
                    }
                }
            }
            drop(frame);
            drop(reader);
            let routing = job.elapsed();
            let result = tasks::act(route);
            let times = Times {
                capture,
                picker,
                ocr: ocr - capture,
                routing: routing - ocr,
                action: job.elapsed() - routing,
                ..Times::default()
            };
            let finished = engine.session.lock().unwrap().finish_capture(
                id,
                Instant::now(),
                result.clone(),
                times,
                &words,
            );
            drop(words);
            if let Some(has_text) = finished {
                let _ = app.emit_to("main", "review", (id, result, has_text));
                reveal(&app)
            }
            Ok::<(), Fault>(())
        };
        if let Err(err) = execute() {
            fail(&app, id, err)
        }
    });
}
fn valid_target(path: &std::path::Path) -> bool {
    if !path.is_absolute()
        || !path.to_str().is_some_and(|s| {
            !s.chars().any(|c| {
                c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            })
        })
    {
        return false;
    }
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        if !matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)))
        {
            return false;
        }
        if path
            .components()
            .any(|c| matches!(c,Component::Normal(s) if s.to_string_lossy().contains(':')))
        {
            return false;
        }
    }
    path.extension().is_some_and(|e| e == "tsv")
}
fn output(engine: &Engine, target: &Target, payload: &str) -> Result<(), Rejection> {
    match target {
        Target::Clipboard => {
            let mut slot = engine.clipboard.lock().map_err(|_| Rejection::Io)?;
            if slot.is_none() {
                *slot = Some(Clipboard::new().map_err(|_| Rejection::Io)?)
            }
            slot.as_mut()
                .ok_or(Rejection::Io)?
                .set_text(payload)
                .map_err(|_| Rejection::Io)
        }
        Target::Save(path) => create_tsv(path, payload),
    }
}
fn create_tsv(path: &std::path::Path, payload: &str) -> Result<(), Rejection> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(|_| Rejection::Io)?;
    file.write_all(payload.as_bytes())
        .and_then(|_| file.sync_all())
        .map_err(|_| Rejection::Io)
}
struct ConsentGuard<'a>(&'a AtomicBool);
impl Drop for ConsentGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release)
    }
}

fn approve(engine: Shared, id: u64, revision: u64, save: bool) -> Result<(u64, u64), &'static str> {
    if engine.confirming.swap(true, Ordering::AcqRel) {
        return Err("Finish the current review.");
    }
    let _guard = ConsentGuard(&engine.confirming);
    if !engine.session.lock().unwrap().live(id, Instant::now()) {
        return Err("Preview expired.");
    }
    let target = if save {
        let path = FileDialog::new()
            .set_title("Choose a new local TSV file")
            .add_filter("Table", &["tsv"])
            .set_file_name("Table.tsv")
            .save_file()
            .ok_or("Cancelled.")?;
        if !valid_target(&path) {
            return Err("Choose a local TSV file with a plain name.");
        }
        if path.exists() {
            return Err("Choose a new file. Seam never replaces existing files.");
        }
        Target::Save(path)
    } else {
        Target::Clipboard
    };
    let ticket = engine
        .session
        .lock()
        .unwrap()
        .prepare(id, Instant::now(), revision, target)
        .map_err(|_| "Preview changed, expired or too large. Try again.")?;
    let (title, notice) = match ticket.target() {
        Target::Save(path) => (
            "Create this file?",
            format!("Destination: {}\nNew file only.", path.display()),
        ),
        Target::Clipboard => (
            "Copy to clipboard?",
            "Clipboard history or sync may keep a copy.".into(),
        ),
    };
    let answer = MessageDialog::new()
        .set_level(MessageLevel::Warning)
        .set_title(title)
        .set_description(format!(
            "{notice}\n\nReview the exact content below:\n\n{}",
            ticket.payload()
        ))
        .set_buttons(MessageButtons::OkCancel)
        .show();
    let result = engine.session.lock().unwrap().complete(
        ticket,
        Instant::now(),
        answer == MessageDialogResult::Ok,
        |target, payload| output(&engine, target, payload),
    );
    result.map_err(|e| match e {
        Rejection::Cancelled => "Cancelled.",
        Rejection::Io => "Could not write. Check the destination or clipboard.",
        _ => "Preview changed or expired. Nothing written.",
    })
}
#[tauri::command]
async fn confirm(
    engine: State<'_, Shared>,
    id: u64,
    revision: u64,
    save: bool,
) -> Result<(u64, u64), &'static str> {
    let e = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || approve(e, id, revision, save))
        .await
        .map_err(|_| "System review failed.")?
}
fn main() {
    let engine = Arc::new(Engine {
        session: Mutex::new(Session::default()),
        settings: Mutex::new(Settings {
            scope: platform::scope(),
            shortcut: String::new(),
            shortcuts: seam_core::shortcut::presets(IS_MAC),
            portal: platform::wayland(),
            readiness: "loading",
            load_ms: None,
            reader_problem: None,
        }),
        ocr: Mutex::new(None),
        clipboard: Mutex::new(None),
        held: AtomicBool::new(false),
        confirming: AtomicBool::new(false),
        exiting: AtomicBool::new(false),
    });
    let mut builder = tauri::Builder::default().manage(engine.clone());
    if !platform::wayland() {
        builder = builder.plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _, event| {
                    let e = app.state::<Shared>();
                    match event.state() {
                        ShortcutState::Pressed => {
                            if !e.held.swap(true, Ordering::AcqRel) {
                                begin(app)
                            }
                        }
                        ShortcutState::Released => e.held.store(false, Ordering::Release),
                    }
                })
                .build(),
        );
    }
    builder
        .setup(move |app| {
            let handle = app.handle().clone();
            if platform::wayland() {
                platform::bind_portal(&handle)
            } else {
                let _ = seam_core::shortcut::register_first(IS_MAC, |key| {
                    configure(&handle, key).is_ok()
                });
            }
            let resource = app.path().resource_dir()?.join("resources/ocr");
            thread::spawn(move || {
                let start = Instant::now();
                let (reader, reader_problem) = match Ocr::load(&resource) {
                    Ok(reader) => (Some(reader), None),
                    Err(error) => {
                        let code = match error {
                            OcrError::Runtime if cfg!(windows) => "windows_runtime",
                            OcrError::Runtime => "runtime",
                            OcrError::Missing => "model_missing",
                            OcrError::Corrupt => "model_corrupt",
                            _ => "initialization",
                        };
                        (None, Some(code))
                    }
                };
                let ready = reader.is_some();
                *engine.ocr.lock().unwrap() = reader;
                let mut cfg = engine.settings.lock().unwrap();
                cfg.load_ms = Some(millis(start.elapsed()));
                cfg.readiness = if ready { "ready" } else { "failed" };
                cfg.reader_problem = reader_problem;
                let _ = handle.emit_to("main", "settings-updated", cfg.clone());
            });
            Ok(())
        })
        .on_window_event(|win, event| {
            let engine = win.state::<Shared>();
            match event {
                WindowEvent::CloseRequested { api, .. }
                    if !engine.exiting.load(Ordering::Acquire) =>
                {
                    if engine.confirming.load(Ordering::Acquire) {
                        api.prevent_close();
                    } else if win.minimize().is_ok() {
                        api.prevent_close();
                        engine.session.lock().unwrap().clear();
                        let _ = win.emit("backgrounded", ());
                    } else {
                        engine.session.lock().unwrap().clear();
                    }
                }
                WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed => {
                    engine.session.lock().unwrap().clear();
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            settings,
            quit,
            keep_in_background,
            manual,
            reveal_text,
            dismiss,
            presented,
            revise,
            confirm,
            remap
        ])
        .build(tauri::generate_context!())
        .expect("Seam could not start")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                app.state::<Shared>().session.lock().unwrap().clear();
                if platform::wayland() {
                    platform::unbind_portal(app)
                } else {
                    let _ = app.global_shortcut().unregister_all();
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn write_once() {
        let path = std::env::temp_dir().join(format!(
            "seam-write-test-{}-{}.tsv",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        create_tsv(&path, "test\t42").unwrap();
        assert_eq!(create_tsv(&path, "replacement"), Err(Rejection::Io));
        let got = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(got, "test\t42")
    }
    #[test]
    fn local_tsv_only() {
        let base = std::env::temp_dir();
        assert!(valid_target(&base.join("a table.tsv")));
        for name in ["wrong.txt", "hidden\u{202e}.tsv", "line\nbreak.tsv"] {
            assert!(!valid_target(&base.join(name)))
        }
        assert!(!valid_target(std::path::Path::new("table.tsv")));
        #[cfg(windows)]
        assert!(!valid_target(std::path::Path::new(r"\\server\share\a.tsv")));
    }
}
