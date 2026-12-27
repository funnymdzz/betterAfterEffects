//! Port: file dialogs on Linux (the XDG desktop portal, through rfd) and Android (the
//! activity's own file browser, through the rfd shim in `port/crates/rfd`).

use std::path::{Path, PathBuf};

use bae_ui::files::{OpenRequest, SaveRequest};

use crate::i18n::tr;

pub(super) fn pick_project() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(tr("Open Project"))
        .add_filter(
            tr("All Acceptable Files"),
            &["bae", "baez", "json", "aep", "mogrt"],
        )
        .pick_file()
}

pub(super) fn pick_save_path(name: &str, dir: Option<&Path>) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new()
        .set_title(tr("Save As"))
        .set_file_name(name)
        .add_filter(tr("BAE Project"), &["bae"])
        .add_filter(tr("BAE Package"), &["baez"])
        .add_filter(tr("After Effects Project (.aep)"), &["aep"]);
    if let Some(dir) = dir {
        dialog = dialog.set_directory(dir);
    }
    with_extension(dialog.save_file()?, &["bae", "baez", "aep"])
}

pub(super) fn open(request: &OpenRequest) -> Vec<PathBuf> {
    let mut dialog = rfd::FileDialog::new().set_title(&request.title);
    for (label, extensions) in &request.filters {
        dialog = dialog.add_filter(label, extensions);
    }
    if request.multiple {
        dialog.pick_files().unwrap_or_default()
    } else {
        dialog.pick_file().into_iter().collect()
    }
}

pub(super) fn pick_folder(title: &str) -> Option<PathBuf> {
    rfd::FileDialog::new().set_title(title).pick_folder()
}

pub(super) fn save(request: &SaveRequest) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new()
        .set_title(&request.title)
        .set_file_name(&request.file_name);
    if let Some(dir) = &request.directory {
        dialog = dialog.set_directory(dir);
    }
    for (label, extensions) in &request.filters {
        dialog = dialog.add_filter(label, extensions);
    }
    let path = dialog.save_file()?;
    let known: Vec<&str> = request
        .filters
        .iter()
        .flat_map(|(_, extensions)| extensions.iter().map(String::as_str))
        .collect();
    with_extension(path, &known)
}

/// These dialogs give back the name as it was typed; the Mac's and Windows' add the
/// extension of the chosen type. `known`: the first is the default.
fn with_extension(path: PathBuf, known: &[&str]) -> Option<PathBuf> {
    let has = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| known.iter().any(|k| k.eq_ignore_ascii_case(e)));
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
