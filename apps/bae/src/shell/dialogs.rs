//! Native file dialogs for the file commands: NSOpenPanel / NSSavePanel sheets on macOS,
//! IFileOpenDialog / IFileSaveDialog on Windows, and the activity's browser on Android.
//! They are owned by the main window. Save As on Windows is our
//! own IFileSaveDialog ([`super::win_save`]), which treats a `.bae` folder as the project it is
//! instead of walking into it. Questions and errors are AE-style alerts, not native message
//! boxes ([`crate::files::Asking`]).
//!
//! A project is one file; an earlier version saved a `.bae` as a folder. macOS panels can pick
//! a file or a folder, so the open panel accepts both; Windows dialogs pick one or the other,
//! so there the user picks the `project.json` inside such a folder (`document::project_path`
//! maps it back).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use winit::window::Window;

use crate::files::{FileDialogs, NoDialogs, UnsavedChoice};
#[cfg(any(target_os = "macos", windows))]
use crate::i18n::tr;

/// The native dialogs, as sheets / owned windows of `parent`.
pub struct Native {
    #[cfg_attr(target_os = "android", allow(dead_code))]
    parent: Option<Arc<Window>>,
}

impl Native {
    pub fn new(parent: Option<Arc<Window>>) -> Self {
        Native { parent }
    }
}

#[cfg(any(target_os = "macos", windows))]
impl Native {
    fn files(&self) -> rfd::FileDialog {
        let dialog = rfd::FileDialog::new();
        match &self.parent {
            Some(window) => dialog.set_parent(&**window),
            None => dialog,
        }
    }
}

#[cfg(any(target_os = "macos", windows))]
impl FileDialogs for Native {
    fn pick_project(&mut self) -> Option<PathBuf> {
        // After Effects projects open too (#866).
        let dialog = self.files().set_title(tr("Open Project"));
        #[cfg(target_os = "macos")]
        return dialog
            .add_filter(tr("All Acceptable Files"), &["bae", "baez", "aep", "mogrt"])
            .pick_file_or_folder();
        #[cfg(windows)]
        return dialog
            .add_filter(
                tr("All Acceptable Files"),
                &["bae", "baez", "json", "aep", "mogrt"],
            )
            .add_filter(
                tr("BAE Project (.bae, .baez, project.json)"),
                &["bae", "baez", "json"],
            )
            .add_filter(tr("After Effects Project (.aep)"), &["aep"])
            .add_filter(tr("Motion Graphics Template (.mogrt)"), &["mogrt"])
            .pick_file();
    }

    fn pick_save_path(&mut self, name: &str, dir: Option<&Path>) -> Option<PathBuf> {
        #[cfg(target_os = "macos")]
        {
            let mut dialog = self
                .files()
                .set_title(tr("Save As"))
                .set_file_name(name)
                .set_format_label(tr("Format:"))
                .add_filter(tr("BAE Project"), &["bae"])
                .add_filter(tr("BAE Package"), &["baez"])
                .add_filter(tr("After Effects Project (.aep)"), &["aep"]);
            if let Some(dir) = dir {
                dialog = dialog.set_directory(dir);
            }
            dialog.save_file()
        }
        // Our own IFileSaveDialog: rfd's walks into `.bae` folders (issue #126).
        #[cfg(windows)]
        {
            super::win_save::pick(&super::win_save::SaveRequest {
                title: tr("Save As"),
                name,
                dir,
                types: &[
                    (tr("BAE Project"), "bae"),
                    (tr("BAE Package"), "baez"),
                    (tr("After Effects Project (.aep)"), "aep"),
                ],
                parent: self.parent.as_deref().and_then(hwnd),
            })
        }
    }

    fn save_dialog_confirms_replace(&self) -> bool {
        // In BAE.app, a `.bae` folder is a package (Info.plist), so the save
        // panel treats it as a file and asks before replacing; a bare binary
        // does not. (It always asks about files.)
        cfg!(target_os = "macos")
            && std::env::current_exe()
                .is_ok_and(|exe| exe.to_string_lossy().contains(".app/Contents/MacOS/"))
    }

    // The questions and errors are alerts ([`crate::files::Asking`]); a run
    // without them asks nothing.
    fn ask_unsaved(&mut self, name: &str) -> UnsavedChoice {
        NoDialogs.ask_unsaved(name)
    }

    fn confirm_replace(&mut self, name: &str) -> bool {
        NoDialogs.confirm_replace(name)
    }

    fn error(&mut self, message: &str) {
        NoDialogs.error(message);
    }
}

/// The window's Win32 handle, to own the save dialog.
#[cfg(windows)]
pub(super) fn hwnd(window: &Window) -> Option<windows::Win32::Foundation::HWND> {
    use winit::raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(windows::Win32::Foundation::HWND(
            handle.hwnd.get() as *mut std::ffi::c_void
        )),
        _ => None,
    }
}

/// Has BAE's window take the pointer and the keys again. A plug-in's window that waits for an
/// answer stops that ("modal"), and only the plug-in undoes it: not one that crashed or was
/// ended meanwhile, after which nothing in BAE could be clicked any more, nor saved.
#[cfg(windows)]
pub(super) fn take_input_again(window: &Window) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, IsWindowEnabled};
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, GW_OWNER, GetWindow, GetWindowThreadProcessId, IsWindowVisible,
    };
    let Some(ours) = hwnd(window) else {
        return;
    };
    // SAFETY: the window is alive and of this thread; the others are only asked about.
    unsafe {
        if IsWindowEnabled(ours).as_bool() {
            return;
        }
        // (BAE's own system dialogs do the same, for as long as they are open.)
        let mut last = None;
        while let Ok(dialog) = FindWindowExW(
            None,
            last,
            windows::core::w!("#32770"),
            windows::core::PCWSTR::null(),
        ) {
            let mut process = 0;
            GetWindowThreadProcessId(dialog, Some(&mut process));
            let owned = GetWindow(dialog, GW_OWNER).is_ok_and(|owner| owner == ours);
            if process == std::process::id() && owned && IsWindowVisible(dialog).as_bool() {
                return;
            }
            last = Some(dialog);
        }
        tracing::warn!("a plug-in ended and left BAE's window without input: given back");
        let _ = EnableWindow(ours, true);
    }
}

#[cfg(target_os = "android")]
impl FileDialogs for Native {
    fn pick_project(&mut self) -> Option<PathBuf> {
        super::android_dialogs::pick_project()
    }

    fn pick_save_path(&mut self, name: &str, dir: Option<&Path>) -> Option<PathBuf> {
        super::android_dialogs::pick_save_path(name, dir)
    }

    fn ask_unsaved(&mut self, name: &str) -> UnsavedChoice {
        NoDialogs.ask_unsaved(name)
    }

    fn confirm_replace(&mut self, name: &str) -> bool {
        NoDialogs.confirm_replace(name)
    }

    fn error(&mut self, message: &str) {
        NoDialogs.error(message);
    }
}

/// The native open panel for modules ([`bae_ui::files::FilePicker`]): File >
/// Import and other choosers, owned by the main window.
pub struct NativePicker {
    #[cfg_attr(target_os = "android", allow(dead_code))]
    parent: Option<Arc<Window>>,
}

impl NativePicker {
    pub fn new(parent: Option<Arc<Window>>) -> Self {
        NativePicker { parent }
    }
}

impl bae_ui::files::FilePicker for NativePicker {
    #[cfg(target_os = "macos")]
    fn import(&self, request: &bae_ui::files::OpenRequest) -> bae_ui::files::ImportSelection {
        super::mac_panels::import(self.parent.as_deref(), request)
    }

    #[cfg(windows)]
    fn import(&self, request: &bae_ui::files::OpenRequest) -> bae_ui::files::ImportSelection {
        super::win_import::pick(request, self.parent.as_deref().and_then(hwnd))
    }

    #[cfg(any(target_os = "macos", windows))]
    fn pick_folder(&self, title: &str) -> Option<PathBuf> {
        Native::new(self.parent.clone())
            .files()
            .set_title(title)
            .pick_folder()
    }
    #[cfg(any(target_os = "macos", windows))]
    fn open(&self, request: &bae_ui::files::OpenRequest) -> Vec<PathBuf> {
        let mut dialog = Native::new(self.parent.clone())
            .files()
            .set_title(&request.title);
        for (label, extensions) in &request.filters {
            dialog = dialog.add_filter(label, extensions);
        }
        #[cfg(target_os = "macos")]
        if request.folders {
            return if request.multiple {
                dialog.pick_files_or_folders().unwrap_or_default()
            } else {
                dialog.pick_file_or_folder().into_iter().collect()
            };
        }
        if request.multiple {
            dialog.pick_files().unwrap_or_default()
        } else {
            dialog.pick_file().into_iter().collect()
        }
    }

    #[cfg(target_os = "android")]
    fn pick_folder(&self, title: &str) -> Option<PathBuf> {
        super::android_dialogs::pick_folder(title, None)
    }

    #[cfg(target_os = "android")]
    fn open(&self, request: &bae_ui::files::OpenRequest) -> Vec<PathBuf> {
        super::android_dialogs::open(request)
    }

    #[cfg(target_os = "android")]
    fn save(&self, request: &bae_ui::files::SaveRequest) -> Option<PathBuf> {
        super::android_dialogs::save(request)
    }

    #[cfg(any(target_os = "macos", windows))]
    fn save(&self, request: &bae_ui::files::SaveRequest) -> Option<PathBuf> {
        let mut dialog = Native::new(self.parent.clone())
            .files()
            .set_title(&request.title)
            .set_file_name(&request.file_name);
        if let Some(dir) = &request.directory {
            dialog = dialog.set_directory(dir);
        }
        for (label, extensions) in &request.filters {
            dialog = dialog.add_filter(label, extensions);
        }
        dialog.save_file()
    }
}

/// The extension of the chosen type when the dialog did not append one.
#[cfg(target_os = "android")]
pub(super) fn with_extension(path: PathBuf, known: &[&str]) -> Option<PathBuf> {
    let has = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            known
                .iter()
                .any(|known| known.eq_ignore_ascii_case(extension))
        });
    match known.first() {
        Some(first) if !has => {
            let mut name = path.file_name()?.to_os_string();
            name.push(".");
            name.push(first);
            Some(path.with_file_name(name))
        }
        _ => Some(path),
    }
}

/// Shows a message box for a failure that happens after the main window is gone.
#[cfg(target_os = "android")]
pub(super) fn show_message(title: &str, description: &str) {
    super::android_dialogs::show_message(title, description);
}

/// Shows a message box for a failure that happens after the main window is gone.
#[cfg(any(target_os = "macos", windows))]
pub(super) fn show_message(title: &str, description: &str) {
    rfd::MessageDialog::new()
        .set_title(title)
        .set_description(description)
        .show();
}

/// Picks a folder for a preference; `initial` is where the dialog starts.
#[cfg(target_os = "android")]
pub(super) fn pick_folder(
    _parent: Option<&Window>,
    title: &str,
    initial: Option<&Path>,
) -> Option<PathBuf> {
    super::android_dialogs::pick_folder(title, initial)
}

/// Picks a folder for a preference; `initial` is where the dialog starts.
#[cfg(any(target_os = "macos", windows))]
pub(super) fn pick_folder(
    parent: Option<&Window>,
    title: &str,
    initial: Option<&Path>,
) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new().set_title(title);
    if let Some(parent) = parent {
        dialog = dialog.set_parent(parent);
    }
    if let Some(initial) = initial {
        dialog = dialog.set_directory(initial);
    }
    dialog.pick_folder()
}

/// Picks a `.toml` skin file to import.
#[cfg(target_os = "android")]
pub(super) fn pick_skin(_parent: Option<&Window>) -> Option<PathBuf> {
    super::android_dialogs::pick_skin()
}

/// Picks a `.toml` skin file to import.
#[cfg(any(target_os = "macos", windows))]
pub(super) fn pick_skin(parent: Option<&Window>) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new().add_filter(tr("BAE Skin"), &["toml"]);
    if let Some(parent) = parent {
        dialog = dialog.set_parent(parent);
    }
    dialog.pick_file()
}

/// Saves a skin file under `name`.
#[cfg(target_os = "android")]
pub(super) fn save_skin(_parent: Option<&Window>, name: &str) -> Option<PathBuf> {
    super::android_dialogs::save_skin(name)
}

/// Saves a skin file under `name`.
#[cfg(any(target_os = "macos", windows))]
pub(super) fn save_skin(parent: Option<&Window>, name: &str) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new()
        .add_filter(tr("BAE Skin"), &["toml"])
        .set_file_name(name);
    if let Some(parent) = parent {
        dialog = dialog.set_parent(parent);
    }
    dialog.save_file()
}
