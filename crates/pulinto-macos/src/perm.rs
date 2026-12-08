//! The two privacy permissions the daemon needs: Accessibility (to post
//! events, run an active tap and read the selection) and Input Monitoring (to
//! read keys, required since macOS 10.15).

/// A pane of System Settings → Privacy & Security.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPane {
    Accessibility,
    InputMonitoring,
}

impl SettingsPane {
    /// URL that opens the pane.
    pub fn url(self) -> &'static str {
        match self {
            SettingsPane::Accessibility => {
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"
            }
            SettingsPane::InputMonitoring => {
                "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent"
            }
        }
    }
}

/// Which permissions to ask for when the event tap is refused, as
/// (Accessibility, Input Monitoring). Accessibility first and alone: an
/// active tap runs on it by itself (10.15.7 and 13.7 both work with it
/// alone), so Input Monitoring is asked for only when Accessibility is on and
/// the tap is still refused. When both checks say granted yet the tap is
/// refused (an entry another copy made), both are named.
pub fn to_ask(accessibility: bool, input_monitoring: bool) -> (bool, bool) {
    match (accessibility, input_monitoring) {
        (false, _) => (true, false),
        (true, false) => (false, true),
        (true, true) => (true, true),
    }
}

/// Which of PuLinTo's own privacy entries to drop before asking again, as
/// `tccutil reset` names them: the one asked for whose check says off. An
/// entry made by another copy (an older build, the one on the mounted DMG)
/// keeps that copy's signature, stays ticked and does not count; turning it
/// off and on does not help. Dropped, it is made again for this copy, off,
/// and the switch is all that is left. A permission that is on is never
/// touched.
pub fn services_to_reset(accessibility: bool, input_monitoring: bool) -> Vec<&'static str> {
    match (accessibility, input_monitoring) {
        (false, _) => vec!["Accessibility"],
        (true, false) => vec!["ListenEvent"],
        (true, true) => Vec::new(),
    }
}

/// `IOHIDRequestType` value for keyboard monitoring (`kIOHIDRequestTypeListenEvent`).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const IOHID_REQUEST_TYPE_LISTEN_EVENT: u32 = 1;

/// Answer of `IOHIDCheckAccess` (`IOHIDAccessType`).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HidAccess {
    Granted,
    Denied,
    /// The user was never asked.
    Unknown,
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
impl HidAccess {
    /// Unrecognised values count as "not granted yet".
    fn from_raw(raw: u32) -> Self {
        match raw {
            0 => HidAccess::Granted,
            1 => HidAccess::Denied,
            _ => HidAccess::Unknown,
        }
    }

    /// Same meaning as the former CoreGraphics preflight call: only a grant is true.
    fn granted(self) -> bool {
        self == HidAccess::Granted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hid_access_maps_to_granted_only_for_zero() {
        assert_eq!(HidAccess::from_raw(0), HidAccess::Granted);
        assert_eq!(HidAccess::from_raw(1), HidAccess::Denied);
        assert_eq!(HidAccess::from_raw(2), HidAccess::Unknown);
        assert_eq!(HidAccess::from_raw(77), HidAccess::Unknown);
        assert!(HidAccess::Granted.granted());
        assert!(!HidAccess::Denied.granted());
        assert!(!HidAccess::Unknown.granted());
    }

    #[test]
    fn no_core_graphics_event_access_symbols_in_crate_sources() {
        // Absent on macOS 10.15; the names are split so this file does not match itself.
        let banned = [
            ["CGPreflight", "ListenEventAccess"].concat(),
            ["CGRequest", "ListenEventAccess"].concat(),
            ["CGPreflight", "PostEventAccess"].concat(),
            ["CGRequest", "PostEventAccess"].concat(),
        ];
        for dir in [concat!(env!("CARGO_MANIFEST_DIR"), "/src"), concat!(env!("CARGO_MANIFEST_DIR"), "/../pulintod/src/macos")] {
            let mut stack = vec![std::path::PathBuf::from(dir)];
            while let Some(path) = stack.pop() {
                if path.is_dir() {
                    stack.extend(std::fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let text = std::fs::read_to_string(&path).unwrap();
                    for name in &banned {
                        assert!(!text.contains(name.as_str()), "{name} found in {}", path.display());
                    }
                }
            }
        }
    }

    #[test]
    fn accessibility_is_asked_for_first_and_alone() {
        assert_eq!(to_ask(false, false), (true, false));
        assert_eq!(to_ask(false, true), (true, false));
        assert_eq!(to_ask(true, false), (false, true));
        assert_eq!(to_ask(true, true), (true, true));
    }

    #[test]
    fn only_the_permission_asked_for_and_off_is_reset() {
        assert_eq!(services_to_reset(false, false), vec!["Accessibility"]);
        assert_eq!(services_to_reset(false, true), vec!["Accessibility"]);
        assert_eq!(services_to_reset(true, false), vec!["ListenEvent"]);
        assert_eq!(services_to_reset(true, true), Vec::<&str>::new());
    }

    #[test]
    fn panes_open_their_privacy_section() {
        assert_eq!(
            SettingsPane::Accessibility.url(),
            "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"
        );
        assert_eq!(
            SettingsPane::InputMonitoring.url(),
            "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent"
        );
    }
}

#[cfg(target_os = "macos")]
mod system {
    use objc2_app_kit::NSWorkspace;
    use objc2_application_services::{kAXTrustedCheckOptionPrompt, AXIsProcessTrustedWithOptions};
    use objc2_core_foundation::{CFBoolean, CFDictionary, CFString};
    use objc2_foundation::{NSBundle, NSString, NSURL};

    use super::{HidAccess, SettingsPane, IOHID_REQUEST_TYPE_LISTEN_EVENT};

    // IOKit/hid/IOHIDLib.h, available since macOS 10.15 (unlike the CoreGraphics twins).
    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOHIDCheckAccess(request_type: u32) -> u32;
        fn IOHIDRequestAccess(request_type: u32) -> bool;
    }

    /// Whether the process may post events and read other programs through
    /// Accessibility. With `prompt` macOS shows its own request dialog once.
    pub fn accessibility_trusted(prompt: bool) -> bool {
        // SAFETY: a framework constant used as a dictionary key.
        let key: &CFString = unsafe { kAXTrustedCheckOptionPrompt };
        let options = CFDictionary::<CFString, CFBoolean>::from_slices(&[key], &[CFBoolean::new(prompt)]);
        // SAFETY: a dictionary of the documented key and a CFBoolean.
        unsafe { AXIsProcessTrustedWithOptions(Some(options.as_opaque())) }
    }

    /// Whether Input Monitoring is granted, without asking.
    pub fn input_monitoring_granted() -> bool {
        // SAFETY: plain C call with an integer argument.
        HidAccess::from_raw(unsafe { IOHIDCheckAccess(IOHID_REQUEST_TYPE_LISTEN_EVENT) }).granted()
    }

    /// Ask for Input Monitoring; macOS shows its dialog the first time only.
    pub fn request_input_monitoring() -> bool {
        // SAFETY: plain C call with an integer argument.
        unsafe { IOHIDRequestAccess(IOHID_REQUEST_TYPE_LISTEN_EVENT) }
    }

    /// Drops this app's own entry for `service` (see `services_to_reset`).
    /// Without a bundle id (a bare binary, not PuLinTo.app) nothing is run:
    /// `tccutil reset` without one would reset the service for every app.
    pub fn reset(service: &str) -> bool {
        let Some(id) = NSBundle::mainBundle().bundleIdentifier() else { return false };
        let id = id.to_string();
        if id.is_empty() {
            return false;
        }
        std::process::Command::new("/usr/bin/tccutil")
            .args(["reset", service, &id])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    /// Open the pane in System Settings; false when it could not be opened.
    pub fn open_settings(pane: SettingsPane) -> bool {
        let Some(url) = NSURL::URLWithString(&NSString::from_str(pane.url())) else { return false };
        NSWorkspace::sharedWorkspace().openURL(&url)
    }
}

#[cfg(target_os = "macos")]
pub use system::{
    accessibility_trusted, input_monitoring_granted, open_settings, request_input_monitoring, reset,
};
