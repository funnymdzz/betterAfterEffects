//! Windows: a message loop. AE's functions give the plug-in BAE's main window; a window of
//! its own that is active in this process, while BAE's is in front, would be the one in front
//! in AE. Only the program in front may put another there, so BAE is asked to.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use bae_aex_host::ipc::Reply;
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetActiveWindow, GetAsyncKeyState, GetKeyState, IsWindowEnabled,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EnumThreadWindows, GWL_EXSTYLE, GetForegroundWindow, GetMessageW,
    GetWindowLongW, GetWindowThreadProcessId, IsWindowVisible, KillTimer, MSG, PM_NOREMOVE,
    PeekMessageW, PostThreadMessageW, SetForegroundWindow, SetTimer, TranslateMessage, WM_NULL,
    WS_EX_NOACTIVATE,
};

use super::{EVERY, NEW, Next, bae_in_front, tick};
use crate::general;
use crate::host::dialog;

static MAIN_THREAD: AtomicU32 = AtomicU32::new(0);
/// The timer runs.
static TICKS: AtomicBool = AtomicBool::new(false);
/// A window of the plug-in's was in front.
static TOOK: AtomicBool = AtomicBool::new(false);

pub(super) fn begin(owner: usize) {
    dialog::OWNER.store(owner, Ordering::Relaxed);
    // As AE's process (26.2.1): the plug-in reckons in the pixels of the screen its window is on.
    // In one that does not, Windows scales what it says once more (FX Console's window was half
    // as wide again as what is in it, at 150 %).
    // SAFETY: before the plug-in is there.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let mut message = MSG::default();
    // SAFETY: looks for a message, which makes the thread's queue: what others post it from
    // now on is there.
    unsafe {
        PeekMessageW(
            &mut message,
            std::ptr::null_mut(),
            WM_NULL,
            WM_NULL,
            PM_NOREMOVE,
        );
        MAIN_THREAD.store(GetCurrentThreadId(), Ordering::Release);
    }
}

/// The loop looks at what is new. From any thread.
pub(super) fn wake() {
    let thread = MAIN_THREAD.load(Ordering::Acquire);
    // SAFETY: a message without data to the thread of the loop.
    unsafe { PostThreadMessageW(thread, WM_NULL, 0, 0) };
}

fn is_own(window: HWND) -> bool {
    let mut process = 0;
    // SAFETY: any window, and an out value.
    unsafe {
        GetWindowThreadProcessId(window, &mut process);
        process == GetCurrentProcessId()
    }
}

/// Whether a window of this process is the one in front.
pub(super) fn in_front() -> bool {
    // SAFETY: gives a window or null.
    let front = unsafe { GetForegroundWindow() };
    !front.is_null() && is_own(front)
}

/// `GetKeyState` as the plug-in has it ([`super::program`]). The system's knows of the keys a
/// thread's own windows are given; in AE these are all there are, here BAE's windows get them:
/// while BAE is in front it is told what is down. (Found by GrushTom, #2839: FX Console asks
/// this function for its keys.)
///
/// Nothing is written to the thread's own table: once a window of the plug-in's belongs to
/// BAE's, Windows has one table for both (tried), so BAE could lose a Ctrl it was just given.
pub(super) unsafe extern "system" fn key_state(key: i32) -> i16 {
    // SAFETY: asks for a key.
    unsafe {
        let own = GetKeyState(key);
        if !bae_in_front() || in_front() {
            return own;
        }
        // (The lowest bit: whether Caps Lock and the like are on.)
        let down = if GetAsyncKeyState(key) < 0 { -128 } else { 0 };
        own & 1 | down
    }
}

/// Whether the plug-in has a window that is seen and can have the keyboard: an input method's
/// bar, which lives in the thread it types for, cannot.
fn has_window() -> bool {
    unsafe extern "system" fn seen(window: HWND, found: LPARAM) -> i32 {
        // SAFETY: a window of this thread, and `found` below.
        unsafe {
            let bar = GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE != 0;
            if IsWindowVisible(window) != 0 && IsWindowEnabled(window) != 0 && !bar {
                *(found as *mut bool) = true;
                return 0;
            }
        }
        1
    }
    let mut found = false;
    // SAFETY: the callback writes to `found` before this returns.
    unsafe { EnumThreadWindows(GetCurrentThreadId(), Some(seen), &raw mut found as LPARAM) };
    found
}

/// The plug-in's window comes to the front, and BAE's once it is gone.
pub(super) fn hand_over() {
    if in_front() {
        TOOK.store(true, Ordering::Relaxed);
        if !has_window() {
            back();
        }
        return;
    }
    // SAFETY: gives a window of this thread or null.
    let active = unsafe { GetActiveWindow() };
    // SAFETY: as above.
    let seen = !active.is_null() && is_own(active) && unsafe { IsWindowVisible(active) } != 0;
    if seen && bae_in_front() {
        general::turn().say(&Reply::InFront(active as usize));
        return;
    }
    // (With its window gone nobody is in front, unless the user went elsewhere.)
    // SAFETY: gives a window or null.
    if TOOK.swap(false, Ordering::Relaxed) && unsafe { GetForegroundWindow() }.is_null() {
        back();
    }
}

/// BAE's window is in front again.
fn back() {
    TOOK.store(false, Ordering::Relaxed);
    if let Some(bae) = dialog::owner() {
        // SAFETY: BAE's window; what this process may do while it was in front last.
        unsafe { SetForegroundWindow(bae.cast()) };
    }
}

unsafe extern "system" fn fires(_: HWND, _: u32, timer: usize, _: u32) {
    if tick() == Next::Rest {
        // SAFETY: the timer that fires.
        unsafe { KillTimer(std::ptr::null_mut(), timer) };
        TICKS.store(false, Ordering::Relaxed);
        // (What BAE said since `tick` looked would wait else.)
        if NEW.load(Ordering::Relaxed) {
            wake();
        }
    }
}

pub(super) fn run() {
    let mut message = MSG::default();
    loop {
        if !TICKS.swap(true, Ordering::Relaxed) {
            // SAFETY: a timer of this thread's; `fires` has its signature.
            unsafe {
                SetTimer(
                    std::ptr::null_mut(),
                    0,
                    EVERY.as_millis() as u32,
                    Some(fires),
                )
            };
        }
        // SAFETY: the thread's messages, to the windows they are for. (WM_QUIT is for AE's
        // end: BAE's is what counts.)
        unsafe {
            GetMessageW(&mut message, std::ptr::null_mut(), 0, 0);
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}
