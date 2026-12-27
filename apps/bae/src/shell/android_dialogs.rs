//! Android file and message dialogs, drawn by the activity (`BaeActivity`).
//!
//! Android has no native open/save panel that returns file-system paths. The activity's
//! browser lists shared storage and returns real paths, which BAE projects store and
//! footage references need.

use std::path::{Path, PathBuf};

use bae_android_host::Pick;
use bae_ui::files::{OpenRequest, SaveRequest};

use crate::i18n::tr;

const PROJECT: &[&str] = &["bae", "baez", "json", "aep", "mogrt"];
const SAVE: &[&str] = &["bae", "baez", "aep"];

pub(super) fn pick_project() -> Option<PathBuf> {
    pick_file(Pick::File, tr("Open Project"), PROJECT, None, None)
}

pub(super) fn pick_save_path(name: &str, directory: Option<&Path>) -> Option<PathBuf> {
    let path = pick(
        Pick::Save,
        tr("Save As"),
        &strings(SAVE),
        directory,
        Some(name),
    )?
    .into_iter()
    .next()?;
    super::dialogs::with_extension(path, SAVE)
}

pub(super) fn open(request: &OpenRequest) -> Vec<PathBuf> {
    let mode = if request.multiple {
        Pick::Files
    } else {
        Pick::File
    };
    pick(mode, &request.title, &choices(&request.filters), None, None).unwrap_or_default()
}

pub(super) fn pick_folder(title: &str, initial: Option<&Path>) -> Option<PathBuf> {
    pick(Pick::Folder, title, &[], initial, None)?
        .into_iter()
        .next()
}

pub(super) fn save(request: &SaveRequest) -> Option<PathBuf> {
    let extensions = choices(&request.filters);
    let path = pick(
        Pick::Save,
        &request.title,
        &extensions,
        request.directory.as_deref(),
        Some(&request.file_name),
    )?
    .into_iter()
    .next()?;
    if extensions.is_empty() {
        Some(path)
    } else {
        let known: Vec<&str> = extensions.iter().map(String::as_str).collect();
        super::dialogs::with_extension(path, &known)
    }
}

pub(super) fn pick_skin() -> Option<PathBuf> {
    pick_file(Pick::File, tr("BAE Skin"), &["toml"], None, None)
}

pub(super) fn save_skin(name: &str) -> Option<PathBuf> {
    let path = pick(
        Pick::Save,
        tr("BAE Skin"),
        &strings(&["toml"]),
        None,
        Some(name),
    )?
    .into_iter()
    .next()?;
    super::dialogs::with_extension(path, &["toml"])
}

pub(super) fn show_message(title: &str, description: &str) {
    bae_android_host::message(title, description);
}

fn pick_file(
    mode: Pick,
    title: &str,
    extensions: &[&str],
    directory: Option<&Path>,
    name: Option<&str>,
) -> Option<PathBuf> {
    pick(mode, title, &strings(extensions), directory, name)?
        .into_iter()
        .next()
}

fn pick(
    mode: Pick,
    title: &str,
    extensions: &[String],
    directory: Option<&Path>,
    name: Option<&str>,
) -> Option<Vec<PathBuf>> {
    let directory = directory
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default();
    bae_android_host::pick(mode, title, extensions, &directory, name.unwrap_or(""))
        .map(|paths| paths.into_iter().map(PathBuf::from).collect())
}

fn strings(extensions: &[&str]) -> Vec<String> {
    extensions
        .iter()
        .map(|extension| (*extension).to_owned())
        .collect()
}

/// The extensions a picker request allows; empty means any file.
fn choices(filters: &[(String, Vec<String>)]) -> Vec<String> {
    if filters
        .iter()
        .flat_map(|(_, extensions)| extensions)
        .any(|extension| extension.is_empty() || extension == "*")
    {
        return Vec::new();
    }
    let mut chosen: Vec<String> = Vec::new();
    for extension in filters.iter().flat_map(|(_, extensions)| extensions) {
        if !chosen
            .iter()
            .any(|known| known.eq_ignore_ascii_case(extension))
        {
            chosen.push(extension.clone());
        }
    }
    chosen
}
