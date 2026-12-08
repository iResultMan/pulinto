//! The program in front and whether secure input is on.

use objc2_app_kit::NSWorkspace;

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn IsSecureEventInputEnabled() -> u8;
}

/// Bundle id of the frontmost application in lower case (`com.apple.textedit`),
/// the key the per-program rules use. The value is kept current by AppKit only
/// while the main run loop runs.
pub fn frontmost_bundle_id() -> Option<String> {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    Some(app.bundleIdentifier()?.to_string().to_lowercase())
}

/// True while some process (a password field, `sudo` in Terminal) has secure
/// event input on: the daemon must neither read nor type then.
pub fn secure_input_enabled() -> bool {
    // SAFETY: no arguments, no preconditions.
    unsafe { IsSecureEventInputEnabled() != 0 }
}

/// Focus probe with the method names of the engine's `MacFocus`.
#[derive(Debug, Default, Clone, Copy)]
pub struct MacFocusProbe;

impl MacFocusProbe {
    pub fn app_id(&self) -> Option<String> {
        frontmost_bundle_id()
    }

    pub fn secure_input(&self) -> bool {
        secure_input_enabled()
    }
}
