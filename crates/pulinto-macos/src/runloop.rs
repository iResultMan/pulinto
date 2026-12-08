//! Work deferred to the main run loop, so the event tap callback can return
//! first and events it posted (⌘C, ⌘V) reach their program.

use std::cell::Cell;
use std::ffi::c_void;
use std::time::Duration;

use objc2_core_foundation::{
    kCFRunLoopCommonModes, CFAbsoluteTimeGetCurrent, CFRunLoop, CFRunLoopTimer, CFRunLoopTimerContext,
};

type Job = Cell<Option<Box<dyn FnOnce()>>>;

unsafe extern "C-unwind" fn fire(_timer: *mut CFRunLoopTimer, info: *mut c_void) {
    // SAFETY: `info` is the `Job` the timer owns until `release` frees it.
    let job = unsafe { &*info.cast::<Job>() };
    if let Some(job) = job.take() {
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).is_err() {
            eprintln!("A deferred main-loop job panicked");
        }
    }
}

unsafe extern "C-unwind" fn release(info: *const c_void) {
    // SAFETY: created by `Box::into_raw` in `run_later`, released exactly once.
    drop(unsafe { Box::from_raw(info.cast_mut().cast::<Job>()) });
}

/// Run `job` on the main run loop after `delay` (zero = on its next pass),
/// never inside the current call. Call from the main thread.
pub fn run_later(delay: Duration, job: impl FnOnce() + 'static) {
    let info: *mut Job = Box::into_raw(Box::new(Cell::new(Some(Box::new(job)))));
    let mut context = CFRunLoopTimerContext {
        version: 0,
        info: info.cast(),
        retain: None,
        release: Some(release),
        copyDescription: None,
    };
    let fire_at = CFAbsoluteTimeGetCurrent() + delay.as_secs_f64();
    // SAFETY: `fire` matches the callback type; the context is copied by the
    // call and `release` frees `info` when the one-shot timer is destroyed.
    let timer = unsafe { CFRunLoopTimer::new(None, fire_at, 0.0, 0, 0, Some(fire), &mut context) };
    match (timer, CFRunLoop::main()) {
        // SAFETY: a framework constant.
        (Some(timer), Some(main)) => main.add_timer(Some(&timer), unsafe { kCFRunLoopCommonModes }),
        (Some(_), None) => eprintln!("No main run loop; a deferred job was dropped"),
        // Creation failed: the context was never taken, free it here.
        (None, _) => unsafe { release(info.cast_const().cast()) },
    }
}
