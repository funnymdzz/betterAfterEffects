//! A general plug-in (AEGP) for tests (`tests/stays.rs`), of the kind of FX Console: it asks
//! for idle time and looks at the keys itself. Control and the space bar open a window where a
//! name is typed; Return puts the first effect with it in its name on the selected layer. What
//! it does goes line by line into the file `BAE_TEST_STAYS` names; a script it is to run is in
//! a file beside it. No code of Adobe's.

// (The bindings' constants are signed on Windows.)
#![allow(clippy::unnecessary_cast)]

use std::ffi::{CString, c_char, c_void};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

use after_effects_sys as ae;

static BASIC: AtomicPtr<ae::SPBasicSuite> = AtomicPtr::new(std::ptr::null_mut());

fn file() -> PathBuf {
    std::env::var_os("BAE_TEST_STAYS").expect("set").into()
}

fn say(line: &str) {
    let mut how = std::fs::File::options();
    let mut log = how.append(true).create(true).open(file()).expect("a file");
    writeln!(log, "{line}").expect("written");
}

/// AE's suite `name`.
unsafe fn suite<T>(name: &std::ffi::CStr, version: i32) -> &'static T {
    let mut suite = std::ptr::null();
    // SAFETY: the host's suites, as they are documented.
    unsafe {
        let basic = &*BASIC.load(Ordering::Relaxed);
        let acquire = basic.AcquireSuite.expect("a host has it");
        assert_eq!(acquire(name.as_ptr(), version, &mut suite), 0, "{name:?}");
        &*suite.cast()
    }
}

/// # Safety
/// Called by an AE host when it starts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn GeneralMain(
    basic: *mut ae::SPBasicSuite,
    _major: ae::A_long,
    _minor: ae::A_long,
    id: ae::AEGP_PluginID,
    _refcon: *mut ae::AEGP_GlobalRefcon,
) -> ae::A_Err {
    BASIC.store(basic, Ordering::Relaxed);
    let program = std::env::current_exe().expect("a file");
    say(&format!("program {}", program.display()));
    #[cfg(windows)]
    say(&format!("pixels of its own {}", window::own_pixels()));
    let none: *mut c_void = std::ptr::null_mut();
    // SAFETY: as above.
    unsafe {
        let hooks: &ae::AEGP_RegisterSuite5 = suite(c"AEGP Register Suite", 6);
        hooks.AEGP_RegisterIdleHook.expect("there")(id, Some(idle), none.cast())
            | hooks.AEGP_RegisterDeathHook.expect("there")(id, Some(over), none.cast())
    }
}

unsafe extern "C" fn over(_: ae::AEGP_GlobalRefcon, _: ae::AEGP_DeathRefcon) -> ae::A_Err {
    say("over");
    0
}

unsafe extern "C" fn idle(
    _: ae::AEGP_GlobalRefcon,
    _: ae::AEGP_IdleRefcon,
    _: *mut ae::A_long,
) -> ae::A_Err {
    static DOWN: AtomicBool = AtomicBool::new(false);
    say("idle");
    #[cfg(windows)]
    window::made();
    let down = window::keys_down();
    if down && !DOWN.swap(true, Ordering::Relaxed) && window::ae_in_front() {
        window::open();
    }
    DOWN.store(down, Ordering::Relaxed);
    let what = file().with_extension("do");
    let Ok(text) = std::fs::read_to_string(&what) else {
        return 0;
    };
    let _ = std::fs::remove_file(&what);
    match text.split_once(' ') {
        Some(("script", source)) => script(source),
        _ => std::process::abort(),
    }
    0
}

/// A key was typed into the window: Return is the end. Whether it was.
fn typed(key: char) -> bool {
    static NAME: Mutex<String> = Mutex::new(String::new());
    say(&format!("key {key:?}"));
    let mut name = NAME.lock().expect("one thread");
    if key != '\r' {
        name.push(key);
        return false;
    }
    let name = std::mem::take(&mut *name);
    match apply(&name) {
        Some((effect, Some(failed))) => say(&format!("applied {effect} {failed}")),
        Some((_, None)) => say("no layer is selected"),
        None => say(&format!("nothing is called {name}")),
    }
    true
}

/// Puts the first effect with `part` in its name on the selected layer, if there is one: which
/// effect, and whether it failed.
fn apply(part: &str) -> Option<(String, Option<ae::A_Err>)> {
    let text = |buffer: &[c_char]| {
        // SAFETY: the host ended it with NUL.
        let text = unsafe { std::ffi::CStr::from_ptr(buffer.as_ptr()) };
        text.to_string_lossy().into_owned()
    };
    // SAFETY: as documented; every out value is a local.
    unsafe {
        let effects: &ae::AEGP_EffectSuite4 = suite(c"AEGP Effect Suite", 4);
        let layers: &ae::AEGP_LayerSuite8 = suite(c"AEGP Layer Suite", 14);
        let utility: &ae::AEGP_UtilitySuite6 = suite(c"AEGP Utility Suite", 13);
        let mut key = 0;
        let found = loop {
            effects.AEGP_GetNextInstalledEffect?(key, &mut key);
            if key == 0 {
                return None;
            }
            let mut name = [0; 64];
            effects.AEGP_GetEffectName?(key, name.as_mut_ptr());
            if text(&name).to_lowercase().contains(part) {
                break key;
            }
        };
        let mut match_name = [0; 64];
        effects.AEGP_GetEffectMatchName?(found, match_name.as_mut_ptr());
        let mut layer = std::ptr::null_mut();
        let mut failed = layers.AEGP_GetActiveLayer?(&mut layer);
        if failed == 0 && layer.is_null() {
            return Some((text(&match_name), None));
        }
        if failed == 0 {
            utility.AEGP_StartUndoGroup?(c"Put On".as_ptr());
            let mut effect = std::ptr::null_mut();
            failed = effects.AEGP_ApplyEffect?(0, layer, found, &mut effect);
            utility.AEGP_EndUndoGroup?();
        }
        Some((text(&match_name), Some(failed)))
    }
}

/// Has the host run a script and says what it gives.
fn script(source: &str) {
    let source = CString::new(source).expect("no NUL");
    // SAFETY: as documented; the memory handles are the host's.
    unsafe {
        let utility: &ae::AEGP_UtilitySuite6 = suite(c"AEGP Utility Suite", 13);
        let memory: &ae::AEGP_MemorySuite1 = suite(c"AEGP Memory Suite", 1);
        let (mut result, mut error) = (std::ptr::null_mut(), std::ptr::null_mut());
        let run = utility.AEGP_ExecuteScript.expect("there");
        let failed = run(0, source.as_ptr(), 0, &mut result, &mut error);
        let mut text = std::ptr::null_mut();
        memory.AEGP_LockMemHandle.expect("there")(result, &mut text);
        let text = std::ffi::CStr::from_ptr(text.cast()).to_string_lossy();
        say(&format!("script {failed} {text}"));
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod window {
    pub fn keys_down() -> bool {
        false
    }

    pub fn ae_in_front() -> bool {
        false
    }

    pub fn open() {}
}

/// A window of its own over AE's that takes the keys, as a search field does.
#[cfg(target_os = "macos")]
mod window {
    use objc2::encode::{Encode, Encoding};
    use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel};
    use objc2::{class, msg_send, sel};

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventSourceKeyState(source: i32, key: u16) -> bool;
    }

    pub fn keys_down() -> bool {
        // The space bar, and one of the two control keys.
        // SAFETY: asks for a key.
        let down = |key| unsafe { CGEventSourceKeyState(0, key) };
        down(49) && (down(59) || down(62))
    }

    /// As plug-ins ask in AE, whose process it is.
    pub fn ae_in_front() -> bool {
        // SAFETY: on the main thread, as idle hooks are.
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let active: bool = msg_send![app, isActive];
            let key: *mut AnyObject = msg_send![app, keyWindow];
            active && !key.is_null()
        }
    }

    unsafe extern "C-unwind" fn takes_keys(_: *mut AnyObject, _: Sel) -> Bool {
        Bool::YES
    }

    unsafe extern "C-unwind" fn key_down(this: *mut AnyObject, _: Sel, event: *mut AnyObject) {
        // SAFETY: AppKit's event of a key.
        unsafe {
            let text: *mut AnyObject = msg_send![event, characters];
            let length: usize = msg_send![text, length];
            for i in 0..length {
                let unit: u16 = msg_send![text, characterAtIndex: i];
                if super::typed(char::from_u32(u32::from(unit)).unwrap_or('?')) {
                    let nobody: *mut AnyObject = std::ptr::null_mut();
                    let _: () = msg_send![this, orderOut: nobody];
                    super::say("closed");
                    return;
                }
            }
        }
    }

    #[repr(C)]
    struct Rect([f64; 4]);

    // SAFETY: laid out as NSRect: an origin and a size, four doubles.
    unsafe impl Encode for Rect {
        const ENCODING: Encoding = Encoding::Struct(
            "CGRect",
            &[
                Encoding::Struct("CGPoint", &[Encoding::Double, Encoding::Double]),
                Encoding::Struct("CGSize", &[Encoding::Double, Encoding::Double]),
            ],
        );
    }

    fn class() -> &'static AnyClass {
        let mut class = ClassBuilder::new(c"BaeTestStaysWindow", class!(NSWindow)).expect("once");
        // SAFETY: the methods' signatures.
        unsafe {
            class.add_method(
                sel!(canBecomeKeyWindow),
                takes_keys as unsafe extern "C-unwind" fn(_, _) -> _,
            );
            class.add_method(
                sel!(keyDown:),
                key_down as unsafe extern "C-unwind" fn(_, _, _),
            );
        }
        class.register()
    }

    pub fn open() {
        static WINDOW: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        // SAFETY: on the main thread; the window is made once and never goes.
        unsafe {
            let window = *WINDOW.get_or_init(|| {
                let new: *mut AnyObject = msg_send![class(), alloc];
                let window: *mut AnyObject = msg_send![
                    new,
                    initWithContentRect: Rect([300.0, 500.0, 300.0, 40.0]),
                    styleMask: 0usize,
                    backing: 2usize,
                    defer: false,
                ];
                let _: () = msg_send![window, setLevel: 8isize];
                window as usize
            }) as *mut AnyObject;
            let nobody: *mut AnyObject = std::ptr::null_mut();
            let _: () = msg_send![window, makeKeyAndOrderFront: nobody];
        }
        super::say("window");
    }
}

/// A window of its own over AE's that takes the keys, as a search field does.
#[cfg(windows)]
mod window {
    use std::ffi::c_void;

    use after_effects_sys as ae;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, SetFocus, VK_CONTROL, VK_SPACE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, GetForegroundWindow, RegisterClassW, SW_HIDE, SW_SHOW,
        SetForegroundWindow, ShowWindow, WM_CHAR, WNDCLASSW, WS_POPUP,
    };

    pub fn keys_down() -> bool {
        // (What the thread was told, as FX Console asks; not `GetAsyncKeyState`.)
        // SAFETY: asks for a key.
        let down = |key| unsafe { GetKeyState(i32::from(key)) } < 0;
        down(VK_CONTROL) && down(VK_SPACE)
    }

    /// Whether it reckons in the pixels of each screen, as in AE.
    pub fn own_pixels() -> bool {
        use windows_sys::Win32::UI::HiDpi as dpi;
        // SAFETY: asks about this thread.
        unsafe {
            let own = dpi::GetThreadDpiAwarenessContext();
            let aes = dpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2;
            dpi::AreDpiAwarenessContextsEqual(own, aes) != 0
        }
    }

    pub fn ae_in_front() -> bool {
        // SAFETY: gives a window or null.
        unsafe { GetForegroundWindow() == main() }
    }

    fn main() -> HWND {
        let mut main: HWND = std::ptr::null_mut();
        // SAFETY: the host's function, with an out value.
        unsafe {
            let utility: &ae::AEGP_UtilitySuite6 = super::suite(c"AEGP Utility Suite", 13);
            let out = (&raw mut main).cast::<c_void>();
            assert_eq!(utility.AEGP_GetMainHWND.expect("there")(out), 0);
        }
        main
    }

    unsafe extern "system" fn told(window: HWND, what: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if what == WM_CHAR {
            if super::typed(char::from_u32(w as u32).unwrap_or('?')) {
                // SAFETY: the window of this message.
                unsafe { ShowWindow(window, SW_HIDE) };
                super::say("closed");
            }
            return 0;
        }
        // SAFETY: what Windows gave.
        unsafe { DefWindowProcW(window, what, w, l) }
    }

    /// Its window, there from the first call on and not seen until it opens: as FX Console's,
    /// over the host's main one all the time.
    pub fn made() -> HWND {
        static WINDOW: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        let name = windows_sys::core::w!("BaeTestStays");
        // SAFETY: a class and a window of it, over the host's main window.
        let window = WINDOW.get_or_init(|| unsafe {
            let mut class: WNDCLASSW = std::mem::zeroed();
            class.lpfnWndProc = Some(told);
            class.lpszClassName = name;
            RegisterClassW(&class);
            let none = std::ptr::null_mut();
            let (over, nothing) = (main(), std::ptr::null());
            let how = WS_POPUP;
            CreateWindowExW(
                0, name, name, how, 100, 100, 300, 40, over, none, none, nothing,
            ) as usize
        });
        *window as HWND
    }

    pub fn open() {
        let window = made();
        // SAFETY: the window above.
        unsafe {
            ShowWindow(window, SW_SHOW);
            SetForegroundWindow(window);
            SetFocus(window);
        }
        super::say("window");
    }
}
