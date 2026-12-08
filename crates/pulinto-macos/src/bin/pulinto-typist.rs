//! Stand typist: types a scenario line through CGEventPost **without** the
//! daemon's tag, like a live keyboard, so the daemon intercepts it.
//!
//! `pulinto-typist [--delay-ms N] [--layout ru|us] [--own-keys] [--select-all] [--option-tap] [TEXT]`
//! `pulinto-typist --current-layout` prints `ru`, `us` or `other`.

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("pulinto-typist runs on macOS only");
    std::process::exit(2);
}

#[cfg(target_os = "macos")]
fn main() {
    if let Err(message) = mac::run() {
        eprintln!("{message}");
        std::process::exit(2);
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::thread;
    use std::time::Duration;

    use objc2_core_graphics::{CGEventSource, CGEventSourceStateID};
    use pulinto_core::layout::Layout;
    use pulinto_layout::mac::MacLayoutController;
    use pulinto_layout::LayoutController;
    use pulinto_macos::keys::{PostMods, FLAG_SHIFT, KVK_ANSI_A, KVK_OPTION, KVK_SHIFT};
    use pulinto_macos::post::{post_chord, post_key_event};
    use pulinto_macos::typist::{parse_args, plan, plan_own_keys};

    /// How long the typist stays after its last key, see the end of `run`.
    const LINGER: Duration = Duration::from_millis(400);

    pub fn run() -> Result<(), String> {
        let args = parse_args(std::env::args().skip(1))?;
        let delay = Duration::from_millis(args.delay_ms);
        let layouts = MacLayoutController::new();
        if args.current_layout {
            println!("{}", layouts.current_layout_id().unwrap_or_else(|| "other".into()));
        }
        if let Some(layout_id) = &args.layout {
            let group = layouts
                .group_of(layout_id)
                .ok_or_else(|| format!("no enabled {layout_id} input source"))?;
            layouts.set_group(group).map_err(|error| error.to_string())?;
            if layouts.confirmed_group() != Some(group) {
                return Err(format!("the {layout_id} input source did not become current"));
            }
            thread::sleep(delay);
        }
        // HID state, no user data: the events look like the hardware's.
        let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState)
            .ok_or("the system refused an event source")?;
        let source = Some(&*source);

        if args.select_all {
            post_chord(source, PostMods { cmd: true, ..PostMods::default() }, KVK_ANSI_A, false);
            thread::sleep(delay);
        }
        if let Some(text) = &args.text {
            let group = usize::from(layouts.get_current_group().map_err(|error| error.to_string())?);
            let id = layouts.layout_ids().get(group).cloned().ok_or("no current layout")?;
            let variant = layouts.layout_variants().get(group).cloned().unwrap_or_default();
            let layout = Layout::lookup(&id, &variant).ok_or_else(|| format!("no table for layout {id}"))?;
            let strokes = if args.own_keys {
                let ids = layouts.layout_ids();
                let ru = ids
                    .iter()
                    .position(|id| id == "ru")
                    .ok_or("no enabled ru input source")?;
                let variant = layouts.layout_variants().get(ru).cloned().unwrap_or_default();
                let ru = Layout::lookup("ru", &variant).ok_or("no table for layout ru")?;
                let us = Layout::lookup("us", "").ok_or("no table for layout us")?;
                plan_own_keys(text, ru, us).map_err(|ch| format!("«{ch}» has no key"))?
            } else {
                plan(text, layout).map_err(|ch| format!("«{ch}» cannot be typed on the {id} layout"))?
            };
            for stroke in strokes {
                let flags = if stroke.shift { FLAG_SHIFT } else { 0 };
                if stroke.shift {
                    post_key_event(source, KVK_SHIFT, true, 0, false);
                }
                post_key_event(source, stroke.mac_code, true, flags, false);
                post_key_event(source, stroke.mac_code, false, flags, false);
                if stroke.shift {
                    post_key_event(source, KVK_SHIFT, false, 0, false);
                }
                thread::sleep(delay);
            }
        }
        if args.option_tap {
            post_key_event(source, KVK_OPTION, true, 0, false);
            post_key_event(source, KVK_OPTION, false, 0, false);
            thread::sleep(delay);
        }
        // Events still queued behind a busy event tap are dropped when the
        // process that posted them exits (seen on macOS 13: the last keys of
        // a word lost now and then). A live keyboard never exits; stay a while.
        thread::sleep(LINGER);
        Ok(())
    }
}
