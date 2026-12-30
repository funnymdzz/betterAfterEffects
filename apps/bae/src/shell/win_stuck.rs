//! A plug-in's window that waits for the user keeps BAE's own from taking anything until it is
//! closed (Windows). When the plug-in is stuck neither can be used, and what is not saved
//! would be lost: the user is asked whether to end the plug-in, in a box of the system's that
//! belongs to neither window.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use bae_ui::tr;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Diagnostics::Debug::{EXCEPTION_POINTERS, SetUnhandledExceptionFilter};
use windows::Win32::System::Threading::{GetCurrentThreadId, Sleep};
use windows::Win32::UI::WindowsAndMessaging::{
    IDYES, IsHungAppWindow, MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TOPMOST,
    MB_YESNO, MessageBoxW,
};
use windows::core::HSTRING;

const LOOK: Duration = Duration::from_millis(500);
/// The window has not answered the system for this long before the user is asked, and for this
/// long after they said to wait. (It may only be busy: with a preview of its own.)
const PATIENCE: Duration = Duration::from_secs(10);
const LONGER: Duration = Duration::from_secs(60);

/// Looks after one plug-in's window for as long as it is there.
#[derive(Default)]
pub(super) struct Watch(Arc<AtomicBool>);

impl Drop for Watch {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

impl Watch {
    /// The process `pid` runs the plug-in `name`.
    pub(super) fn start(&self, pid: u32, name: String) {
        let over = self.0.clone();
        let started = std::thread::Builder::new()
            .name("bae-aex-stuck".into())
            .spawn(move || run(pid, &name, &over));
        if let Err(e) = started {
            tracing::warn!("nobody looks after the plug-in's window: {e}");
        }
    }
}

fn run(pid: u32, name: &str, over: &AtomicBool) {
    let is_over = || over.load(Ordering::Relaxed);
    let (mut since, mut patience) = (None::<Instant>, PATIENCE);
    while !is_over() {
        std::thread::sleep(LOOK);
        let window = bae_platform::unseen::window_of(pid, false, &[]);
        // SAFETY: any window, also one that is gone.
        let stuck = window.is_some_and(|w| unsafe { IsHungAppWindow(HWND(w.id as _)) }.as_bool());
        if !stuck {
            since = None;
            continue;
        }
        if since.get_or_insert_with(Instant::now).elapsed() < patience {
            continue;
        }
        tracing::warn!("the window of the plug-in {name} does not answer");
        let ends = ask(name);
        if is_over() {
            return;
        }
        if ends {
            tracing::warn!("the user ends the plug-in {name}");
            if let Err(e) = bae_platform::process::signal(pid, 1) {
                tracing::warn!("the plug-in {name} did not end: {e}");
            }
            return;
        }
        (since, patience) = (None, LONGER);
    }
}

static ENDING: AtomicU32 = AtomicU32::new(0);

/// This thread ends BAE, and saves and says something first: another one that faults meanwhile
/// (it works with a device that is gone) waits, and does not take the process with it.
pub(super) fn hold_other_faults() {
    unsafe extern "system" fn hold(_: *const EXCEPTION_POINTERS) -> i32 {
        // SAFETY: asks for this thread's number, and sleeps.
        unsafe {
            while ENDING.load(Ordering::SeqCst) != GetCurrentThreadId() {
                Sleep(u32::MAX);
            }
        }
        // EXCEPTION_CONTINUE_SEARCH
        0
    }
    // SAFETY: `hold` is a function of the program, there until its end.
    unsafe {
        ENDING.store(GetCurrentThreadId(), Ordering::SeqCst);
        SetUnhandledExceptionFilter(Some(hold));
    }
}

/// Says `text`, and returns once it was read. On a thread of its own: this one crashed, and
/// must not be given its windows' messages.
pub(super) fn say(text: &str) {
    let text = HSTRING::from(text);
    let said = std::thread::Builder::new().spawn(move || {
        let how = MB_OK | MB_ICONERROR | MB_SETFOREGROUND | MB_TOPMOST;
        // SAFETY: strings that outlive the call, and no window it belongs to.
        unsafe { MessageBoxW(None, &text, &HSTRING::from("BAE"), how) }
    });
    if let Ok(said) = said {
        let _ = said.join();
    }
}

fn ask(name: &str) -> bool {
    let text = tr(
        "The window of the plug-in “{name}” does not respond, and BAE cannot be used while it is open.\n\nEnd the plug-in? What you changed in its window is lost. Your project stays as it is and can be saved.",
    );
    let text = HSTRING::from(text.replace("{name}", name));
    let how = MB_YESNO | MB_ICONWARNING | MB_SETFOREGROUND | MB_TOPMOST;
    // SAFETY: strings that outlive the call, and no window it belongs to.
    unsafe { MessageBoxW(None, &text, &HSTRING::from("BAE"), how) == IDYES }
}
