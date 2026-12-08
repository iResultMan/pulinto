//! Layout control on macOS through Text Input Sources (HIToolbox).
//!
//! Groups are the enabled keyboard input sources that
//! [`mac_input_source_layout`] understands, in the order TIS lists them. Other
//! sources (Japanese, German, …) are left out: the daemon cannot convert
//! between them and the group numbers would only mislead it.
//!
//! Every TIS call must come from the main thread; the daemon runs its event
//! tap and engine there, so it calls this controller only from there.

use std::ffi::c_void;
use std::ptr::NonNull;

use objc2_core_foundation::{
    CFArray, CFBoolean, CFDictionary, CFRetained, CFString, CFType,
};

use crate::{check_input_source_pair, mac_input_source_layout, LayoutController, LayoutError};

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    static kTISPropertyInputSourceID: &'static CFString;
    static kTISPropertyInputSourceCategory: &'static CFString;
    static kTISCategoryKeyboardInputSource: &'static CFString;
    static kTISPropertyInputSourceIsSelectCapable: &'static CFString;

    /// Create rule: the caller owns the returned source.
    fn TISCopyCurrentKeyboardInputSource() -> Option<NonNull<CFType>>;
    /// Create rule: the caller owns the returned array of sources.
    fn TISCreateInputSourceList(
        properties: Option<&CFDictionary>,
        include_all_installed: u8,
    ) -> Option<NonNull<CFArray>>;
    /// Get rule: the returned value is owned by the source.
    fn TISGetInputSourceProperty(source: &CFType, key: &CFString) -> *const c_void;
    fn TISSelectInputSource(source: &CFType) -> i32;
}

/// One enabled keyboard input source the daemon can work with.
struct Source {
    source: CFRetained<CFType>,
    id: String,
    layout: &'static str,
    variant: Option<&'static str>,
}

fn source_id(source: &CFType) -> Option<String> {
    // SAFETY: `source` is a live TISInputSourceRef; the property of this key is
    // a CFString owned by the source, valid while `source` is.
    let value = unsafe { TISGetInputSourceProperty(source, kTISPropertyInputSourceID) };
    let value = unsafe { (value as *const CFString).as_ref() }?;
    Some(value.to_string())
}

/// Enabled, selectable keyboard input sources mapped to a layout, in TIS order.
fn enabled_sources() -> Vec<Source> {
    // SAFETY: the keys are framework constants; the values are CF objects
    // that live for the duration of the call.
    let filter = unsafe {
        CFDictionary::<CFString, CFType>::from_slices(
            &[kTISPropertyInputSourceCategory, kTISPropertyInputSourceIsSelectCapable],
            &[kTISCategoryKeyboardInputSource, CFBoolean::new(true)],
        )
    };
    // SAFETY: a valid filter dictionary; `false` lists only enabled sources.
    let Some(list) = (unsafe { TISCreateInputSourceList(Some(filter.as_opaque()), 0) }) else {
        return Vec::new();
    };
    // SAFETY: the array was returned under the create rule, and holds
    // TISInputSourceRefs, which are CF objects.
    let list: CFRetained<CFArray<CFType>> =
        unsafe { CFRetained::cast_unchecked(CFRetained::<CFArray>::from_raw(list)) };
    let mut sources = Vec::new();
    for index in 0..list.len() {
        let Some(source) = list.get(index) else { continue };
        let Some(id) = source_id(&source) else { continue };
        let Some((layout, variant)) = mac_input_source_layout(&id) else { continue };
        sources.push(Source { source, id, layout, variant });
    }
    sources
}

fn current_source_id() -> Option<String> {
    // SAFETY: the returned source is owned by us under the create rule.
    let source = unsafe { TISCopyCurrentKeyboardInputSource() }?;
    let source = unsafe { CFRetained::from_raw(source) };
    source_id(&source)
}

/// [`LayoutController`] over macOS Text Input Sources. Call only from the main thread.
#[derive(Debug, Default, Clone, Copy)]
pub struct MacLayoutController;

impl MacLayoutController {
    pub fn new() -> Self {
        Self
    }

    /// `Err` with a message naming the missing side when Russian or English
    /// has no enabled input source; the menu shows it and corrections stay off.
    pub fn check_pair(&self) -> Result<(), LayoutError> {
        check_input_source_pair(&self.layout_ids())
    }

    /// TIS id of the input source in effect now (`com.apple.keylayout.Russian`).
    pub fn current_source_id(&self) -> Option<String> {
        current_source_id()
    }
}

impl LayoutController for MacLayoutController {
    fn name(&self) -> &'static str {
        "macos-tis"
    }

    fn get_current_group(&self) -> Result<u8, LayoutError> {
        let current = current_source_id()
            .ok_or_else(|| LayoutError::InputSource("no current keyboard input source".into()))?;
        let index = enabled_sources()
            .iter()
            .position(|source| source.id == current)
            .ok_or_else(|| {
                LayoutError::InputSource(format!("current input source {current} is neither Russian nor English"))
            })?;
        u8::try_from(index).map_err(|_| LayoutError::InputSource("too many input sources".into()))
    }

    /// Selects the source. The selection takes effect synchronously in TIS,
    /// which [`LayoutController::confirmed_group`] reads back.
    fn set_group(&self, group: u8) -> Result<(), LayoutError> {
        let sources = enabled_sources();
        let source = sources
            .get(usize::from(group))
            .ok_or_else(|| LayoutError::InputSource(format!("no input source in group {group}")))?;
        // SAFETY: a live TISInputSourceRef from the list above.
        let status = unsafe { TISSelectInputSource(&source.source) };
        if status != 0 {
            return Err(LayoutError::InputSource(format!(
                "TISSelectInputSource({}) failed with OSStatus {status}",
                source.id
            )));
        }
        Ok(())
    }

    fn layout_ids(&self) -> Vec<String> {
        enabled_sources().into_iter().map(|source| source.layout.to_string()).collect()
    }

    fn layout_variants(&self) -> Vec<String> {
        enabled_sources()
            .into_iter()
            .map(|source| source.variant.unwrap_or_default().to_string())
            .collect()
    }

    fn confirmed_group(&self) -> Option<u8> {
        self.get_current_group().ok()
    }
}
