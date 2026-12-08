//! Platform-neutral key numbering.
//!
//! Every key code in neutral code is an evdev (Linux input-event) code, `u16`.
//! Other platforms translate their own codes into this numbering at the
//! boundary — see `mac_keymap` for macOS.

pub const KEY_ESC: u16 = 1;
pub const KEY_MINUS: u16 = 12;
pub const KEY_BACKSPACE: u16 = 14;
pub const KEY_TAB: u16 = 15;
pub const KEY_ENTER: u16 = 28;
pub const KEY_LEFTCTRL: u16 = 29;
pub const KEY_LEFTSHIFT: u16 = 42;
pub const KEY_RIGHTSHIFT: u16 = 54;
pub const KEY_LEFTALT: u16 = 56;
pub const KEY_SPACE: u16 = 57;
pub const KEY_CAPSLOCK: u16 = 58;
pub const KEY_102ND: u16 = 86;
pub const KEY_KPENTER: u16 = 96;
pub const KEY_RIGHTCTRL: u16 = 97;
pub const KEY_RIGHTALT: u16 = 100;
pub const KEY_LEFT: u16 = 105;
pub const KEY_RIGHT: u16 = 106;
pub const KEY_LEFTMETA: u16 = 125;
pub const KEY_RIGHTMETA: u16 = 126;

/// USB/Bluetooth vendor id of Apple. A real Apple keyboard may carry any name —
/// this machine's reports itself as "System Administrator's Keyboard" — but its
/// vendor id is always this one.
pub const APPLE_VENDOR_ID: u16 = 0x05ac;

/// Evdev code of each position in the 47-key alphanumeric block.
pub const POSITION_TO_EVDEV_KEYCODE: [u16; 47] = [
    41, // 0: `
    2, 3, 4, 5, 6, 7, 8, 9, 10, 11, // 1..10: 1..0
    12, // 11: -
    13, // 12: =
    16, 17, 18, 19, 20, 21, 22, 23, 24, 25, // 13..22: q..p
    26, // 23: [
    27, // 24: ]
    43, // 25: \
    30, 31, 32, 33, 34, 35, 36, 37, 38, // 26..34: a..l
    39, // 35: ;
    40, // 36: '
    44, 45, 46, 47, 48, 49, 50, // 37..43: z..m
    51, // 44: ,
    52, // 45: .
    53, // 46: /
];

/// Position of a physical key in the 47-key alphanumeric block, or `None` for
/// keys outside it. Inverse of `POSITION_TO_EVDEV_KEYCODE`.
pub fn position_of_keycode(keycode: u16) -> Option<usize> {
    POSITION_TO_EVDEV_KEYCODE
        .iter()
        .position(|code| *code == keycode)
}

/// The three independent delays.
///
/// A single delay defaulting to zero is a common design and is known for
/// mangling text; keyd documents its own delay as being there "to avoid
/// overflowing the input buffer on some systems". Both point the same way:
/// without pauses, applications drop characters.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// Between press and release of one key, and between consecutive keys.
    pub key_hold_ms: u64,
    /// After the last Backspace, before anything else.
    pub post_backspace_ms: u64,
    /// After switching the layout, before replaying keys. The layout change
    /// travels over the X11 socket while our keys go through a kernel device —
    /// independent channels, so this is a margin, not a handshake.
    pub switch_delay_ms: u64,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            key_hold_ms: 8,
            post_backspace_ms: 10,
            switch_delay_ms: 50,
        }
    }
}
