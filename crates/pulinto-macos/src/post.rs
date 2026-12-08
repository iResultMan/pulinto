//! Synthetic input: the daemon's replacement text and keys, posted at the HID
//! level and tagged with [`EVENT_TAG`] so its own tap lets them through.

use std::cell::RefCell;
use std::time::Instant;

use objc2_core_foundation::CFRetained;
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation, CGEventType,
};
use pulinto_input::mac_keymap::mac_from_evdev;
use pulinto_layout::mac::MacLayoutController;
use pulinto_layout::LayoutController;

use crate::keys::{InFlight, PostMods, FLAG_ALTERNATE, FLAG_COMMAND, FLAG_CONTROL, FLAG_SHIFT, KVK_DELETE};
use crate::text::{utf16_chunks, UNICODE_CHUNK};
use crate::EVENT_TAG;

thread_local! {
    /// The tagged events this thread posted that the tap has not seen yet.
    /// The tap and every poster of the daemon run on the main thread.
    static IN_FLIGHT: RefCell<InFlight> = RefCell::new(InFlight::default());
}

/// Post `event` (already tagged) at the HID level and count it in flight.
fn post_tagged(event: &CGEvent) {
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(event));
    IN_FLIGHT.with(|flight| flight.borrow_mut().posted(Instant::now()));
}

/// The daemon's own events have not all come through its tap yet: a key let
/// through now would reach the program before them.
pub fn in_flight() -> bool {
    IN_FLIGHT.with(|flight| flight.borrow_mut().pending(Instant::now()))
}

/// The tap saw one of the daemon's own events.
pub(crate) fn note_returned() {
    IN_FLIGHT.with(|flight| flight.borrow_mut().returned());
}

/// The tap was off: what passed meanwhile will never be seen.
pub(crate) fn forget_in_flight() {
    IN_FLIGHT.with(|flight| flight.borrow_mut().clear());
}

/// Post a tagged copy of `event`, a key the tap swallows: it lands behind the
/// daemon's events still on their way, with its own flags and characters.
pub(crate) fn repost(event: &CGEvent) {
    let Some(copy) = CGEvent::new_copy(Some(event)) else {
        eprintln!("Could not copy a key event; it is lost");
        return;
    };
    CGEvent::set_integer_value_field(Some(&copy), CGEventField::EventSourceUserData, EVENT_TAG);
    post_tagged(&copy);
}

/// Generic flag and left-side device bit of a modifier key, `None` for other keys.
fn modifier_flags(mac_code: u16) -> Option<u64> {
    match mac_code {
        0x38 => Some(FLAG_SHIFT | 0x02),
        0x3C => Some(FLAG_SHIFT | 0x04),
        0x3B => Some(FLAG_CONTROL | 0x01),
        0x3E => Some(FLAG_CONTROL | 0x2000),
        0x3A => Some(FLAG_ALTERNATE | 0x20),
        0x3D => Some(FLAG_ALTERNATE | 0x40),
        0x37 => Some(FLAG_COMMAND | 0x08),
        0x36 => Some(FLAG_COMMAND | 0x10),
        _ => None,
    }
}

/// Post one key event at the HID level. `tag` marks it as the daemon's own.
/// A modifier key goes out as `FlagsChanged`, as a real keyboard sends it, with
/// its own flag added while it is down.
pub fn post_key_event(source: Option<&CGEventSource>, mac_code: u16, pressed: bool, flags: u64, tag: bool) {
    let Some(event) = CGEvent::new_keyboard_event(source, mac_code, pressed) else {
        eprintln!("Could not create a key event for key {mac_code:#x}");
        return;
    };
    let mut flags = flags;
    if let Some(own) = modifier_flags(mac_code) {
        CGEvent::set_type(Some(&event), CGEventType::FlagsChanged);
        if pressed {
            flags |= own;
        }
    }
    CGEvent::set_flags(Some(&event), CGEventFlags(flags));
    if tag {
        CGEvent::set_integer_value_field(Some(&event), CGEventField::EventSourceUserData, EVENT_TAG);
        post_tagged(&event);
    } else {
        CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
    }
}

/// Press and release `mac_code` with `mods` held, the modifier keys included.
pub fn post_chord(source: Option<&CGEventSource>, mods: PostMods, mac_code: u16, tag: bool) {
    let held: Vec<u16> = [(mods.cmd, 0x37), (mods.ctrl, 0x3B), (mods.alt, 0x3A), (mods.shift, 0x38)]
        .into_iter()
        .filter_map(|(on, code)| on.then_some(code))
        .collect();
    let flags = mods.flags();
    for &code in &held {
        post_key_event(source, code, true, flags, tag);
    }
    post_key_event(source, mac_code, true, flags, tag);
    post_key_event(source, mac_code, false, flags, tag);
    for &code in held.iter().rev() {
        post_key_event(source, code, false, 0, tag);
    }
}

/// What the engine does to the world, in macOS terms; the method names and
/// meaning follow the engine's `MacOutput`. Use from the main thread.
#[derive(Clone)]
pub struct MacPoster {
    source: CFRetained<CGEventSource>,
    layouts: MacLayoutController,
}

impl MacPoster {
    /// `None` when the system refuses an event source.
    pub fn new() -> Option<Self> {
        let source = CGEventSource::new(CGEventSourceStateID::CombinedSessionState)?;
        CGEventSource::set_user_data(Some(&source), EVENT_TAG);
        Some(Self { source, layouts: MacLayoutController::new() })
    }

    /// Backspace `erase` times, then `text` as Unicode, independent of the layout.
    pub fn erase_and_type(&self, erase: usize, text: &str) {
        for _ in 0..erase {
            post_key_event(Some(&self.source), KVK_DELETE, true, 0, true);
            post_key_event(Some(&self.source), KVK_DELETE, false, 0, true);
        }
        for chunk in utf16_chunks(text, UNICODE_CHUNK) {
            for pressed in [true, false] {
                let Some(event) = CGEvent::new_keyboard_event(Some(&self.source), 0, pressed) else {
                    eprintln!("Could not create a Unicode key event");
                    return;
                };
                // SAFETY: `chunk` outlives the call; its length is ≤ 20 units.
                unsafe { CGEvent::keyboard_set_unicode_string(Some(&event), chunk.len() as _, chunk.as_ptr()) };
                CGEvent::set_flags(Some(&event), CGEventFlags(0));
                CGEvent::set_integer_value_field(Some(&event), CGEventField::EventSourceUserData, EVENT_TAG);
                post_tagged(&event);
            }
        }
    }

    /// Post one key transition by evdev code, e.g. a held delimiter.
    pub fn post_key(&self, code: u16, mods: PostMods, pressed: bool) {
        let Some(mac_code) = mac_from_evdev(code) else {
            eprintln!("No macOS key for evdev code {code}; not posted");
            return;
        };
        post_key_event(Some(&self.source), mac_code, pressed, mods.flags(), true);
    }

    /// Press and release `mac_code` with `mods` held (⌘C, ⌘V for the selection).
    pub fn post_chord(&self, mods: PostMods, mac_code: u16) {
        post_chord(Some(&self.source), mods, mac_code, true);
    }

    /// Select the input source of `layout_id`; true when TIS reads it back.
    pub fn select_layout(&self, layout_id: &str) -> bool {
        let Some(group) = self.layouts.group_of(layout_id) else { return false };
        if let Err(error) = self.layouts.set_group(group) {
            eprintln!("Could not select the {layout_id} input source: {error}");
            return false;
        }
        self.layouts.confirmed_group() == Some(group)
    }

    /// Layout id of the current input source, empty when it is not ru or us.
    pub fn current_layout(&self) -> String {
        self.layouts.current_layout_id().unwrap_or_default()
    }
}
