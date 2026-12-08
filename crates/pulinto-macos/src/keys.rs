//! Key events as the tap sees them, and the modifier flags of `CGEventFlags`.

/// A key event from the tap, in macOS terms; the daemon translates `mac_code`
/// to evdev numbering with `pulinto_input::mac_keymap`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TapKey {
    /// `kVK_*` virtual key code.
    pub mac_code: u16,
    pub pressed: bool,
    pub autorepeat: bool,
    /// `CGEventFlags` of the event.
    pub flags: u64,
}

/// What the tap does with a key event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TapVerdict {
    Pass,
    Swallow,
    /// Swallow it and post a tagged copy: it reaches the program behind the
    /// daemon's own events still on their way.
    Requeue,
}

/// The daemon's own events posted and not yet seen coming through its tap.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InFlight {
    /// When each is posted, oldest first.
    posted_at: std::collections::VecDeque<std::time::Instant>,
}

impl InFlight {
    /// An event not back after this is taken as lost (the tap was off while
    /// it passed): keys are not held behind it for ever, however steadily
    /// others are posted after it.
    pub const LIMIT: std::time::Duration = std::time::Duration::from_secs(1);

    pub fn posted(&mut self, at: std::time::Instant) {
        self.posted_at.push_back(at);
    }

    /// One of them has come through the tap. It is counted against the
    /// newest post, so a lost old one stays on the books and ages out.
    pub fn returned(&mut self) {
        self.posted_at.pop_back();
    }

    pub fn clear(&mut self) {
        self.posted_at.clear();
    }

    /// Some are still on their way at `now`.
    pub fn pending(&mut self, now: std::time::Instant) -> bool {
        while self
            .posted_at
            .front()
            .is_some_and(|&at| now.saturating_duration_since(at) >= Self::LIMIT)
        {
            self.posted_at.pop_front();
        }
        !self.posted_at.is_empty()
    }
}

/// Modifiers for an event the daemon posts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PostMods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub cmd: bool,
}

pub const FLAG_ALPHA_SHIFT: u64 = 0x0001_0000;
pub const FLAG_SHIFT: u64 = 0x0002_0000;
pub const FLAG_CONTROL: u64 = 0x0004_0000;
pub const FLAG_ALTERNATE: u64 = 0x0008_0000;
pub const FLAG_COMMAND: u64 = 0x0010_0000;
pub const FLAG_SECONDARY_FN: u64 = 0x0080_0000;

// Device-dependent bits (`NX_DEVICE*KEYMASK` in IOLLEvent.h): which side is down.
const DEVICE_LEFT_CONTROL: u64 = 0x0000_0001;
const DEVICE_LEFT_SHIFT: u64 = 0x0000_0002;
const DEVICE_RIGHT_SHIFT: u64 = 0x0000_0004;
const DEVICE_LEFT_COMMAND: u64 = 0x0000_0008;
const DEVICE_RIGHT_COMMAND: u64 = 0x0000_0010;
const DEVICE_LEFT_ALTERNATE: u64 = 0x0000_0020;
const DEVICE_RIGHT_ALTERNATE: u64 = 0x0000_0040;
const DEVICE_RIGHT_CONTROL: u64 = 0x0000_2000;
const DEVICE_BITS: u64 = DEVICE_LEFT_CONTROL
    | DEVICE_LEFT_SHIFT
    | DEVICE_RIGHT_SHIFT
    | DEVICE_LEFT_COMMAND
    | DEVICE_RIGHT_COMMAND
    | DEVICE_LEFT_ALTERNATE
    | DEVICE_RIGHT_ALTERNATE
    | DEVICE_RIGHT_CONTROL;

pub const KVK_RETURN: u16 = 0x24;
pub const KVK_TAB: u16 = 0x30;
pub const KVK_SPACE: u16 = 0x31;
pub const KVK_DELETE: u16 = 0x33;
pub const KVK_COMMAND: u16 = 0x37;
pub const KVK_SHIFT: u16 = 0x38;
pub const KVK_OPTION: u16 = 0x3A;
pub const KVK_ANSI_A: u16 = 0x00;
pub const KVK_ANSI_C: u16 = 0x08;
pub const KVK_ANSI_V: u16 = 0x09;

// `CGEventType` values the tap handles.
pub const EVENT_KEY_DOWN: u32 = 10;
pub const EVENT_KEY_UP: u32 = 11;
pub const EVENT_FLAGS_CHANGED: u32 = 12;

impl PostMods {
    /// `CGEventFlags` for these modifiers, nothing else set.
    pub fn flags(self) -> u64 {
        [
            (self.shift, FLAG_SHIFT),
            (self.ctrl, FLAG_CONTROL),
            (self.alt, FLAG_ALTERNATE),
            (self.cmd, FLAG_COMMAND),
        ]
        .into_iter()
        .filter(|(held, _)| *held)
        .fold(0, |flags, (_, bit)| flags | bit)
    }
}

/// For a modifier key's `FlagsChanged` event: whether that key is now down.
/// `None` for a key that is not a modifier. The side-specific bits decide when
/// the event carries them, so releasing one Shift while the other is held reads
/// as a release; caps lock reports its lock state.
pub fn modifier_pressed(mac_code: u16, flags: u64) -> Option<bool> {
    // (generic flag, side bit); 0 = the key has no side bit.
    let (generic, side) = match mac_code {
        0x38 => (FLAG_SHIFT, DEVICE_LEFT_SHIFT),
        0x3C => (FLAG_SHIFT, DEVICE_RIGHT_SHIFT),
        0x3B => (FLAG_CONTROL, DEVICE_LEFT_CONTROL),
        0x3E => (FLAG_CONTROL, DEVICE_RIGHT_CONTROL),
        0x3A => (FLAG_ALTERNATE, DEVICE_LEFT_ALTERNATE),
        0x3D => (FLAG_ALTERNATE, DEVICE_RIGHT_ALTERNATE),
        0x37 => (FLAG_COMMAND, DEVICE_LEFT_COMMAND),
        0x36 => (FLAG_COMMAND, DEVICE_RIGHT_COMMAND),
        0x39 => (FLAG_ALPHA_SHIFT, 0),
        0x3F => (FLAG_SECONDARY_FN, 0),
        _ => return None,
    };
    if side != 0 && flags & DEVICE_BITS != 0 {
        Some(flags & side != 0)
    } else {
        Some(flags & generic != 0)
    }
}

/// The tap's view of a keyboard event, or `None` for an event type it does not
/// pass to the engine (or a `FlagsChanged` from a key that is not a modifier).
pub fn tap_key(event_type: u32, mac_code: u16, autorepeat: bool, flags: u64) -> Option<TapKey> {
    let pressed = match event_type {
        EVENT_KEY_DOWN => true,
        EVENT_KEY_UP => false,
        EVENT_FLAGS_CHANGED => modifier_pressed(mac_code, flags)?,
        _ => return None,
    };
    Some(TapKey { mac_code, pressed, autorepeat, flags })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NON_COALESCED: u64 = 0x100;

    #[test]
    fn a_modifier_reads_down_and_up_from_its_own_side() {
        // Left Shift down, then up.
        assert_eq!(modifier_pressed(0x38, FLAG_SHIFT | DEVICE_LEFT_SHIFT | NON_COALESCED), Some(true));
        assert_eq!(modifier_pressed(0x38, NON_COALESCED), Some(false));
        // Right Shift released while the left one is still held: the generic
        // bit stays set, the right-side bit does not.
        assert_eq!(modifier_pressed(0x3C, FLAG_SHIFT | DEVICE_LEFT_SHIFT), Some(false));
        // Right Option down.
        assert_eq!(modifier_pressed(0x3D, FLAG_ALTERNATE | DEVICE_RIGHT_ALTERNATE), Some(true));
        // Left Command down, right Control down.
        assert_eq!(modifier_pressed(0x37, FLAG_COMMAND | DEVICE_LEFT_COMMAND), Some(true));
        assert_eq!(modifier_pressed(0x3E, FLAG_CONTROL | DEVICE_RIGHT_CONTROL), Some(true));
    }

    #[test]
    fn without_side_bits_the_generic_flag_decides() {
        assert_eq!(modifier_pressed(0x3A, FLAG_ALTERNATE), Some(true));
        assert_eq!(modifier_pressed(0x3A, 0), Some(false));
        assert_eq!(modifier_pressed(0x39, FLAG_ALPHA_SHIFT), Some(true));
        assert_eq!(modifier_pressed(0x3F, FLAG_SECONDARY_FN), Some(true));
    }

    #[test]
    fn a_letter_is_not_a_modifier() {
        assert_eq!(modifier_pressed(0x00, FLAG_SHIFT), None);
    }

    #[test]
    fn events_become_tap_keys() {
        let down = tap_key(EVENT_KEY_DOWN, 0x05, false, 0);
        assert_eq!(down, Some(TapKey { mac_code: 0x05, pressed: true, autorepeat: false, flags: 0 }));
        let repeat = tap_key(EVENT_KEY_DOWN, 0x05, true, 0).unwrap();
        assert!(repeat.pressed && repeat.autorepeat);
        assert!(!tap_key(EVENT_KEY_UP, 0x05, false, 0).unwrap().pressed);
        let option = tap_key(EVENT_FLAGS_CHANGED, 0x3A, false, FLAG_ALTERNATE | DEVICE_LEFT_ALTERNATE);
        assert_eq!(option.map(|key| key.pressed), Some(true));
        assert_eq!(tap_key(EVENT_FLAGS_CHANGED, 0x00, false, 0), None);
        // Mouse down is not a key.
        assert_eq!(tap_key(1, 0, false, 0), None);
    }

    #[test]
    fn post_mods_set_only_their_flags() {
        assert_eq!(PostMods::default().flags(), 0);
        let all = PostMods { shift: true, ctrl: true, alt: true, cmd: true };
        assert_eq!(all.flags(), 0x20000 | 0x40000 | 0x80000 | 0x100000);
        assert_eq!(PostMods { cmd: true, ..PostMods::default() }.flags(), 0x100000);
    }

    #[test]
    fn in_flight_until_every_posted_event_is_back_or_the_limit_passes() {
        let start = std::time::Instant::now();
        let mut flight = InFlight::default();
        assert!(!flight.pending(start));
        flight.posted(start);
        flight.posted(start);
        flight.returned();
        assert!(flight.pending(start));
        flight.returned();
        assert!(!flight.pending(start));
        // A copy of the tap's own seen more often than posted does not go below zero.
        flight.returned();
        flight.posted(start);
        assert!(flight.pending(start + InFlight::LIMIT / 2));
        assert!(!flight.pending(start + InFlight::LIMIT));
        // Lost ones are forgotten, not owed by the next post.
        flight.posted(start + InFlight::LIMIT * 2);
        flight.returned();
        assert!(!flight.pending(start + InFlight::LIMIT * 2));
    }

    #[test]
    fn a_lost_event_is_written_off_while_typing_goes_on() {
        let start = std::time::Instant::now();
        let step = std::time::Duration::from_millis(100);
        let mut flight = InFlight::default();
        // The first one never comes back; the others do, one after another.
        flight.posted(start);
        let mut now = start;
        for _ in 0..8 {
            now += step;
            flight.posted(now);
            flight.returned();
        }
        assert!(flight.pending(now));
        // Typing never stops, yet the first is older than the limit.
        let mut written_off = false;
        for _ in 0..4 {
            now += step;
            flight.posted(now);
            flight.returned();
            written_off |= !flight.pending(now);
        }
        assert!(written_off, "the lost event is still owed");
    }
}
