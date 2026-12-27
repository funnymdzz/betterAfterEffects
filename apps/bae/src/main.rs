//! BAE desktop application entry point.
//!
//! The application itself is the `bae` library (`lib.rs`); this binary only hands the
//! process to it, with the Windows GUI subsystem so a double-click opens no console.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    bae::run()
}
