//! macOS: PuLinTo as a menu bar program.
//!
//! The pure parts — key translation, the menu as data, the rule files, the
//! LaunchAgent and the paths — compile everywhere and are tested on Linux.
//! The AppKit glue (`app`, `ui`) is macOS only.

pub mod keys;
pub mod menu;
pub mod rules;
pub mod support;

#[cfg(target_os = "macos")]
mod app;
#[cfg(target_os = "macos")]
mod ui;

#[cfg(target_os = "macos")]
pub use app::main;
