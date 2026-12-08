//! Timing of the clipboard fallback for the selection, kept apart from AppKit.

use std::time::Duration;

/// How long ⌘C gets to put the selection on the clipboard.
pub const COPY_WAIT: Duration = Duration::from_millis(300);
/// How often the clipboard is checked while waiting for ⌘C.
pub const COPY_POLL: Duration = Duration::from_millis(10);
/// How long the target gets to read the clipboard after ⌘V before it is restored.
pub const PASTE_SETTLE: Duration = Duration::from_millis(250);
/// Accessibility messaging timeout, seconds: a hung program must not hold the
/// tap callback (two AX calls per path, so at most twice this).
pub const AX_TIMEOUT_SECONDS: f32 = 0.15;

// Two AX requests per path must stay far below the ~1 s tap timeout.
const _: () = assert!(AX_TIMEOUT_SECONDS * 2.0 <= 0.4);

/// What to do on a check of the clipboard after ⌘C.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyPoll {
    /// The clipboard changed: read it, then restore.
    Ready,
    /// Not yet: check again after [`COPY_POLL`].
    Wait,
    /// Nothing came: no selection; the clipboard is untouched.
    Nothing,
}

pub fn copy_poll(changed: bool, elapsed: Duration) -> CopyPoll {
    if changed {
        CopyPoll::Ready
    } else if elapsed > COPY_WAIT {
        CopyPoll::Nothing
    } else {
        CopyPoll::Wait
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_read_even_at_the_deadline() {
        assert_eq!(copy_poll(true, Duration::ZERO), CopyPoll::Ready);
        assert_eq!(copy_poll(true, COPY_WAIT * 2), CopyPoll::Ready);
    }

    #[test]
    fn no_change_waits_until_the_deadline_then_gives_up() {
        assert_eq!(copy_poll(false, Duration::from_millis(50)), CopyPoll::Wait);
        assert_eq!(copy_poll(false, COPY_WAIT), CopyPoll::Wait);
        assert_eq!(copy_poll(false, COPY_WAIT + Duration::from_millis(1)), CopyPoll::Nothing);
    }
}
