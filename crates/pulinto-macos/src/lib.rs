//! macOS bindings for PuLinTo: the event tap, synthetic input, input-source
//! switching (through `pulinto-layout`), the focused program, the selection and
//! the privacy permissions.
//!
//! The modules that call Apple frameworks compile only on macOS. The logic they
//! rest on — modifier flags, Unicode chunking, typist planning, settings URLs —
//! is plain Rust, always compiled and tested on Linux.

pub mod clip;
pub mod keys;
pub mod perm;
pub mod text;
pub mod typist;

#[cfg(target_os = "macos")]
pub mod focus;
#[cfg(target_os = "macos")]
pub mod post;
#[cfg(target_os = "macos")]
pub mod runloop;
#[cfg(target_os = "macos")]
pub mod selection;
#[cfg(target_os = "macos")]
pub mod tap;

/// `kCGEventSourceUserData` value marking events the daemon posts itself
/// ("PULI"). The tap lets them through without calling the engine.
pub const EVENT_TAG: i64 = 0x5055_4C49;
