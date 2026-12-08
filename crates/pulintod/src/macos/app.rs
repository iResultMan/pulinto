//! The macOS runtime: start-up, permissions, the event tap, the engine and
//! what the menu commands do.
//!
//! Everything here runs on the main thread, inside the AppKit run loop, and
//! never inside a tokio runtime: the engine takes the rule locks with
//! `blocking_lock`. The tap callback holds only the engine (`Rc<RefCell>`),
//! never the `APP` state, so a modal alert that spins the run loop while a
//! command holds nothing cannot collide with a key.

use std::cell::RefCell;
use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime};

use objc2_foundation::{MainThreadMarker, NSLocale};
use pulinto_core::autocorrect::AutoCorrectEngine;
use pulinto_core::exceptions::ExceptionManager;
use pulinto_data::profile;
use pulinto_layout::mac::MacLayoutController;
use pulinto_layout::{LayoutController, LayoutError};
use pulinto_macos::focus::MacFocusProbe;
use pulinto_macos::keys::{
    PostMods, TapKey, TapVerdict, FLAG_ALPHA_SHIFT, FLAG_ALTERNATE, FLAG_COMMAND, FLAG_CONTROL,
    FLAG_SHIFT,
};
use pulinto_macos::perm;
use pulinto_macos::post::MacPoster;
use pulinto_macos::runloop::run_later;
use pulinto_macos::selection::MacSelectionAccess;
use pulinto_macos::tap::{self, Tap, TapError};
use tokio::sync::Mutex;

use crate::config::Config;
use crate::hotkeys::{Choice, HotkeyConfig, HotkeyStore};
use crate::i18n::{self, Lang};
use crate::mac_engine::{KeyIn, MacEngine, MacFocus, MacOutput, MacSelection, Mods, Verdict};
use crate::report::Registry;
use crate::xwindow::{AppMode, AppPolicy};
use crate::SwitcherState;

use super::keys::key_in;
use super::menu::{Command, FrontApp, Snapshot, Status};
use super::rules::{self, LineError, RulesFile};
use super::support;
use super::ui;

/// How often the rule files and the missing permissions are looked at.
const POLL: Duration = Duration::from_secs(2);

/// `kKeyboardISO` ('ISO ').
const KEYBOARD_ISO: u32 = u32::from_be_bytes(*b"ISO ");

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn LMGetKbdType() -> u8;
    fn KBGetLayoutType(keyboard_type: i16) -> u32;
}

/// The built-in keyboard is an ISO one: two key codes come swapped.
fn iso_keyboard() -> bool {
    // SAFETY: plain HIToolbox queries without arguments to keep alive.
    unsafe { KBGetLayoutType(i16::from(LMGetKbdType())) == KEYBOARD_ISO }
}

struct App {
    state: Arc<SwitcherState>,
    reports: Arc<Registry>,
    status: Status,
    engine: Option<Rc<RefCell<MacEngine>>>,
    poster: Option<MacPoster>,
    tap: Option<Tap>,
    rules_error: Option<LineError>,
    stamps: Vec<Option<SystemTime>>,
    /// The program the menu was opened over: the one its mode items act on.
    menu_app: Option<String>,
    /// The permissions window was shown once already.
    asked: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Run `f` on the app state; `None` while it is in use (the caller retries
/// or gives up).
fn with_app<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|cell| {
        cell.try_borrow_mut()
            .ok()
            .and_then(|mut app| app.as_mut().map(f))
    })
}

pub fn main() {
    if std::env::args()
        .skip(1)
        .any(|arg| arg == "--version" || arg == "-V")
    {
        println!("pulintod {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let Some(mtm) = MainThreadMarker::new() else {
        eprintln!("PuLinTo must start on the main thread");
        std::process::exit(1);
    };
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    log_to_file(&home);
    println!(
        "{} Starting PuLinTo {} (macOS)",
        crate::report::now_ms(),
        env!("CARGO_PKG_VERSION")
    );

    let _lock = match single_instance() {
        Ok(lock) => lock,
        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
            eprintln!("PuLinTo is already running; this copy has exited");
            return;
        }
        Err(error) => {
            eprintln!("Cannot take the instance lock: {error}");
            std::process::exit(1);
        }
    };

    if std::env::var_os("PULINTO_LANG").is_none() {
        let preferred: Vec<String> = NSLocale::preferredLanguages()
            .iter()
            .map(|lang| lang.to_string())
            .collect();
        // Single-threaded still: nothing reads the environment concurrently.
        std::env::set_var("PULINTO_LANG", support::language_from_preferred(&preferred));
    }
    let settings = Config::load();
    i18n::set_choice(Lang::parse(&settings.language));

    let executable = std::env::current_exe().unwrap_or_default();
    feed_language_data(&executable, &home);
    profile::init();

    let state = Arc::new(SwitcherState {
        mode: AtomicU8::new(0),
        auto_enabled: AtomicBool::new(settings.auto_enabled),
        conversion_count: AtomicU64::new(0),
        exceptions: Mutex::new(ExceptionManager::new()),
        autocorrect: Mutex::new(AutoCorrectEngine::with_user_dictionary()),
        app_policy: RwLock::new(AppPolicy::new()),
        hotkeys: HotkeyStore::new(&apple_only(&settings.hotkeys)),
    });

    enable_autostart_once(&executable, &home);

    APP.with(|cell| {
        *cell.borrow_mut() = Some(App {
            state,
            reports: Arc::new(Registry::default()),
            status: Status::NoPermissions,
            engine: None,
            poster: None,
            tap: None,
            rules_error: first_rules_error(),
            stamps: stamps(),
            menu_app: None,
            asked: false,
        })
    });

    ui::install(mtm);
    try_start();
    run_later(POLL, tick);
    ui::run(mtm);
}

/// On a Mac the hotkey set is always the Apple one, whatever the file says.
fn apple_only(config: &HotkeyConfig) -> HotkeyConfig {
    HotkeyConfig {
        choice: Choice::Apple,
        ..config.clone()
    }
}

/// stdout and stderr go to `~/Library/Logs/PuLinTo/pulintod.log` unless a
/// terminal reads them. Lines about single words stay out of it, and a panic
/// names only its place: the log never carries what the user typed.
fn log_to_file(home: &Path) {
    // SAFETY: plain descriptor query.
    if unsafe { libc::isatty(1) } == 1 {
        return;
    }
    pulinto_core::diag::set_sink(|_| {});
    std::panic::set_hook(Box::new(|info| {
        let place = info
            .location()
            .map(|at| format!("{}:{}", at.file(), at.line()))
            .unwrap_or_else(|| "?".into());
        eprintln!("{} PANIC: {place}", crate::report::now_ms());
    }));
    let path = support::log_path(home);
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    // One run's worth is enough to read; an old log is not kept growing.
    let too_big = fs::metadata(&path).is_ok_and(|meta| meta.len() > 4 * 1024 * 1024);
    let file = fs::OpenOptions::new()
        .create(true)
        .append(!too_big)
        .write(true)
        .truncate(too_big)
        .mode(0o600)
        .open(&path);
    match file {
        Ok(file) => {
            use std::os::unix::io::AsRawFd;
            // SAFETY: duplicating a descriptor we own onto stdout and stderr;
            // `file` closes its own copy when dropped.
            unsafe {
                libc::dup2(file.as_raw_fd(), 1);
                libc::dup2(file.as_raw_fd(), 2);
            }
        }
        Err(error) => eprintln!("Cannot open the log {}: {error}", path.display()),
    }
}

/// One PuLinTo per user: two taps would fix every word twice.
fn single_instance() -> std::io::Result<fs::File> {
    let dir = crate::paths::data_dir();
    fs::create_dir_all(&dir)?;
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(dir.join("pulintod.lock"))?;
    use std::os::unix::io::AsRawFd;
    // SAFETY: flock on a descriptor we own; released when the process ends.
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(file)
}

/// The language loader looks for `data/languages` and `data/dict` from the
/// working directory. Run from a checkout, that is the checkout; inside the
/// app the data is `Contents/Resources/{languages,dict}`, reached through a
/// `data` link in the cache directory.
fn feed_language_data(executable: &Path, home: &Path) {
    let Some(root) = support::data_root(executable, Path::exists) else {
        eprintln!(
            "No language data next to {}: words are judged by the built-in tables",
            executable.display()
        );
        return;
    };
    let base = if root.file_name().is_some_and(|name| name == "data") {
        root.parent().map(Path::to_path_buf)
    } else {
        let base = home.join("Library/Caches/PuLinTo/resources");
        let link = base.join("data");
        let current = fs::read_link(&link).ok();
        if current.as_deref() != Some(root.as_path()) {
            let _ = fs::remove_file(&link);
            let linked =
                fs::create_dir_all(&base).and_then(|()| std::os::unix::fs::symlink(&root, &link));
            if let Err(error) = linked {
                eprintln!("Cannot link the language data: {error}");
            }
        }
        Some(base)
    };
    if let Some(base) = base {
        if let Err(error) = std::env::set_current_dir(&base) {
            eprintln!("Cannot enter {}: {error}", base.display());
        }
    }
}

/// «Start at login» is on after the first start of the app; after that the
/// user's choice in the menu stands. When it is on and the app has been moved
/// since, it is pointed at where the app is now.
fn enable_autostart_once(executable: &Path, home: &Path) {
    if support::app_bundle(executable).is_none() {
        return;
    }
    let marker = crate::paths::data_dir().join("autostart-offered");
    if marker.exists() {
        follow_moved_app(executable, home);
        return;
    }
    match write_launch_agent(executable, home) {
        Ok(()) => println!("Start at login is on"),
        Err(error) => eprintln!("Cannot turn on start at login: {error}"),
    }
    if let Err(error) = fs::write(&marker, b"") {
        eprintln!("Cannot remember the first start: {error}");
    }
}

fn follow_moved_app(executable: &Path, home: &Path) {
    if support::is_temporary_location(executable) {
        return;
    }
    let Ok(written) = fs::read_to_string(support::launch_agent_path(home)) else { return };
    if written == support::launch_agent_plist(executable) {
        return;
    }
    match write_launch_agent(executable, home) {
        Ok(()) => println!("Start at login now points to {}", executable.display()),
        Err(error) => eprintln!("Cannot update start at login: {error}"),
    }
}

fn write_launch_agent(executable: &Path, home: &Path) -> std::io::Result<()> {
    let path = support::launch_agent_path(home);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, support::launch_agent_plist(executable))
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn stamps() -> Vec<Option<SystemTime>> {
    RulesFile::ALL
        .iter()
        .map(|file| rules::stamp(&file.path()))
        .collect()
}

fn first_rules_error() -> Option<LineError> {
    RulesFile::ALL.into_iter().find_map(|file| {
        let text = fs::read_to_string(file.path()).ok()?;
        rules::first_bad_line(file, &text).map(|line| LineError { file, line })
    })
}

/// Every two seconds: rules saved since, and a start still waiting for a
/// permission or an input source.
fn tick() {
    let waiting = with_app(|app| {
        let now = stamps();
        let changed = rules::changed(&app.stamps, &now);
        app.stamps = now;
        if !changed.is_empty() {
            reload_rules(app, &changed);
        }
        restore_disabled_tap(app);
        matches!(app.status, Status::NoPermissions | Status::NoInputSource(_))
    });
    if waiting == Some(true) {
        try_start();
    }
    ui::refresh();
    run_later(POLL, tick);
}

/// The system disables a tap that keeps it waiting, a stopped process's too,
/// and says so only along with the next key, which then goes by unseen
/// (seen on macOS 13 after `kill -STOP`/`-CONT`). Every round: a working tap
/// that is off comes back, and the word in progress is forgotten.
fn restore_disabled_tap(app: &App) {
    let Some(tap) = app.tap.as_ref().filter(|_| app.status == Status::Working) else { return };
    if tap.is_enabled() || tap.held_by_watchdog() {
        return;
    }
    eprintln!("The event tap was off; it is back");
    if let Some(Ok(mut engine)) = app.engine.as_ref().map(|engine| engine.try_borrow_mut()) {
        engine.on_pointer();
    }
    tap.set_enabled(true);
}

fn reload_rules(app: &mut App, changed: &[usize]) {
    let state = &app.state;
    for file in changed
        .iter()
        .filter_map(|&index| RulesFile::ALL.get(index).copied())
    {
        println!("Rules changed: {}", file.file_name());
        match file {
            RulesFile::Config => {
                let settings = Config::load();
                state.hotkeys.replace(&apple_only(&settings.hotkeys));
                state
                    .auto_enabled
                    .store(settings.auto_enabled, Ordering::SeqCst);
                i18n::set_choice(Lang::parse(&settings.language));
            }
            RulesFile::Replacements => {
                *state.autocorrect.blocking_lock() = AutoCorrectEngine::with_user_dictionary();
            }
            RulesFile::Never | RulesFile::Always => {
                *state.exceptions.blocking_lock() = ExceptionManager::new();
            }
            RulesFile::AppsAuto | RulesFile::AppsManual | RulesFile::AppsOff => {
                match state.app_policy.write() {
                    Ok(mut policy) => *policy = AppPolicy::new(),
                    Err(_) => eprintln!("The application policy is locked; not reloaded"),
                }
            }
        }
    }
    app.rules_error = first_rules_error();
    if let Some(error) = app.rules_error {
        eprintln!(
            "Error in the rules: {}, line {} (skipped)",
            error.file.file_name(),
            error.line
        );
    }
}

/// Start correcting if everything needed is there; otherwise say what is
/// missing. Called at start, every two seconds while waiting, and on demand.
///
/// The event tap itself decides whether the permissions are in force: the
/// checks can keep their first answer for the life of the process (on 10.15
/// Input Monitoring stays «not asked» for a program Accessibility covers), so
/// the tap is tried on every round, and the checks only say which is missing.
fn try_start() {
    let layouts = MacLayoutController::new();
    if let Err(error) = layouts.check_pair() {
        if !(perm::accessibility_trusted(false) && perm::input_monitoring_granted()) {
            no_permissions();
            return;
        }
        let missing = match error {
            LayoutError::MissingInputSource(which) => which,
            other => {
                eprintln!("Cannot read the input sources: {other}");
                "Russian"
            }
        };
        let changed = with_app(|app| {
            let before = app.status;
            app.status = Status::NoInputSource(missing);
            before != app.status
        });
        if changed == Some(true) {
            eprintln!("No {missing} input source: corrections are off until it is added");
        }
        ui::hide_permissions();
        return;
    }
    let Some(poster) = MacPoster::new() else {
        eprintln!("The system refused an event source; corrections cannot start");
        return;
    };
    let started = with_app(|app| {
        // Built once: the word lists are not loaded again on every retry.
        let engine = app
            .engine
            .get_or_insert_with(|| {
                // The tables follow the input sources (ru(mac) for "Russian")
                // before the profiles take theirs.
                use_input_source_variants(&layouts);
                let mut profiles = profile::all();
                profile::retain_enabled(&mut profiles, &layouts.layout_ids());
                Rc::new(RefCell::new(MacEngine::new(
                    Arc::clone(&app.state),
                    profiles,
                    Arc::clone(&app.reports),
                )))
            })
            .clone();
        install_tap(&engine, &poster).map(|tap| {
            app.poster = Some(poster);
            app.tap = Some(tap);
            app.status = Status::Working;
        })
    });
    match started {
        Some(Ok(())) => {
            if iso_keyboard() {
                println!("ISO keyboard: the § and ` keys are swapped back");
            }
            println!("PuLinTo is working; emergency release: Backspace+Esc+Enter together");
            ui::hide_permissions();
        }
        // Not granted, or not yet in force: the next round tries again.
        Some(Err(TapError::NotPermitted)) => no_permissions(),
        Some(Err(error)) => eprintln!("{error}"),
        None => {}
    }
    ui::refresh();
}

/// The tap is refused: the menu says so, and the window explains it once.
///
/// The first time, PuLinTo also puts itself into the list it needs
/// (`perm::to_ask`), so only the switch is left to turn on: its own entry
/// there is dropped (one left by another copy is ticked yet does not count)
/// and asked for again, which makes it anew for this copy and shows macOS's
/// request.
fn no_permissions() {
    let granted = (perm::accessibility_trusted(false), perm::input_monitoring_granted());
    let (accessibility, input) = perm::to_ask(granted.0, granted.1);
    let first = with_app(|app| {
        app.status = Status::NoPermissions;
        !std::mem::replace(&mut app.asked, true)
    });
    if first == Some(true) {
        for service in perm::services_to_reset(granted.0, granted.1) {
            if perm::reset(service) {
                println!("Dropped PuLinTo's old {service} entry");
            }
        }
        if accessibility && !granted.0 {
            perm::accessibility_trusted(true);
        }
        if input && !granted.1 {
            perm::request_input_monitoring();
        }
        let names: Vec<&str> = [(accessibility, "Accessibility"), (input, "Input Monitoring")]
            .into_iter()
            .filter_map(|(missing, name)| missing.then_some(name))
            .collect();
        println!("Permissions are missing: {}; waiting for them", names.join(", "));
        ui::show_permissions(accessibility, input);
    }
}

fn install_tap(engine: &Rc<RefCell<MacEngine>>, poster: &MacPoster) -> Result<Tap, TapError> {
    let iso = iso_keyboard();
    let output = Output(poster.clone());
    let selection = Selection {
        access: MacSelectionAccess::new(poster.clone()),
        engine: Rc::downgrade(engine),
        output: Output(poster.clone()),
    };
    let on_key_engine = Rc::clone(engine);
    let on_pointer_engine = Rc::clone(engine);
    tap::install(
        move |key: &TapKey| {
            let Some(event) = key_in(
                key.mac_code,
                key.pressed,
                key.autorepeat,
                mods(key.flags),
                iso,
            ) else {
                return TapVerdict::Pass;
            };
            on_key(&on_key_engine, &event, &output, &selection)
        },
        move || {
            if let Ok(mut engine) = on_pointer_engine.try_borrow_mut() {
                engine.on_pointer();
            }
        },
    )
}

fn on_key(
    engine: &Rc<RefCell<MacEngine>>,
    event: &KeyIn,
    output: &Output,
    selection: &Selection,
) -> TapVerdict {
    // Busy only if a selection answer is being handled right now: the key goes on.
    let Ok(mut engine) = engine.try_borrow_mut() else {
        return TapVerdict::Pass;
    };
    let verdict = engine.on_key(event, output, &Focus(MacFocusProbe), selection);
    if engine.released() {
        // Not from inside the tap's own callback: the tap is removed next pass.
        run_later(Duration::ZERO, release_tap);
    }
    match verdict {
        Verdict::Pass => TapVerdict::Pass,
        Verdict::Swallow => TapVerdict::Swallow,
        Verdict::Requeue => TapVerdict::Requeue,
    }
}

fn mods(flags: u64) -> Mods {
    Mods {
        shift: flags & FLAG_SHIFT != 0,
        ctrl: flags & FLAG_CONTROL != 0,
        alt: flags & FLAG_ALTERNATE != 0,
        cmd: flags & FLAG_COMMAND != 0,
        caps: flags & FLAG_ALPHA_SHIFT != 0,
    }
}

/// Backspace+Esc+Enter: the tap goes away until «Restart».
fn release_tap() {
    let released = with_app(|app| {
        if app.tap.take().is_some() {
            app.status = Status::Released;
            true
        } else {
            false
        }
    });
    match released {
        Some(true) => println!("The event tap is removed; «Restart» in the menu brings it back"),
        Some(false) => {}
        None => run_later(Duration::from_millis(50), release_tap),
    }
    ui::refresh();
}

/// The position tables follow the input sources, as on Linux they follow the keymap.
fn use_input_source_variants(layouts: &MacLayoutController) {
    let ids = layouts.layout_ids();
    let variants = layouts.layout_variants();
    pulinto_core::layout::use_variants(
        ids.iter()
            .zip(variants.iter())
            .map(|(id, variant)| (id.as_str(), variant.as_str())),
    );
}

struct Output(MacPoster);

impl MacOutput for Output {
    fn erase_and_type(&self, erase: usize, text: &str) {
        self.0.erase_and_type(erase, text);
    }

    fn post_key(&self, code: u16, mods: Mods, pressed: bool) {
        let mods = PostMods {
            shift: mods.shift,
            ctrl: mods.ctrl,
            alt: mods.alt,
            cmd: mods.cmd,
        };
        self.0.post_key(code, mods, pressed);
    }

    fn select_layout(&self, layout_id: &str) -> bool {
        self.0.select_layout(layout_id)
    }

    fn current_layout(&self) -> String {
        self.0.current_layout()
    }

    fn in_flight(&self) -> bool {
        pulinto_macos::post::in_flight()
    }
}

struct Focus(MacFocusProbe);

impl MacFocus for Focus {
    fn app_id(&self) -> Option<String> {
        self.0.app_id()
    }

    fn secure_input(&self) -> bool {
        self.0.secure_input()
    }
}

/// The selection, answered later on the run loop through the engine.
struct Selection {
    access: MacSelectionAccess,
    engine: Weak<RefCell<MacEngine>>,
    output: Output,
}

impl Selection {
    fn again(&self) -> Selection {
        Selection {
            access: self.access.clone(),
            engine: self.engine.clone(),
            output: Output(self.output.0.clone()),
        }
    }
}

impl MacSelection for Selection {
    fn request_read(&self) {
        let selection = self.again();
        self.access.read(move |text| deliver_read(selection, text));
    }

    fn request_replace(&self, text: &str) {
        let selection = self.again();
        self.access
            .replace(text, move |ok| deliver_replaced(selection, ok));
    }
}

fn deliver_read(selection: Selection, text: Option<String>) {
    let Some(engine) = selection.engine.upgrade() else {
        return;
    };
    let Ok(mut busy) = engine.try_borrow_mut() else {
        run_later(Duration::from_millis(10), move || {
            deliver_read(selection, text)
        });
        return;
    };
    busy.on_selection_read(text, &Focus(MacFocusProbe), &selection);
}

fn deliver_replaced(selection: Selection, ok: bool) {
    let Some(engine) = selection.engine.upgrade() else {
        return;
    };
    let Ok(mut busy) = engine.try_borrow_mut() else {
        run_later(Duration::from_millis(10), move || {
            deliver_replaced(selection, ok)
        });
        return;
    };
    busy.on_selection_replaced(ok, &selection.output);
}

/// What the menu shows when it opens; also remembers the program in front.
pub(super) fn snapshot() -> Option<Snapshot> {
    let front = pulinto_macos::focus::frontmost_bundle_id();
    with_app(|app| {
        app.menu_app = front.clone();
        let app_entry = front.and_then(|id| {
            let policy = app.state.app_policy.read().ok()?;
            Some(FrontApp {
                explicit: policy.explicit_mode(&id),
                effective: policy.mode(&id),
                id,
            })
        });
        Snapshot {
            status: app.status,
            fixed: app.state.conversion_count.load(Ordering::SeqCst),
            app: app_entry,
            rules_error: app.rules_error,
            autostart: support::launch_agent_path(&home()).exists(),
            language: i18n::choice(),
        }
    })
}

/// A menu item was chosen.
pub(super) fn run_command(command: Command) {
    match command {
        Command::Pause | Command::Resume => {
            let paused = command == Command::Pause;
            with_app(|app| {
                if let Some(engine) = &app.engine {
                    if let Ok(mut engine) = engine.try_borrow_mut() {
                        engine.set_paused(paused);
                        app.status = if paused {
                            Status::Paused
                        } else {
                            Status::Working
                        };
                    }
                }
            });
        }
        Command::Restart => restart(),
        Command::AppMode(mode) => set_app_mode(mode),
        Command::OpenRules(file) => open_rules(file),
        Command::OpenRulesFolder => open_path(&crate::paths::data_dir(), false),
        Command::WriteReport => {
            let written = with_app(|app| app.reports.report(None, app.menu_app.as_deref()));
            match written {
                Some(Ok(path)) => println!("Bug report written: {}", path.display()),
                Some(Err(error)) => eprintln!("Report not written: {error}"),
                None => {}
            }
        }
        Command::ToggleAutostart => toggle_autostart(),
        Command::Language(lang) => i18n::choose(lang),
        Command::Permissions => {
            let (accessibility, input) = perm::to_ask(
                perm::accessibility_trusted(false),
                perm::input_monitoring_granted(),
            );
            ui::show_permissions(accessibility, input);
        }
        Command::About => ui::about(),
        Command::Uninstall => uninstall(),
        Command::Quit => ui::quit(),
    }
    ui::refresh();
}

/// The tap is back after the emergency release.
fn restart() {
    let restarted = with_app(|app| {
        let (Some(engine), Some(poster)) = (app.engine.clone(), app.poster.clone()) else {
            return false;
        };
        let Ok(mut busy) = engine.try_borrow_mut() else {
            return false;
        };
        busy.rearm();
        drop(busy);
        match install_tap(&engine, &poster) {
            Ok(tap) => {
                app.tap = Some(tap);
                app.status = Status::Working;
                true
            }
            Err(error) => {
                eprintln!("Restart failed: {error}");
                false
            }
        }
    });
    if restarted == Some(true) {
        println!("The event tap is back");
    }
}

fn set_app_mode(mode: Option<AppMode>) {
    with_app(|app| {
        let Some(id) = app.menu_app.clone() else {
            return;
        };
        let Ok(mut policy) = app.state.app_policy.write() else {
            eprintln!("The application policy is locked");
            return;
        };
        let result = match mode {
            Some(mode) => policy.set_mode(&id, mode),
            None => policy.reset(&id).map(|_| ()),
        };
        match result {
            Ok(()) => println!("PuLinTo for {id}: {}", policy.mode(&id).label()),
            Err(error) => eprintln!("Cannot change the mode for {id}: {error}"),
        }
    });
}

/// Opens a rule file in the text editor; a missing one is created empty
/// (and private) first, so there is something to edit.
fn open_rules(file: RulesFile) {
    let path = file.path();
    if !path.exists() {
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let created = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(&path);
        if let Err(error) = created {
            eprintln!("Cannot create {}: {error}", path.display());
            return;
        }
    }
    open_path(&path, true);
}

/// `open -t` (the text editor) for a file, `open` (Finder) for a folder.
fn open_path(path: &Path, text: bool) {
    let mut command = std::process::Command::new("/usr/bin/open");
    if text {
        command.arg("-t");
    }
    if let Err(error) = command.arg(path).spawn() {
        eprintln!("Cannot open {}: {error}", path.display());
    }
}

fn toggle_autostart() {
    let home = home();
    let path = support::launch_agent_path(&home);
    let result = if path.exists() {
        fs::remove_file(&path).map(|()| "off")
    } else {
        write_launch_agent(&std::env::current_exe().unwrap_or_default(), &home).map(|()| "on")
    };
    match result {
        Ok(state) => println!("Start at login: {state}"),
        Err(error) => eprintln!("Cannot change start at login: {error}"),
    }
}

/// Removes the login item, offers to move the app to the Trash, keeps the
/// rules, quits.
fn uninstall() {
    let executable = std::env::current_exe().unwrap_or_default();
    let bundle = support::app_bundle(&executable);
    let Some(choice) = ui::confirm_uninstall(&crate::paths::data_dir(), bundle.is_some()) else {
        return;
    };
    let plist = support::launch_agent_path(&home());
    match fs::remove_file(&plist) {
        Ok(()) => println!("Start at login removed"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => eprintln!("Cannot remove {}: {error}", plist.display()),
    }
    if let (ui::UninstallChoice::Trash, Some(bundle)) = (choice, bundle) {
        match ui::move_to_trash(&bundle) {
            Ok(()) => println!("PuLinTo moved to the Trash"),
            Err(error) => eprintln!("Cannot move PuLinTo to the Trash: {error}"),
        }
    }
    let _ = std::io::stdout().flush();
    ui::quit();
}
