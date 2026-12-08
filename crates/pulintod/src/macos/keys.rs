//! Keys from the event tap, translated for the engine.
//!
//! The tap reports `kVK_*` codes; the engine counts in evdev numbers. On an
//! Apple ISO keyboard macOS swaps two codes against the physical keys: the key
//! left of `1` comes as `kVK_ISO_Section` (0x0A) and the key next to the left
//! Shift as `kVK_ANSI_Grave` (0x32). They are swapped back before the table,
//! so the engine sees the key where it is (`ё` stays left of `1`).

use pulinto_input::mac_keymap::evdev_from_mac;

use crate::mac_engine::{KeyIn, Mods};

/// `kVK_ANSI_Grave`.
pub const KVK_ANSI_GRAVE: u16 = 0x32;
/// `kVK_ISO_Section`.
pub const KVK_ISO_SECTION: u16 = 0x0A;

/// The code of the key where it physically is: on an ISO keyboard the two
/// swapped codes are put back, every other code is left alone.
pub fn physical_mac_code(mac_code: u16, iso: bool) -> u16 {
    match mac_code {
        KVK_ANSI_GRAVE if iso => KVK_ISO_SECTION,
        KVK_ISO_SECTION if iso => KVK_ANSI_GRAVE,
        other => other,
    }
}

/// The engine's view of a tap key; `None` for a key the engine has no number
/// for (Fn, media keys), which then passes untouched.
pub fn key_in(
    mac_code: u16,
    pressed: bool,
    autorepeat: bool,
    mods: Mods,
    iso: bool,
) -> Option<KeyIn> {
    let code = evdev_from_mac(physical_mac_code(mac_code, iso))?;
    Some(KeyIn {
        code,
        pressed,
        autorepeat,
        mods,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY_GRAVE: u16 = 41;
    const KEY_102ND: u16 = 86;

    #[test]
    fn an_iso_keyboard_gets_its_two_swapped_keys_back() {
        let mods = Mods::default();
        // Key left of 1 on an ISO Mac comes as 0x0A: it is the grave key.
        assert_eq!(
            key_in(0x0A, true, false, mods, true).map(|k| k.code),
            Some(KEY_GRAVE)
        );
        assert_eq!(
            key_in(0x32, true, false, mods, true).map(|k| k.code),
            Some(KEY_102ND)
        );
        // An ANSI keyboard reports them where they are.
        assert_eq!(
            key_in(0x32, true, false, mods, false).map(|k| k.code),
            Some(KEY_GRAVE)
        );
        assert_eq!(
            key_in(0x0A, true, false, mods, false).map(|k| k.code),
            Some(KEY_102ND)
        );
    }

    #[test]
    fn other_keys_are_not_swapped_and_unknown_keys_pass() {
        let mods = Mods {
            shift: true,
            ..Mods::default()
        };
        // kVK_ANSI_A is evdev KEY_A on both kinds of keyboard; flags go along.
        for iso in [false, true] {
            let key = key_in(0x00, false, true, mods, iso).unwrap();
            assert_eq!(
                (key.code, key.pressed, key.autorepeat, key.mods),
                (30, false, true, mods)
            );
        }
        // kVK_Function has no evdev number.
        assert_eq!(key_in(0x3F, true, false, Mods::default(), false), None);
    }
}
