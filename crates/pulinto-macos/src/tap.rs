//! The active event tap: every key and mouse-down event of the session passes
//! through the engine on the main run loop before any window sees it.

use std::ffi::c_void;
use std::fmt;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::{self, NonNull};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use objc2_core_foundation::{
    kCFRunLoopCommonModes, CFMachPort, CFRetained, CFRunLoop, CFRunLoopActivity, CFRunLoopObserver,
    CFRunLoopObserverContext, CFRunLoopSource,
};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventMask, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement,
    CGEventTapProxy, CGEventType,
};

use crate::keys::{tap_key, TapKey, TapVerdict};
use crate::post::{forget_in_flight, note_returned, repost};
use crate::EVENT_TAG;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TapError {
    /// `CGEventTapCreate` refused: the process lacks Accessibility or Input
    /// Monitoring permission.
    NotPermitted,
    /// The tap's run loop source could not be created.
    RunLoopSource,
}

impl fmt::Display for TapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TapError::NotPermitted => {
                f.write_str("cannot create the event tap: Accessibility and Input Monitoring permissions are needed")
            }
            TapError::RunLoopSource => f.write_str("cannot attach the event tap to the main run loop"),
        }
    }
}

impl std::error::Error for TapError {}

struct State {
    on_key: Box<dyn FnMut(&TapKey) -> TapVerdict>,
    on_pointer: Box<dyn FnMut()>,
    /// The tap itself, to enable it again after the system disables it.
    port: Option<CFRetained<CFMachPort>>,
    watch: Arc<Watch>,
}

/// The main thread busy for longer than this, the watchdog switches the tap
/// off: keys then reach programs unfiltered instead of waiting behind it.
/// Left to itself the system disables a stuck tap only after about a second
/// and drops the keys queued meanwhile (seen on macOS 13).
pub const STALL_LIMIT: Duration = Duration::from_millis(500);

/// Shared by the main run loop and the watchdog thread.
struct Watch {
    /// Milliseconds since `clock_start()` when the main run loop woke up and
    /// started working; 0 while it waits.
    busy_since: AtomicU64,
    /// The watchdog switched the tap off; the main thread switches it back on.
    tripped: AtomicBool,
    /// The tap is gone: the watchdog thread ends.
    stop: AtomicBool,
}

/// Whether the main thread, working since `busy_since` (0: waiting), has been
/// at it for longer than `STALL_LIMIT` at `now`; both in ms of `clock_ms`.
pub fn stalled(busy_since: u64, now: u64) -> bool {
    busy_since != 0 && now.saturating_sub(busy_since) > STALL_LIMIT.as_millis() as u64
}

fn clock_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    // +1: 0 means "waiting".
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

/// The tap's port for the watchdog thread.
struct WatchedPort(CFRetained<CFMachPort>);
// SAFETY: the port is retained for as long as the thread holds it, and
// `CGEventTapEnable`/`CGEventTapIsEnabled` only message the window server.
unsafe impl Send for WatchedPort {}

impl WatchedPort {
    // A method, so the thread's closure captures the whole wrapper and not
    // just its (non-Send) field.
    fn get(&self) -> &CFMachPort {
        &self.0
    }
}

/// An installed tap. Dropping it removes the tap from the run loop.
pub struct Tap {
    port: CFRetained<CFMachPort>,
    source: CFRetained<CFRunLoopSource>,
    observer: CFRetained<CFRunLoopObserver>,
    // Referenced by the callback through `user_info`; boxed so it never moves.
    _state: Box<State>,
}

impl Tap {
    /// Stop or resume interception without removing the tap: a disabled tap
    /// lets every event through untouched (pause, emergency release).
    pub fn set_enabled(&self, enabled: bool) {
        CGEvent::tap_enable(&self.port, enabled);
    }

    pub fn is_enabled(&self) -> bool {
        CGEvent::tap_is_enabled(&self.port)
    }

    /// The watchdog switched the tap off while the main thread is busy; it
    /// comes back by itself once the main thread waits again.
    pub fn held_by_watchdog(&self) -> bool {
        self._state.watch.tripped.load(Ordering::SeqCst)
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        self._state.watch.stop.store(true, Ordering::SeqCst);
        CGEvent::tap_enable(&self.port, false);
        if let Some(main) = CFRunLoop::main() {
            // SAFETY: a framework constant.
            let common = unsafe { kCFRunLoopCommonModes };
            main.remove_source(Some(&self.source), common);
            main.remove_observer(Some(&self.observer), common);
        }
        self.observer.invalidate();
        self.port.invalidate();
    }
}

fn mask_bit(event_type: CGEventType) -> CGEventMask {
    1 << event_type.0
}

/// Install an active tap at the session level, at the head of the queue, on
/// the main run loop. Call from the main thread before running it.
///
/// `on_key` gets every key down, key up and modifier change not posted by the
/// daemon itself; its verdict passes or swallows the event. `on_pointer` is
/// called on every mouse button press, which is then passed on, and whenever
/// the system has disabled the tap: either way the caret may have moved, or
/// keys may have gone by, without the handler seeing them.
pub fn install(
    on_key: impl FnMut(&TapKey) -> TapVerdict + 'static,
    on_pointer: impl FnMut() + 'static,
) -> Result<Tap, TapError> {
    let watch = Arc::new(Watch {
        busy_since: AtomicU64::new(0),
        tripped: AtomicBool::new(false),
        stop: AtomicBool::new(false),
    });
    let mut state = Box::new(State {
        on_key: Box::new(on_key),
        on_pointer: Box::new(on_pointer),
        port: None,
        watch: Arc::clone(&watch),
    });
    let mask = mask_bit(CGEventType::KeyDown)
        | mask_bit(CGEventType::KeyUp)
        | mask_bit(CGEventType::FlagsChanged)
        | mask_bit(CGEventType::LeftMouseDown)
        | mask_bit(CGEventType::RightMouseDown)
        | mask_bit(CGEventType::OtherMouseDown);
    let user_info = ptr::from_mut::<State>(&mut state).cast::<c_void>();
    // SAFETY: `callback` matches `CGEventTapCallBack`; `user_info` points to the
    // boxed state, which lives in the returned `Tap` as long as the tap does.
    let port = unsafe {
        CGEvent::tap_create(
            CGEventTapLocation::SessionEventTap,
            CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::Default,
            mask,
            Some(callback),
            user_info,
        )
    }
    .ok_or(TapError::NotPermitted)?;
    let source = CFMachPort::new_run_loop_source(None, Some(&port), 0).ok_or(TapError::RunLoopSource)?;
    let main = CFRunLoop::main().ok_or(TapError::RunLoopSource)?;
    let mut context = CFRunLoopObserverContext {
        version: 0,
        info: user_info,
        retain: None,
        release: None,
        copyDescription: None,
    };
    let activities = CFRunLoopActivity::AfterWaiting.0 | CFRunLoopActivity::BeforeWaiting.0;
    // SAFETY: `observe` matches `CFRunLoopObserverCallBack`; the context is
    // copied by the call, and `info` is the boxed state the `Tap` owns.
    let observer = unsafe { CFRunLoopObserver::new(None, activities, true, 0, Some(observe), &mut context) }
        .ok_or(TapError::RunLoopSource)?;
    // SAFETY: a framework constant.
    let common = unsafe { kCFRunLoopCommonModes };
    main.add_source(Some(&source), common);
    main.add_observer(Some(&observer), common);
    state.port = Some(port.clone());
    CGEvent::tap_enable(&port, true);
    spawn_watchdog(WatchedPort(port.clone()), watch);
    Ok(Tap { port, source, observer, _state: state })
}

/// Switches the tap off when the main thread has been busy too long.
fn spawn_watchdog(port: WatchedPort, watch: Arc<Watch>) {
    let spawned = thread::Builder::new().name("tap-watchdog".into()).spawn(move || {
        while !watch.stop.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(50));
            if stalled(watch.busy_since.load(Ordering::SeqCst), clock_ms())
                && !watch.tripped.load(Ordering::SeqCst)
                && CGEvent::tap_is_enabled(port.get())
            {
                watch.tripped.store(true, Ordering::SeqCst);
                CGEvent::tap_enable(port.get(), false);
                // The main thread may have gone to wait between the check and
                // the switch, missing `tripped`: nothing would wake it to
                // switch the tap back on, so undo it here.
                if !stalled(watch.busy_since.load(Ordering::SeqCst), clock_ms())
                    && watch.tripped.swap(false, Ordering::SeqCst)
                {
                    CGEvent::tap_enable(port.get(), true);
                    continue;
                }
                eprintln!("PuLinTo is busy: the event tap is off until it is free again, keys go straight through");
            }
        }
    });
    if let Err(error) = spawned {
        eprintln!("No watchdog for the event tap: {error}");
    }
}

/// The main run loop wakes up (busy from now) or is about to wait (free); when
/// free after the watchdog tripped, the tap comes back and the word in progress
/// is forgotten: keys went by unseen.
unsafe extern "C-unwind" fn observe(_observer: *mut CFRunLoopObserver, activity: CFRunLoopActivity, info: *mut c_void) {
    // SAFETY: `info` is the boxed `State` owned by the live `Tap`; the observer
    // runs on the main run loop only, never at the same time as the callback.
    let state = unsafe { &mut *info.cast::<State>() };
    if activity.0 & CFRunLoopActivity::AfterWaiting.0 != 0 {
        state.watch.busy_since.store(clock_ms(), Ordering::SeqCst);
        return;
    }
    state.watch.busy_since.store(0, Ordering::SeqCst);
    if state.watch.tripped.swap(false, Ordering::SeqCst) {
        eprintln!("PuLinTo is free again: the event tap is back");
        if catch_unwind(AssertUnwindSafe(|| (state.on_pointer)())).is_err() {
            eprintln!("Event tap: the pointer handler panicked");
        }
        if let Some(port) = &state.port {
            CGEvent::tap_enable(port, true);
        }
    }
}

unsafe extern "C-unwind" fn callback(
    _proxy: CGEventTapProxy,
    event_type: CGEventType,
    event: NonNull<CGEvent>,
    user_info: *mut c_void,
) -> *mut CGEvent {
    let pass = event.as_ptr();
    // SAFETY: `user_info` is the boxed `State` owned by the live `Tap`, and the
    // callback runs only on the main run loop, never concurrently.
    let state = unsafe { &mut *user_info.cast::<State>() };

    if event_type == CGEventType::TapDisabledByTimeout || event_type == CGEventType::TapDisabledByUserInput {
        let reason = if event_type == CGEventType::TapDisabledByTimeout { "timeout" } else { "user input" };
        eprintln!("Event tap disabled by the system ({reason}); enabling it again");
        forget_in_flight();
        if catch_unwind(AssertUnwindSafe(|| (state.on_pointer)())).is_err() {
            eprintln!("Event tap: the pointer handler panicked");
        }
        if let Some(port) = &state.port {
            CGEvent::tap_enable(port, true);
        }
        return pass;
    }

    // SAFETY: the event is valid for the duration of the callback.
    let event_ref = unsafe { event.as_ref() };
    if CGEvent::integer_value_field(Some(event_ref), CGEventField::EventSourceUserData) == EVENT_TAG {
        note_returned();
        return pass;
    }
    if event_type == CGEventType::LeftMouseDown
        || event_type == CGEventType::RightMouseDown
        || event_type == CGEventType::OtherMouseDown
    {
        if catch_unwind(AssertUnwindSafe(|| (state.on_pointer)())).is_err() {
            eprintln!("Event tap: the pointer handler panicked; the click was passed on");
        }
        return pass;
    }

    let code = CGEvent::integer_value_field(Some(event_ref), CGEventField::KeyboardEventKeycode);
    let autorepeat = CGEvent::integer_value_field(Some(event_ref), CGEventField::KeyboardEventAutorepeat) != 0;
    let flags = CGEvent::flags(Some(event_ref)).0;
    let Ok(code) = u16::try_from(code) else { return pass };
    let Some(key) = tap_key(event_type.0, code, autorepeat, flags) else { return pass };
    match catch_unwind(AssertUnwindSafe(|| (state.on_key)(&key))) {
        Ok(TapVerdict::Swallow) => ptr::null_mut(),
        Ok(TapVerdict::Pass) => pass,
        Ok(TapVerdict::Requeue) => {
            repost(event_ref);
            ptr::null_mut()
        }
        Err(_) => {
            // A panic must not cross into CoreGraphics or eat the key.
            eprintln!("Event tap: the key handler panicked; the key was passed on");
            pass
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{stalled, STALL_LIMIT};

    #[test]
    fn stalled_only_when_busy_past_the_limit() {
        let limit = STALL_LIMIT.as_millis() as u64;
        assert!(!stalled(0, 10_000), "waiting is never a stall");
        assert!(!stalled(1_000, 1_000 + limit), "at the limit: still fine");
        assert!(stalled(1_000, 1_001 + limit));
        assert!(!stalled(2_000, 1_000), "a clock read before the mark is no stall");
    }
}
