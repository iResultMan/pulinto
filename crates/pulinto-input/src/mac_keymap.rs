//! macOS virtual key codes (`kVK_*` from Carbon `Events.h`) to evdev codes and back.
//!
//! Neutral code speaks evdev numbering only; the macOS event tap translates at
//! the boundary with these two functions.

/// `(kVK_*, evdev)` pairs. Each side appears once, so both lookups are exact inverses.
const PAIRS: &[(u16, u16)] = &[
    // Letters (kVK_ANSI_*).
    (0x00, 30), // A
    (0x0B, 48), // B
    (0x08, 46), // C
    (0x02, 32), // D
    (0x0E, 18), // E
    (0x03, 33), // F
    (0x05, 34), // G
    (0x04, 35), // H
    (0x22, 23), // I
    (0x26, 36), // J
    (0x28, 37), // K
    (0x25, 38), // L
    (0x2E, 50), // M
    (0x2D, 49), // N
    (0x1F, 24), // O
    (0x23, 25), // P
    (0x0C, 16), // Q
    (0x0F, 19), // R
    (0x01, 31), // S
    (0x11, 20), // T
    (0x20, 22), // U
    (0x09, 47), // V
    (0x0D, 17), // W
    (0x07, 45), // X
    (0x10, 21), // Y
    (0x06, 44), // Z
    // Digits.
    (0x12, 2),  // 1
    (0x13, 3),  // 2
    (0x14, 4),  // 3
    (0x15, 5),  // 4
    (0x17, 6),  // 5
    (0x16, 7),  // 6
    (0x1A, 8),  // 7
    (0x1C, 9),  // 8
    (0x19, 10), // 9
    (0x1D, 11), // 0
    // Punctuation of the 47-key block.
    (0x32, 41), // Grave
    (0x1B, 12), // Minus
    (0x18, 13), // Equal
    (0x21, 26), // LeftBracket
    (0x1E, 27), // RightBracket
    (0x2A, 43), // Backslash
    (0x29, 39), // Semicolon
    (0x27, 40), // Quote
    (0x2B, 51), // Comma
    (0x2F, 52), // Period
    (0x2C, 53), // Slash
    // ISO key next to the left Shift.
    (0x0A, 86), // kVK_ISO_Section -> KEY_102ND
    // Modifiers.
    (0x38, 42),  // Shift -> KEY_LEFTSHIFT
    (0x3C, 54),  // RightShift -> KEY_RIGHTSHIFT
    (0x3B, 29),  // Control -> KEY_LEFTCTRL
    (0x3E, 97),  // RightControl -> KEY_RIGHTCTRL
    (0x3A, 56),  // Option -> KEY_LEFTALT
    (0x3D, 100), // RightOption -> KEY_RIGHTALT
    (0x37, 125), // Command -> KEY_LEFTMETA
    (0x36, 126), // RightCommand -> KEY_RIGHTMETA
    (0x39, 58),  // CapsLock -> KEY_CAPSLOCK
    // Editing.
    (0x24, 28),  // Return -> KEY_ENTER
    (0x4C, 96),  // ANSI_KeypadEnter -> KEY_KPENTER
    (0x30, 15),  // Tab -> KEY_TAB
    (0x31, 57),  // Space -> KEY_SPACE
    (0x33, 14),  // Delete -> KEY_BACKSPACE
    (0x75, 111), // ForwardDelete -> KEY_DELETE
    (0x35, 1),   // Escape -> KEY_ESC
    // Navigation.
    (0x7B, 105), // LeftArrow -> KEY_LEFT
    (0x7C, 106), // RightArrow -> KEY_RIGHT
    (0x7E, 103), // UpArrow -> KEY_UP
    (0x7D, 108), // DownArrow -> KEY_DOWN
    (0x73, 102), // Home -> KEY_HOME
    (0x77, 107), // End -> KEY_END
    (0x74, 104), // PageUp -> KEY_PAGEUP
    (0x79, 109), // PageDown -> KEY_PAGEDOWN
    // Function keys.
    (0x7A, 59), // F1
    (0x78, 60), // F2
    (0x63, 61), // F3
    (0x76, 62), // F4
    (0x60, 63), // F5
    (0x61, 64), // F6
    (0x62, 65), // F7
    (0x64, 66), // F8
    (0x65, 67), // F9
    (0x6D, 68), // F10
    (0x67, 87), // F11
    (0x6F, 88), // F12
];

/// Evdev code of a macOS virtual key, or `None` for keys PuLinTo does not handle.
pub fn evdev_from_mac(vk: u16) -> Option<u16> {
    PAIRS
        .iter()
        .find(|(mac, _)| *mac == vk)
        .map(|(_, code)| *code)
}

/// macOS virtual key of an evdev code, or `None` for keys macOS has no code for here.
pub fn mac_from_evdev(code: u16) -> Option<u16> {
    PAIRS
        .iter()
        .find(|(_, evdev)| *evdev == code)
        .map(|(mac, _)| *mac)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::{position_of_keycode, POSITION_TO_EVDEV_KEYCODE};

    #[test]
    fn every_block_position_survives_the_round_trip() {
        for (position, &code) in POSITION_TO_EVDEV_KEYCODE.iter().enumerate() {
            let vk = mac_from_evdev(code)
                .unwrap_or_else(|| panic!("position {position} (evdev {code}) has no macOS key"));
            assert_eq!(evdev_from_mac(vk), Some(code), "position {position}");
            assert_eq!(
                position_of_keycode(evdev_from_mac(vk).unwrap()),
                Some(position)
            );
        }
    }

    #[test]
    fn letters_and_digits_follow_the_carbon_table() {
        // Values from Carbon HIToolbox/Events.h, evdev values from input-event-codes.h.
        let pairs = [
            (0x00, 30), // kVK_ANSI_A -> KEY_A
            (0x01, 31), // S
            (0x0C, 16), // Q
            (0x10, 21), // Y
            (0x06, 44), // Z
            (0x2E, 50), // M
            (0x12, 2),  // kVK_ANSI_1 -> KEY_1
            (0x17, 6),  // kVK_ANSI_5 -> KEY_5
            (0x16, 7),  // kVK_ANSI_6 -> KEY_6
            (0x1D, 11), // kVK_ANSI_0 -> KEY_0
            (0x32, 41), // kVK_ANSI_Grave -> KEY_GRAVE
            (0x2A, 43), // kVK_ANSI_Backslash -> KEY_BACKSLASH
            (0x2F, 52), // kVK_ANSI_Period -> KEY_DOT
            (0x0A, 86), // kVK_ISO_Section -> KEY_102ND
        ];
        for (vk, code) in pairs {
            assert_eq!(evdev_from_mac(vk), Some(code), "vk {vk:#x}");
            assert_eq!(mac_from_evdev(code), Some(vk), "evdev {code}");
        }
    }

    #[test]
    fn modifiers_map_option_to_alt_and_command_to_meta() {
        let pairs = [
            (0x38, 42),  // kVK_Shift -> KEY_LEFTSHIFT
            (0x3C, 54),  // kVK_RightShift -> KEY_RIGHTSHIFT
            (0x3B, 29),  // kVK_Control -> KEY_LEFTCTRL
            (0x3E, 97),  // kVK_RightControl -> KEY_RIGHTCTRL
            (0x3A, 56),  // kVK_Option -> KEY_LEFTALT
            (0x3D, 100), // kVK_RightOption -> KEY_RIGHTALT
            (0x37, 125), // kVK_Command -> KEY_LEFTMETA
            (0x36, 126), // kVK_RightCommand -> KEY_RIGHTMETA
            (0x39, 58),  // kVK_CapsLock -> KEY_CAPSLOCK
        ];
        for (vk, code) in pairs {
            assert_eq!(evdev_from_mac(vk), Some(code), "vk {vk:#x}");
            assert_eq!(mac_from_evdev(code), Some(vk), "evdev {code}");
        }
    }

    #[test]
    fn editing_navigation_and_function_keys_are_mapped() {
        let pairs = [
            (0x24, 28),  // kVK_Return -> KEY_ENTER
            (0x4C, 96),  // kVK_ANSI_KeypadEnter -> KEY_KPENTER
            (0x30, 15),  // kVK_Tab -> KEY_TAB
            (0x31, 57),  // kVK_Space -> KEY_SPACE
            (0x33, 14),  // kVK_Delete -> KEY_BACKSPACE
            (0x75, 111), // kVK_ForwardDelete -> KEY_DELETE
            (0x35, 1),   // kVK_Escape -> KEY_ESC
            (0x7B, 105), // kVK_LeftArrow -> KEY_LEFT
            (0x7C, 106), // kVK_RightArrow -> KEY_RIGHT
            (0x7D, 108), // kVK_DownArrow -> KEY_DOWN
            (0x7E, 103), // kVK_UpArrow -> KEY_UP
            (0x73, 102), // kVK_Home -> KEY_HOME
            (0x77, 107), // kVK_End -> KEY_END
            (0x74, 104), // kVK_PageUp -> KEY_PAGEUP
            (0x79, 109), // kVK_PageDown -> KEY_PAGEDOWN
            (0x7A, 59),  // kVK_F1 -> KEY_F1
            (0x63, 61),  // kVK_F3 -> KEY_F3
            (0x6D, 68),  // kVK_F10 -> KEY_F10
            (0x67, 87),  // kVK_F11 -> KEY_F11
            (0x6F, 88),  // kVK_F12 -> KEY_F12
        ];
        for (vk, code) in pairs {
            assert_eq!(evdev_from_mac(vk), Some(code), "vk {vk:#x}");
            assert_eq!(mac_from_evdev(code), Some(vk), "evdev {code}");
        }
    }

    #[test]
    fn unknown_codes_map_to_nothing() {
        assert_eq!(evdev_from_mac(0x3F), None); // kVK_Function
        assert_eq!(mac_from_evdev(119), None); // KEY_PAUSE
    }
}
