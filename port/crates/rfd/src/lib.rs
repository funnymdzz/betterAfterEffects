//! The part of rfd's API BAE uses, on Android. See `Cargo.toml`.
#![cfg(target_os = "android")]

use std::path::{Path, PathBuf};

use bae_android_host::{pick, Pick};

#[derive(Clone, Debug, Default)]
pub struct FileDialog {
    title: String,
    extensions: Vec<String>,
    directory: String,
    file_name: String,
}

impl FileDialog {
    pub fn new() -> Self {
        Self::default()
    }

    /// All filters are offered together.
    pub fn add_filter(mut self, _name: impl Into<String>, extensions: &[impl ToString]) -> Self {
        self.extensions
            .extend(extensions.iter().map(ToString::to_string));
        self
    }

    pub fn set_directory<P: AsRef<Path>>(mut self, path: P) -> Self {
        self.directory = path.as_ref().to_string_lossy().into_owned();
        self
    }

    pub fn set_file_name(mut self, name: impl Into<String>) -> Self {
        self.file_name = name.into();
        self
    }

    pub fn set_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// There is one activity: every dialog is its.
    pub fn set_parent<W: ?Sized>(self, _parent: &W) -> Self {
        self
    }

    pub fn pick_file(self) -> Option<PathBuf> {
        self.run(Pick::File)?.into_iter().next()
    }

    pub fn pick_files(self) -> Option<Vec<PathBuf>> {
        self.run(Pick::Files)
    }

    pub fn pick_folder(self) -> Option<PathBuf> {
        self.run(Pick::Folder)?.into_iter().next()
    }

    pub fn save_file(self) -> Option<PathBuf> {
        self.run(Pick::Save)?.into_iter().next()
    }

    fn run(self, mode: Pick) -> Option<Vec<PathBuf>> {
        let any = self.extensions.iter().any(|e| e == "*" || e.is_empty());
        let extensions = if any { &[][..] } else { &self.extensions[..] };
        let chosen = pick(
            mode,
            &self.title,
            extensions,
            &self.directory,
            &self.file_name,
        )?;
        Some(chosen.into_iter().map(PathBuf::from).collect())
    }
}

#[derive(Clone, Debug, Default)]
pub struct MessageDialog {
    title: String,
    description: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MessageDialogResult {
    Ok,
}

impl MessageDialog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_title(mut self, text: impl Into<String>) -> Self {
        self.title = text.into();
        self
    }

    pub fn set_description(mut self, text: impl Into<String>) -> Self {
        self.description = text.into();
        self
    }

    pub fn show(self) -> MessageDialogResult {
        bae_android_host::message(&self.title, &self.description);
        MessageDialogResult::Ok
    }
}
