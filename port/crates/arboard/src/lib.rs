//! The part of arboard's API BAE uses, on Android. See `Cargo.toml`.
#![cfg(target_os = "android")]

use std::borrow::Cow;
use std::fmt;

#[derive(Clone, Debug)]
pub struct ImageData<'a> {
    pub width: usize,
    pub height: usize,
    pub bytes: Cow<'a, [u8]>,
}

#[derive(Clone, Debug)]
pub enum Error {
    ContentNotAvailable,
    ClipboardNotSupported,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Error::ContentNotAvailable => "the clipboard has nothing of this kind",
            Error::ClipboardNotSupported => "not supported on Android",
        })
    }
}

impl std::error::Error for Error {}

pub struct Clipboard(());

impl Clipboard {
    pub fn new() -> Result<Self, Error> {
        Ok(Clipboard(()))
    }

    pub fn get_text(&mut self) -> Result<String, Error> {
        bae_android_host::clipboard_text().ok_or(Error::ContentNotAvailable)
    }

    pub fn set_text<'a>(&mut self, text: impl Into<Cow<'a, str>>) -> Result<(), Error> {
        if bae_android_host::set_clipboard_text(&text.into()) {
            Ok(())
        } else {
            Err(Error::ClipboardNotSupported)
        }
    }

    /// Android's clipboard takes pictures only through a content provider.
    pub fn set_image(&mut self, _image: ImageData<'_>) -> Result<(), Error> {
        Err(Error::ClipboardNotSupported)
    }
}
