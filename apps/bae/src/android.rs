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
static LOCALE_DIRTY: AtomicBool = AtomicBool::new(false);

/// The Java callback only schedules work. Rebuild translated menus on the UI thread.
pub fn locale_changed() {
    LOCALE_DIRTY.store(true, Ordering::Release);
    wake();
}

pub(crate) fn take_locale_change() -> bool {
    LOCALE_DIRTY.swap(false, Ordering::AcqRel)
}

/// Starts BAE in the activity; the `apps/bae-android` library exports this for
/// android-activity.
pub fn android_main(app: AndroidApp) {
    // The app's own folder on the shared storage: the logs and crash reports stay readable
    // without a computer.
    let files = app
        .external_data_path()
        .or_else(|| app.internal_data_path())
        .unwrap_or_else(|| PathBuf::from("/data/local/tmp"));
    native_crash::install(&files);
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

/// A driver fault bypasses the panic hook. Leave a small marker for Android's
/// Java-only recovery screen, without entering tracing, JNI or the allocator.
mod native_crash {
    use std::ffi::CString;
    use std::path::Path;
    use std::ptr;
    use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

    static PATH: AtomicPtr<libc::c_char> = AtomicPtr::new(ptr::null_mut());
    static WRITING: AtomicBool = AtomicBool::new(false);

    pub(super) fn install(home: &Path) {
        let dir = home.join("logs/crashes");
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let path = dir.join("last-native-crash.txt");
        let Ok(path) = CString::new(path.as_os_str().as_encoded_bytes()) else {
            return;
        };
        // Installed once by android_main. Keep the immutable C string alive until exit.
        PATH.store(path.into_raw(), Ordering::Release);
        // SAFETY: sigaction is zero-initializable on Android; SA_SIGINFO selects the
        // three-argument C callback. Respect an alternate stack if the thread has one.
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = record as *const () as libc::sighandler_t;
            action.sa_flags = libc::SA_SIGINFO | libc::SA_ONSTACK;
            libc::sigemptyset(&mut action.sa_mask);
            for signal in [
                libc::SIGSEGV,
                libc::SIGBUS,
                libc::SIGILL,
                libc::SIGABRT,
                libc::SIGFPE,
            ] {
                libc::sigaction(signal, &action, ptr::null_mut());
            }
        }
    }

    extern "C" fn record(signal: libc::c_int, info: *mut libc::siginfo_t, _: *mut libc::c_void) {
        let path = PATH.load(Ordering::Acquire);
        if !path.is_null() && !WRITING.swap(true, Ordering::Relaxed) {
            // SAFETY: the path lives for the process. The kernel supplies siginfo for
            // this call; only synchronous faults have a meaningful fault address.
            unsafe {
                let fd = libc::open(
                    path,
                    libc::O_CREAT
                        | libc::O_TRUNC
                        | libc::O_WRONLY
                        | libc::O_CLOEXEC
                        | libc::O_NOFOLLOW,
                    0o600 as libc::mode_t,
                );
                if fd >= 0 {
                    let mut out = Report {
                        bytes: [0; 512],
                        len: 0,
                    };
                    out.text(concat!("BAE ", env!("CARGO_PKG_VERSION"), " Android abi="));
                    out.text(if cfg!(target_arch = "aarch64") {
                        "arm64-v8a"
                    } else {
                        std::env::consts::ARCH
                    });
                    out.number("\nunix_time=", libc::time(ptr::null_mut()));
                    out.number("\npid=", libc::getpid());
                    out.number("\ntid=", libc::gettid());
                    out.number("\nsignal=", signal);
                    if let Some(info) = info.as_ref() {
                        out.number("\nsi_code=", info.si_code);
                        if info.si_code > 0 && signal != libc::SIGABRT {
                            out.text("\nsi_addr=0x");
                            out.digits(info.si_addr() as usize as u64, 16);
                        } else {
                            out.text("\nsi_addr=n/a");
                        }
                    }
                    out.text("\n");
                    let mut sent = 0;
                    while sent < out.len {
                        let n =
                            libc::write(fd, out.bytes.as_ptr().add(sent).cast(), out.len - sent);
                        if n <= 0 {
                            break;
                        }
                        sent += n as usize;
                    }
                    libc::close(fd);
                }
            }
        }
        // SAFETY: request default termination on the faulting thread. The signal is
        // blocked during its handler, so the pending raise takes effect on return.
        unsafe {
            let mut default: libc::sigaction = std::mem::zeroed();
            default.sa_sigaction = libc::SIG_DFL;
            libc::sigemptyset(&mut default.sa_mask);
            if libc::sigaction(signal, &default, ptr::null_mut()) != 0 || libc::raise(signal) != 0 {
                libc::_exit(128 + signal);
            }
        }
    }

    // Decimal and hexadecimal only; no formatting machinery in the signal handler.
    struct Report {
        bytes: [u8; 512],
        len: usize,
    }

    impl Report {
        fn byte(&mut self, byte: u8) {
            if let Some(slot) = self.bytes.get_mut(self.len) {
                *slot = byte;
                self.len += 1;
            }
        }

        fn text(&mut self, text: &str) {
            for byte in text.bytes() {
                self.byte(byte);
            }
        }

        fn number(&mut self, label: &str, value: impl Into<i64>) {
            let value = value.into();
            self.text(label);
            if value < 0 {
                self.byte(b'-');
            }
            self.digits(value.unsigned_abs(), 10);
        }

        fn digits(&mut self, mut value: u64, radix: u64) {
            let mut reversed = [0; 20];
            let mut count = 0;
            for slot in &mut reversed {
                let n = (value % radix) as u8;
                *slot = if n < 10 { b'0' + n } else { b'a' + n - 10 };
                count += 1;
                value /= radix;
                if value == 0 {
                    break;
                }
            }
            for &digit in reversed.iter().take(count).rev() {
                self.byte(digit);
            }
        }
    }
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
