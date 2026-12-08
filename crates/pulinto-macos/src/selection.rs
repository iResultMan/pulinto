//! The selected text of the focused element: Accessibility first, and ⌘C/⌘V
//! with the clipboard put back where a program does not expose it.
//!
//! Both operations are asynchronous. The tap callback that starts them must
//! return before the ⌘C/⌘V it posted can pass the session tap and reach the
//! program, so the clipboard part runs on main run-loop timers, and the result
//! arrives through `done`, always on a later pass of the main run loop, never
//! inside the call. Inside the call only AX runs, bounded by
//! [`AX_TIMEOUT_SECONDS`] per request.

use std::cell::Cell;
use std::ptr::{self, NonNull};
use std::time::Instant;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSPasteboard, NSPasteboardItem, NSPasteboardType, NSPasteboardTypeString, NSPasteboardWriting};
use objc2_application_services::{AXError, AXUIElement};
use objc2_core_foundation::{CFRetained, CFString, CFType};
use objc2_foundation::{NSArray, NSData, NSString};

use crate::clip::{copy_poll, CopyPoll, AX_TIMEOUT_SECONDS, COPY_POLL, PASTE_SETTLE};
use crate::keys::{PostMods, KVK_ANSI_C, KVK_ANSI_V};
use crate::post::MacPoster;
use crate::runloop::run_later;

thread_local! {
    /// A clipboard round trip is in flight; a second one would save the first
    /// one's temporary contents as the user's clipboard.
    static CLIPBOARD_BUSY: Cell<bool> = const { Cell::new(false) };
}

fn attribute(element: &AXUIElement, name: &'static str) -> Option<CFRetained<CFType>> {
    let mut value: *const CFType = ptr::null();
    // SAFETY: `value` is a valid out pointer; on success it holds a +1 reference.
    let error = unsafe { element.copy_attribute_value(&CFString::from_static_str(name), NonNull::from(&mut value)) };
    if error != AXError::Success {
        return None;
    }
    let value = NonNull::new(value.cast_mut())?;
    // SAFETY: the copy rule gave us ownership of the value.
    Some(unsafe { CFRetained::from_raw(value) })
}

fn focused_element() -> Option<CFRetained<AXUIElement>> {
    // SAFETY: no preconditions.
    let system = unsafe { AXUIElement::new_system_wide() };
    // Set on the system-wide element, the timeout applies to every request
    // through it; set again on the focused element for the requests to it.
    // SAFETY: plain setters on live elements.
    unsafe { system.set_messaging_timeout(AX_TIMEOUT_SECONDS) };
    let element = attribute(&system, "AXFocusedUIElement")?.downcast::<AXUIElement>().ok()?;
    unsafe { element.set_messaging_timeout(AX_TIMEOUT_SECONDS) };
    Some(element)
}

/// Selected text through Accessibility; `None` when the program does not tell.
/// Blocks at most twice [`AX_TIMEOUT_SECONDS`].
pub fn read_with_accessibility() -> Option<String> {
    let element = focused_element()?;
    let text = attribute(&element, "AXSelectedText")?.downcast::<CFString>().ok()?.to_string();
    (!text.is_empty()).then_some(text)
}

/// Replace the selection through Accessibility; false when the program refuses.
/// Blocks at most twice [`AX_TIMEOUT_SECONDS`].
pub fn replace_with_accessibility(text: &str) -> bool {
    let Some(element) = focused_element() else { return false };
    let value = CFString::from_str(text);
    // SAFETY: a CFString value for a string attribute.
    let error = unsafe { element.set_attribute_value(&CFString::from_static_str("AXSelectedText"), &value) };
    error == AXError::Success
}

/// Everything on the clipboard, every item with every type, to put back later.
struct SavedClipboard(Vec<Vec<(Retained<NSPasteboardType>, Retained<NSData>)>>);

impl SavedClipboard {
    fn take(board: &NSPasteboard) -> Self {
        let items = board.pasteboardItems().map(|items| items.to_vec()).unwrap_or_default();
        Self(
            items
                .iter()
                .map(|item| {
                    item.types()
                        .to_vec()
                        .into_iter()
                        .filter_map(|kind| item.dataForType(&kind).map(|data| (kind, data)))
                        .collect()
                })
                .collect(),
        )
    }

    fn restore(self, board: &NSPasteboard) {
        board.clearContents();
        if self.0.is_empty() {
            return;
        }
        let items: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = self
            .0
            .into_iter()
            .map(|entries| {
                let item = NSPasteboardItem::new();
                for (kind, data) in entries {
                    item.setData_forType(&data, &kind);
                }
                ProtocolObject::from_retained(item)
            })
            .collect();
        if !board.writeObjects(&NSArray::from_retained_slice(&items)) {
            eprintln!("Could not put the clipboard back");
        }
    }
}

/// Selection access with the method names of the engine's `MacSelection`,
/// asynchronous (see the module notes). Use from the main thread.
#[derive(Clone)]
pub struct MacSelectionAccess {
    poster: MacPoster,
}

impl MacSelectionAccess {
    pub fn new(poster: MacPoster) -> Self {
        Self { poster }
    }

    /// Read the selected text; `done` gets `None` when nothing is selected or it
    /// cannot be read. The clipboard is left as it was.
    pub fn read(&self, done: impl FnOnce(Option<String>) + 'static) {
        if let Some(text) = read_with_accessibility() {
            run_later(std::time::Duration::ZERO, move || done(Some(text)));
            return;
        }
        if CLIPBOARD_BUSY.with(|busy| busy.replace(true)) {
            run_later(std::time::Duration::ZERO, move || done(None));
            return;
        }
        let board = NSPasteboard::generalPasteboard();
        let saved = SavedClipboard::take(&board);
        let before = board.changeCount();
        self.poster.post_chord(PostMods { cmd: true, ..PostMods::default() }, KVK_ANSI_C);
        wait_for_copy(before, Instant::now(), saved, Box::new(done));
    }

    /// Replace the selection with `text`; `done` gets whether it was handed to
    /// the program. The clipboard is put back once the program had time to paste.
    pub fn replace(&self, text: &str, done: impl FnOnce(bool) + 'static) {
        if replace_with_accessibility(text) {
            run_later(std::time::Duration::ZERO, move || done(true));
            return;
        }
        if CLIPBOARD_BUSY.with(|busy| busy.replace(true)) {
            run_later(std::time::Duration::ZERO, move || done(false));
            return;
        }
        let board = NSPasteboard::generalPasteboard();
        let saved = SavedClipboard::take(&board);
        board.clearContents();
        // SAFETY: a framework constant.
        if !board.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString }) {
            saved.restore(&board);
            CLIPBOARD_BUSY.with(|busy| busy.set(false));
            run_later(std::time::Duration::ZERO, move || done(false));
            return;
        }
        // Posted now, delivered once the tap callback returns.
        self.poster.post_chord(PostMods { cmd: true, ..PostMods::default() }, KVK_ANSI_V);
        run_later(PASTE_SETTLE, move || {
            saved.restore(&NSPasteboard::generalPasteboard());
            CLIPBOARD_BUSY.with(|busy| busy.set(false));
            done(true);
        });
    }
}

/// Check the clipboard on the run loop until ⌘C has landed or the wait is over.
fn wait_for_copy(
    before: isize,
    started: Instant,
    saved: SavedClipboard,
    done: Box<dyn FnOnce(Option<String>)>,
) {
    run_later(COPY_POLL, move || {
        let board = NSPasteboard::generalPasteboard();
        match copy_poll(board.changeCount() != before, started.elapsed()) {
            CopyPoll::Wait => wait_for_copy(before, started, saved, done),
            CopyPoll::Nothing => {
                // Nothing was copied: nothing selected, the clipboard untouched.
                CLIPBOARD_BUSY.with(|busy| busy.set(false));
                done(None);
            }
            CopyPoll::Ready => {
                // SAFETY: a framework constant.
                let text = board.stringForType(unsafe { NSPasteboardTypeString }).map(|text| text.to_string());
                saved.restore(&board);
                CLIPBOARD_BUSY.with(|busy| busy.set(false));
                done(text.filter(|text| !text.is_empty()));
            }
        }
    });
}
