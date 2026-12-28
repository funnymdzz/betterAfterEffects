//! Port: Android's way in, and what the shell needs of the activity.
//!
//! On Android the program is a library (`libbae_android.so`) that `BaeActivity`
//! (port/android/java) loads; it calls [`android_main`] on a thread of its own, which runs
//! the same `main` as on the desktop.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use bae_android_host::jni::JNIEnv;
use bae_android_host::jni::objects::{JClass, JString};
use bae_android_host::jni::sys::jint;
use winit::platform::android::activity::AndroidApp;

static APP: OnceLock<AndroidApp> = OnceLock::new();
/// What the on-screen keyboard typed since the last frame.
static TYPED: Mutex<Vec<egui::Event>> = Mutex::new(Vec::new());
static WAKER: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
/// A text field has the keyboard.
static EDITING: AtomicBool = AtomicBool::new(false);
/// The screen was touched since the last frame.
static TAPPED: AtomicBool = AtomicBool::new(false);
/// The keyboard shown last was the number keypad.
static NUMERIC_IME: AtomicBool = AtomicBool::new(false);

// SAFETY: the one symbol of this name; android-activity declares it with this signature.
#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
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

/// Start at native density. Keep the old fit factor for the classic workspace.
pub(crate) fn zoom(window: &winit::window::Window) -> f32 {
    let size = window.inner_size().to_logical::<f32>(window.scale_factor());
    let classic = (size.width / 1280.0)
        .min(size.height / 720.0)
        .clamp(0.6, 1.0);
    bae_ui::workbench::touch::init(classic);
    1.0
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
    let before = EDITING.swap(editing, Ordering::Relaxed);
    let tapped = TAPPED.swap(false, Ordering::Relaxed);
    let numeric = bae_ui::workbench::touch::take_numeric_field();
    let before_numeric = NUMERIC_IME.swap(numeric, Ordering::Relaxed);
    if numeric != before_numeric {
        bae_android_host::set_numeric_keyboard(editing && numeric);
    }
    if editing != before || (editing && tapped) {
        bae_android_host::show_keyboard(editing);
    }
}

/// `BaeActivity.nativeInput(int kind, String text)`, on Android's UI thread. `kind`: 0 text,
/// 1 Backspace, 2 Enter, 3 Delete, 4 Escape (the Back button).
// SAFETY: the one symbol of this name; the signature is the Java declaration's.
#[unsafe(no_mangle)]
extern "system" fn Java_dev_bae_port_BaeActivity_nativeInput<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    kind: jint,
    text: JString<'a>,
) {
    let mut typed = TYPED.lock().unwrap();
    let key = match kind {
        1 => egui::Key::Backspace,
        2 => egui::Key::Enter,
        3 => egui::Key::Delete,
        4 => egui::Key::Escape,
        _ => {
            if let Ok(text) = env.get_string(&text) {
                typed.push(egui::Event::Text(text.into()));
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

/// `BaeActivity.nativeIme(int)`: the on-screen keyboard's height in logical pixels.
// SAFETY: called by the activity on Android's UI thread with the declared signature.
#[unsafe(no_mangle)]
extern "system" fn Java_dev_bae_port_BaeActivity_nativeIme(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    height: jint,
) {
    bae_ui::workbench::touch::set_ime(height);
    wake();
}

fn wake() {
    if let Some(wake) = WAKER.get() {
        wake();
    }
}
