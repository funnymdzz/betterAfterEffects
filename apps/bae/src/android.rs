//! Android's way in, and what the shell needs of the activity.
//!
//! On Android the program is a library (`libbae_android.so`, `apps/bae-android`) that
//! `BaeActivity` (`apps/bae/android`) loads. It calls [`android_main`] on a thread of its
//! own, which runs the same entry point as on the desktop.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use bae_ui::workbench::touch;
use winit::platform::android::activity::AndroidApp;

static APP: OnceLock<AndroidApp> = OnceLock::new();
/// What the on-screen keyboard typed since the last frame.
static TYPED: Mutex<Vec<egui::Event>> = Mutex::new(Vec::new());
static WAKER: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
/// A text field has the keyboard.
static EDITING: AtomicBool = AtomicBool::new(false);
/// The screen was touched since the last frame.
static TAPPED: AtomicBool = AtomicBool::new(false);

/// Starts BAE in the activity; the `apps/bae-android` library exports this for
/// android-activity.
pub fn android_main(app: AndroidApp) {
    // The app's own folder on the shared storage: the logs and crash reports stay readable
    // without a computer.
    let files = app
        .external_data_path()
        .or_else(|| app.internal_data_path())
        .unwrap_or_else(|| PathBuf::from("/data/local/tmp"));
    let cache = files.with_file_name("cache");
    let _ = std::fs::create_dir_all(&cache);
    let libraries = bae_android_host::library_dir().unwrap_or_default();
    // SAFETY: BAE has started no other thread yet.
    unsafe {
        std::env::set_var("BAE_HOME", &files);
        std::env::set_var("HOME", "/storage/emulated/0");
        std::env::set_var("TMPDIR", &cache);
        std::env::set_var("BAE_FFMPEG_DIR", libraries);
    }
    let _ = APP.set(app);
    let _ = crate::main();
    // The process stays when an activity ends, but winit makes one event loop per process:
    // the next start needs a new one.
    std::process::exit(0);
}

pub(crate) fn app() -> AndroidApp {
    APP.get().expect("set by android_main").clone()
}

/// How to ask for a frame from another thread.
pub(crate) fn set_waker(wake: impl Fn() + Send + Sync + 'static) {
    let _ = WAKER.set(Box::new(wake));
}

/// AE's panels need a desktop's room: on a smaller screen everything is drawn smaller, as
/// far as it can still be read.
pub(crate) fn zoom(window: &winit::window::Window) -> f32 {
    let size = window.inner_size().to_logical::<f32>(window.scale_factor());
    let classic = (size.width / 1280.0)
        .min(size.height / 720.0)
        .clamp(0.6, 1.0);
    touch::init(size.width.min(size.height), classic)
}

/// Insets come from BaeActivity in Android density-independent pixels.
pub fn ime_height_changed(height: i32) {
    if touch::set_ime_height(height) {
        wake();
    }
}

/// Adds what was typed to a frame's input.
pub(crate) fn take_input(events: &mut Vec<egui::Event>) {
    let released = |e: &egui::Event| matches!(e, egui::Event::PointerButton { pressed: false, .. });
    if events.iter().any(released) {
        TAPPED.store(true, Ordering::Relaxed);
    }
    events.append(&mut TYPED.lock().unwrap());
}

/// After a frame: whether a text field has the keyboard now. A tap brings the keyboard back
/// that was put away meanwhile.
pub(crate) fn set_ime(editing: bool) {
    static NUMERIC: AtomicBool = AtomicBool::new(false);
    let numeric = touch::take_numeric_field() && editing;
    if NUMERIC.swap(numeric, Ordering::Relaxed) != numeric {
        bae_android_host::set_numeric_keyboard(numeric);
    }
    let before = EDITING.swap(editing, Ordering::Relaxed);
    let tapped = TAPPED.swap(false, Ordering::Relaxed);
    if editing != before || (editing && tapped) {
        bae_android_host::show_keyboard(editing);
    }
}

/// `kind`: 0 text, 1 Backspace, 2 Enter, 3 Delete, 4 Android Back.
/// Called through `BaeActivity.nativeInput` from Android's UI thread.
pub fn input(kind: i32, text: Option<&str>) {
    let mut typed = TYPED.lock().unwrap();
    let key = match kind {
        1 => egui::Key::Backspace,
        2 => egui::Key::Enter,
        3 => egui::Key::Delete,
        4 => egui::Key::Escape,
        _ => {
            if let Some(text) = text.filter(|text| !text.is_empty()) {
                typed.push(egui::Event::Text(text.to_owned()));
            }
            drop(typed);
            wake();
            return;
        }
    };
    for pressed in [true, false] {
        typed.push(egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
    }
    drop(typed);
    wake();
}

fn wake() {
    if let Some(wake) = WAKER.get() {
        wake();
    }
}
