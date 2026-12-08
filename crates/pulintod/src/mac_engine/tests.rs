//! The engine driven key by key against fakes that record what it does and
//! keep the text an application would show.

use super::*;

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8};
use std::sync::RwLock;

use pulinto_core::autocorrect::AutoCorrectEngine;
use pulinto_core::exceptions::ExceptionManager;
use pulinto_core::layout::{Layout, Level};
use pulinto_data::profile;
use pulinto_input::keymap::{
    position_of_keycode, KEY_BACKSPACE, KEY_ENTER, KEY_ESC, KEY_LEFT, KEY_LEFTALT, KEY_LEFTCTRL,
    KEY_LEFTMETA, KEY_LEFTSHIFT, KEY_SPACE, POSITION_TO_EVDEV_KEYCODE,
};

use crate::hotkeys::{HotkeyConfig, HotkeyStore};
use crate::xwindow::{AppMode, AppPolicy};

const KEY_P: u16 = 25;
const KEY_C: u16 = 46;
const KEY_N: u16 = 49;
const KEY_BACKSLASH: u16 = 43;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Call {
    Type(usize, String),
    Key(u16, bool),
    Select(String),
}

/// An event on its way to the application, behind the tap.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Queued {
    Text(usize, String),
    Key(u16, bool, bool),
}

/// An application with a text field: what passes through the tap or is
/// posted lands in `screen` under the current input source. With `lag` on,
/// what is posted waits in `queue` until [`Screen::drain`], as posted events
/// wait in the system's queue while the tap's callback runs.
struct Screen {
    calls: RefCell<Vec<Call>>,
    text: RefCell<String>,
    layout: RefCell<String>,
    lag: Cell<bool>,
    queue: RefCell<Vec<Queued>>,
}

impl Screen {
    fn on(layout: &str) -> Self {
        Self {
            calls: RefCell::default(),
            text: RefCell::default(),
            layout: RefCell::new(layout.to_string()),
            lag: Cell::new(false),
            queue: RefCell::default(),
        }
    }

    /// The posted events reach the application, in the order posted.
    fn drain(&self) {
        let queue = std::mem::take(&mut *self.queue.borrow_mut());
        for event in queue {
            match event {
                Queued::Text(erase, text) => self.apply_text(erase, &text),
                Queued::Key(code, shift, true) => self.press(code, shift),
                Queued::Key(..) => {}
            }
        }
    }

    fn apply_text(&self, erase: usize, text: &str) {
        let mut screen = self.text.borrow_mut();
        for _ in 0..erase {
            screen.pop();
        }
        screen.push_str(text);
    }

    /// A key press reaching the application.
    fn press(&self, code: u16, shift: bool) {
        let mut text = self.text.borrow_mut();
        match code {
            KEY_BACKSPACE => {
                text.pop();
            }
            KEY_SPACE => text.push(' '),
            KEY_ENTER => text.push('\n'),
            _ => {
                let Some(position) = position_of_keycode(code) else {
                    return;
                };
                let level = if shift {
                    Level::Shifted
                } else {
                    Level::Unshifted
                };
                let layout = Layout::by_id(&self.layout.borrow()).unwrap();
                if let Some(ch) = layout.char_at(position, level) {
                    text.push(ch);
                }
            }
        }
    }

    fn take_calls(&self) -> Vec<Call> {
        std::mem::take(&mut self.calls.borrow_mut())
    }
}

impl MacOutput for Screen {
    fn erase_and_type(&self, erase: usize, text: &str) {
        self.calls
            .borrow_mut()
            .push(Call::Type(erase, text.to_string()));
        if self.lag.get() {
            self.queue
                .borrow_mut()
                .push(Queued::Text(erase, text.to_string()));
        } else {
            self.apply_text(erase, text);
        }
    }

    fn post_key(&self, code: u16, mods: Mods, pressed: bool) {
        self.calls.borrow_mut().push(Call::Key(code, pressed));
        if self.lag.get() {
            self.queue
                .borrow_mut()
                .push(Queued::Key(code, mods.shift, pressed));
        } else if pressed {
            self.press(code, mods.shift);
        }
    }

    fn in_flight(&self) -> bool {
        !self.queue.borrow().is_empty()
    }

    fn select_layout(&self, layout_id: &str) -> bool {
        self.calls
            .borrow_mut()
            .push(Call::Select(layout_id.to_string()));
        *self.layout.borrow_mut() = layout_id.to_string();
        true
    }

    fn current_layout(&self) -> String {
        self.layout.borrow().clone()
    }
}

#[derive(Default)]
struct Focus {
    app: RefCell<Option<String>>,
    secure: Cell<bool>,
}

impl MacFocus for Focus {
    fn app_id(&self) -> Option<String> {
        self.app.borrow().clone()
    }
    fn secure_input(&self) -> bool {
        self.secure.get()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Ask {
    Read,
    Replace(String),
}

/// The application's selection. Requests are only noted; the answers come
/// when the test runs the run loop ([`Desk::run_loop`]).
#[derive(Default)]
struct Selection {
    selected: RefCell<Option<String>>,
    asked: RefCell<Vec<Ask>>,
    replaced: RefCell<Vec<String>>,
}

impl MacSelection for Selection {
    fn request_read(&self) {
        self.asked.borrow_mut().push(Ask::Read);
    }
    fn request_replace(&self, text: &str) {
        self.asked.borrow_mut().push(Ask::Replace(text.to_string()));
    }
}

fn state() -> SwitcherState {
    SwitcherState {
        mode: AtomicU8::new(0),
        auto_enabled: AtomicBool::new(true),
        conversion_count: AtomicU64::new(0),
        exceptions: tokio::sync::Mutex::new(ExceptionManager::default()),
        autocorrect: tokio::sync::Mutex::new(AutoCorrectEngine::new()),
        app_policy: RwLock::new(AppPolicy::default()),
        hotkeys: HotkeyStore::new(&HotkeyConfig::default()),
    }
}

/// A written report: the registry as `Debug` shows it, the application,
/// the selection.
type Report = (String, Option<String>, Option<String>);

thread_local! {
    /// What the report hotkey wrote, one entry per report.
    static REPORTS: RefCell<Vec<Report>> = const { RefCell::new(Vec::new()) };
}

fn report_to_memory(
    registry: &Registry,
    selection: Option<&str>,
    app: Option<&str>,
) -> std::io::Result<std::path::PathBuf> {
    REPORTS.with(|reports| {
        reports.borrow_mut().push((
            format!("{registry:?}"),
            app.map(str::to_string),
            selection.map(str::to_string),
        ))
    });
    Ok(std::path::PathBuf::from("reports.jsonl"))
}

/// The engine, the world around it and the user's hands.
struct Desk {
    engine: MacEngine,
    state: Arc<SwitcherState>,
    screen: Screen,
    focus: Focus,
    selection: Selection,
    mods: Mods,
}

impl Desk {
    fn on(layout: &str) -> Self {
        let state = Arc::new(state());
        let mut profiles = profile::all();
        profile::retain_enabled(&mut profiles, &["us".into(), "ru".into()]);
        let mut engine = MacEngine::new(Arc::clone(&state), profiles, Arc::default());
        engine.report_writer = report_to_memory;
        Self {
            engine,
            state,
            screen: Screen::on(layout),
            focus: Focus::default(),
            selection: Selection::default(),
            mods: Mods::default(),
        }
    }

    fn send(&mut self, code: u16, pressed: bool, autorepeat: bool) -> Verdict {
        let event = KeyIn {
            code,
            pressed,
            autorepeat,
            mods: self.mods,
        };
        let verdict = self
            .engine
            .on_key(&event, &self.screen, &self.focus, &self.selection);
        // The tap posts it again, behind what is still on its way.
        if verdict == Verdict::Requeue {
            self.screen
                .queue
                .borrow_mut()
                .push(Queued::Key(code, self.mods.shift, pressed));
            return verdict;
        }
        if verdict == Verdict::Pass
            && pressed
            && !self.mods.cmd
            && !self.mods.ctrl
            && !self.mods.alt
        {
            self.screen.press(code, self.mods.shift);
        }
        verdict
    }

    /// A modifier goes down or up; the flags follow it, as on a Mac.
    fn modifier(&mut self, code: u16, pressed: bool) -> Verdict {
        match code {
            42 | 54 => self.mods.shift = pressed,
            29 | 97 => self.mods.ctrl = pressed,
            56 | 100 => self.mods.alt = pressed,
            125 | 126 => self.mods.cmd = pressed,
            _ => unreachable!(),
        }
        self.send(code, pressed, false)
    }

    /// Press and release; the verdict on the press.
    fn tap(&mut self, code: u16) -> Verdict {
        let verdict = self.send(code, true, false);
        self.send(code, false, false);
        verdict
    }

    fn option_tap(&mut self) {
        self.modifier(KEY_LEFTALT, true);
        self.modifier(KEY_LEFTALT, false);
    }

    /// Type the keys that give `text` on `layout`, whatever the input source.
    fn keys_of(&mut self, text: &str, layout: &str) {
        let layout = Layout::by_id(layout).unwrap();
        for ch in text.chars() {
            if ch == ' ' {
                self.tap(KEY_SPACE);
                continue;
            }
            let (position, level) = layout.position_of(ch).unwrap();
            self.mods.shift = level == Level::Shifted;
            self.tap(POSITION_TO_EVDEV_KEYCODE[position]);
            self.mods.shift = false;
        }
    }

    /// The main run loop gets to the selection requests: each is answered
    /// with what the application has, a replacement as done.
    fn run_loop(&mut self) {
        loop {
            let asked = std::mem::take(&mut *self.selection.asked.borrow_mut());
            if asked.is_empty() {
                return;
            }
            for ask in asked {
                match ask {
                    Ask::Read => {
                        let text = self.selection.selected.borrow().clone();
                        self.engine
                            .on_selection_read(text, &self.focus, &self.selection);
                    }
                    Ask::Replace(text) => {
                        self.selection.replaced.borrow_mut().push(text);
                        // Like Accessibility and ⌘V: the caret ends after it.
                        *self.selection.selected.borrow_mut() = None;
                        self.engine.on_selection_replaced(true, &self.screen);
                    }
                }
            }
        }
    }

    fn text(&self) -> String {
        self.screen.text.borrow().clone()
    }
}

fn typed(text: &str) -> Call {
    Call::Type(text.chars().count(), text.to_string())
}

/// At 5 ms a key the replacement has not yet overtaken reaches the tap; it
/// goes behind the posted text and the delimiter, in the order typed.
#[test]
fn keys_typed_during_a_replacement_land_after_its_delimiter_in_order() {
    let mut desk = Desk::on("us");
    desk.screen.lag.set(true);
    desk.keys_of("ghbdtn", "us");
    assert_eq!(desk.send(KEY_SPACE, true, false), Verdict::Swallow);
    // The replacement is still on its way: the space's release and the next
    // word go behind it, the word still read by the engine.
    assert_eq!(desk.send(KEY_SPACE, false, false), Verdict::Requeue);
    desk.keys_of("готово", "ru");
    assert_eq!(desk.text(), "ghbdtn");
    desk.screen.drain();
    assert_eq!(desk.text(), "привет готово");
    // Everything has arrived: the next delimiter passes as usual.
    assert_eq!(desk.send(KEY_SPACE, true, false), Verdict::Pass);
    assert_eq!(desk.text(), "привет готово ");
}

#[test]
fn a_word_typed_on_the_wrong_layout_is_replaced_before_its_space() {
    let mut desk = Desk::on("us");
    desk.keys_of("ghbdtn", "us");
    assert!(desk.screen.take_calls().is_empty());
    let verdict = desk.send(KEY_SPACE, true, false);
    assert_eq!(verdict, Verdict::Swallow);
    assert_eq!(
        desk.screen.take_calls(),
        vec![
            Call::Type(6, "привет".into()),
            // The whole replacement is posted before the input source is
            // switched: nothing typed meanwhile gets between them.
            Call::Key(KEY_SPACE, true),
            Call::Select("ru".into()),
        ]
    );
    // The physical release goes to the application after the posted press.
    assert_eq!(desk.send(KEY_SPACE, false, false), Verdict::Pass);
    assert_eq!(desk.text(), "привет ");
}

#[test]
fn a_word_in_its_own_layout_passes_with_its_delimiter() {
    let mut desk = Desk::on("us");
    desk.keys_of("hello", "us");
    assert_eq!(desk.send(KEY_SPACE, true, false), Verdict::Pass);
    assert!(desk.screen.take_calls().is_empty());
}

/// A mark that ends the word goes in with it as the character the target
/// layout means: `/` after `ghbdtn` is the Russian full stop.
#[test]
fn a_mark_that_ends_the_word_is_typed_with_it() {
    let mut desk = Desk::on("us");
    desk.keys_of("ghbdtn", "us");
    let slash = POSITION_TO_EVDEV_KEYCODE[Layout::by_id("us").unwrap().position_of('/').unwrap().0];
    assert_eq!(desk.send(slash, true, false), Verdict::Swallow);
    assert_eq!(desk.send(slash, false, false), Verdict::Swallow);
    assert_eq!(desk.text(), "привет.");
}

/// 300 words without a pause, Russian and English mixed, each typed with the
/// keys of its own language whatever the input source: the text in the field
/// is exactly the words meant.
#[test]
fn three_hundred_words_typed_fast_come_out_as_meant() {
    const RUSSIAN: &[&str] = &[
        "привет",
        "работа",
        "сегодня",
        "человек",
        "говорить",
        "вопрос",
        "деньги",
        "конечно",
        "хорошо",
        "спасибо",
        "пожалуйста",
        "компьютер",
        "программа",
        "готово",
        "решение",
    ];
    const ENGLISH: &[&str] = &[
        "hello",
        "world",
        "people",
        "computer",
        "because",
        "between",
        "something",
        "government",
        "important",
        "children",
        "question",
        "language",
    ];
    let mut desk = Desk::on("us");
    let mut expected = String::new();
    let mut seed: u32 = 7;
    for _ in 0..300 {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let pick = (seed >> 16) as usize;
        let (word, layout) = if pick % 2 == 0 {
            (RUSSIAN[pick / 2 % RUSSIAN.len()], "ru")
        } else {
            (ENGLISH[pick / 2 % ENGLISH.len()], "us")
        };
        desk.keys_of(word, layout);
        desk.tap(KEY_SPACE);
        expected.push_str(word);
        expected.push(' ');
    }
    assert_eq!(desk.text(), expected);
}

#[test]
fn option_converts_the_word_being_typed_and_again_cycles_it() {
    let mut desk = Desk::on("us");
    desk.keys_of("ghbdtn", "us");
    desk.option_tap();
    assert_eq!(
        desk.screen.take_calls(),
        vec![typed("привет"), Call::Select("ru".into())]
    );
    desk.option_tap();
    assert_eq!(
        desk.screen.take_calls(),
        vec![typed("ghbdtn"), Call::Select("us".into())]
    );
    assert_eq!(desk.text(), "ghbdtn");
}

#[test]
fn option_after_the_space_takes_back_the_replacement_and_again_restores_it() {
    let mut desk = Desk::on("us");
    desk.keys_of("ghbdtn ", "us");
    desk.screen.take_calls();
    desk.option_tap();
    assert_eq!(
        desk.screen.take_calls(),
        vec![typed("ghbdtn "), Call::Select("us".into())]
    );
    desk.option_tap();
    assert_eq!(
        desk.screen.take_calls(),
        vec![typed("привет "), Call::Select("ru".into())]
    );
    assert_eq!(desk.text(), "привет ");
}

#[test]
fn option_with_nothing_typed_converts_the_selection_and_again_cycles_it() {
    let mut desk = Desk::on("us");
    *desk.selection.selected.borrow_mut() = Some("ghbdtn".into());
    desk.option_tap();
    // Nothing happens inside the key: the selection is asked for.
    assert_eq!(*desk.selection.asked.borrow(), vec![Ask::Read]);
    assert!(desk.screen.take_calls().is_empty());
    desk.run_loop();
    assert_eq!(
        *desk.selection.replaced.borrow(),
        vec!["привет".to_string()]
    );
    assert_eq!(desk.screen.take_calls(), vec![Call::Select("ru".into())]);
    // The new text is under the caret, no longer selected.
    desk.option_tap();
    assert_eq!(
        desk.screen.take_calls(),
        vec![typed("ghbdtn"), Call::Select("us".into())]
    );
}

#[test]
fn option_in_a_combination_is_not_a_tap() {
    let mut desk = Desk::on("us");
    desk.keys_of("ghbdtn", "us");
    // Whatever a tap would act on is there.
    *desk.selection.selected.borrow_mut() = Some("ghbdtn".into());
    // Option+letter: a special character, the word is over.
    desk.modifier(KEY_LEFTALT, true);
    desk.tap(KEY_C);
    desk.modifier(KEY_LEFTALT, false);
    // Option, then Shift.
    desk.modifier(KEY_LEFTALT, true);
    desk.modifier(KEY_LEFTSHIFT, true);
    desk.modifier(KEY_LEFTSHIFT, false);
    desk.modifier(KEY_LEFTALT, false);
    assert!(desk.screen.take_calls().is_empty());
    assert!(desk.selection.asked.borrow().is_empty());
}

/// Shift+Option is the Apple set's Shift+Pause: the selection only, even with
/// a word being typed.
#[test]
fn shift_option_converts_only_the_selection() {
    let mut desk = Desk::on("us");
    desk.keys_of("ghbdtn", "us");
    *desk.selection.selected.borrow_mut() = Some("руддщ".into());
    desk.modifier(KEY_LEFTSHIFT, true);
    desk.option_tap();
    desk.modifier(KEY_LEFTSHIFT, false);
    desk.run_loop();
    assert_eq!(*desk.selection.replaced.borrow(), vec!["hello".to_string()]);
    assert_eq!(desk.screen.take_calls(), vec![Call::Select("us".into())]);
    // The word being typed went with the selection: the space keeps it.
    assert_eq!(desk.send(KEY_SPACE, true, false), Verdict::Pass);
    assert!(desk.screen.take_calls().is_empty());
}

/// The selection answers after keys have been typed: they went through as
/// usual, and the stale answer converts nothing.
#[test]
fn keys_typed_before_the_selection_answers_win_over_it() {
    let mut desk = Desk::on("us");
    *desk.selection.selected.borrow_mut() = Some("ghbdtn".into());
    desk.option_tap();
    desk.keys_of("ghbdtn ", "us");
    assert_eq!(desk.screen.take_calls()[0], Call::Type(6, "привет".into()));
    desk.run_loop();
    assert!(desk.selection.replaced.borrow().is_empty());
    assert!(desk.screen.take_calls().is_empty());

    // Typed while the replacement was under way: the text went in, but the
    // input source and the cycle are not taken from it.
    let mut desk = Desk::on("us");
    *desk.selection.selected.borrow_mut() = Some("ghbdtn".into());
    desk.option_tap();
    let asked = std::mem::take(&mut *desk.selection.asked.borrow_mut());
    assert_eq!(asked, vec![Ask::Read]);
    desk.engine
        .on_selection_read(Some("ghbdtn".into()), &desk.focus, &desk.selection);
    assert_eq!(
        *desk.selection.asked.borrow(),
        vec![Ask::Replace("привет".into())]
    );
    desk.tap(KEY_SPACE);
    desk.run_loop();
    assert!(desk.screen.take_calls().is_empty());
    desk.option_tap();
    // No cycle of the selection: the tap asks for a selection anew.
    assert_eq!(*desk.selection.asked.borrow(), vec![Ask::Read]);
    assert!(desk.screen.take_calls().is_empty());
}

/// Nothing selected: the answer is `None`, nothing happens, and the next
/// tap works as usual.
#[test]
fn no_selection_converts_nothing_and_frees_the_hotkey() {
    let mut desk = Desk::on("us");
    desk.option_tap();
    desk.run_loop();
    assert!(desk.selection.replaced.borrow().is_empty());
    assert!(desk.screen.take_calls().is_empty());
    *desk.selection.selected.borrow_mut() = Some("руддщ".into());
    desk.option_tap();
    desk.run_loop();
    assert_eq!(*desk.selection.replaced.borrow(), vec!["hello".to_string()]);
}

/// A second tap while the first request is still unanswered waits for it.
#[test]
fn a_tap_during_a_selection_request_asks_nothing_more() {
    let mut desk = Desk::on("us");
    *desk.selection.selected.borrow_mut() = Some("ghbdtn".into());
    desk.option_tap();
    desk.option_tap();
    assert_eq!(*desk.selection.asked.borrow(), vec![Ask::Read]);
    desk.run_loop();
    assert_eq!(
        *desk.selection.replaced.borrow(),
        vec!["привет".to_string()]
    );
}

#[test]
fn secure_input_passes_everything_and_keeps_nothing() {
    let mut desk = Desk::on("us");
    desk.focus.secure.set(true);
    desk.keys_of("ghbdtn", "us");
    assert_eq!(desk.send(KEY_SPACE, true, false), Verdict::Pass);
    desk.option_tap();
    desk.focus.secure.set(false);
    // Nothing of the password is left to convert.
    desk.option_tap();
    assert_eq!(desk.send(KEY_SPACE, true, false), Verdict::Pass);
    assert!(desk.screen.take_calls().is_empty());
    // The empty password field: a tap asks for the selection, nothing more.
    desk.run_loop();
    assert!(desk.selection.replaced.borrow().is_empty());
}

#[test]
fn an_application_turned_off_gets_every_key_and_no_hotkey() {
    let mut desk = Desk::on("us");
    desk.state
        .app_policy
        .write()
        .unwrap()
        .set_mode("com.apple.TextEdit", AppMode::Off)
        .unwrap();
    *desk.focus.app.borrow_mut() = Some("com.apple.textedit".into());
    desk.keys_of("ghbdtn", "us");
    assert_eq!(desk.send(KEY_SPACE, true, false), Verdict::Pass);
    *desk.selection.selected.borrow_mut() = Some("ghbdtn".into());
    desk.option_tap();
    assert!(desk.screen.take_calls().is_empty());
    assert!(desk.selection.asked.borrow().is_empty());
}

#[test]
fn a_manual_application_converts_only_on_the_key() {
    let mut desk = Desk::on("us");
    *desk.focus.app.borrow_mut() = Some("com.apple.terminal".into());
    desk.keys_of("ghbdtn", "us");
    assert_eq!(desk.send(KEY_SPACE, true, false), Verdict::Pass);
    desk.send(KEY_SPACE, false, false);
    assert!(desk.screen.take_calls().is_empty());
    desk.option_tap();
    assert_eq!(
        desk.screen.take_calls(),
        vec![typed("привет "), Call::Select("ru".into())]
    );
}

#[test]
fn paused_the_engine_only_passes() {
    let mut desk = Desk::on("us");
    desk.engine.set_paused(true);
    desk.keys_of("ghbdtn", "us");
    assert_eq!(desk.send(KEY_SPACE, true, false), Verdict::Pass);
    desk.option_tap();
    assert!(desk.screen.take_calls().is_empty());
    desk.engine.set_paused(false);
    desk.keys_of("ghbdtn ", "us");
    assert_eq!(desk.screen.take_calls()[0], Call::Type(6, "привет".into()));
}

/// A click, an arrow, a Cmd shortcut or a held key: the word on screen is no
/// longer the one buffered, and nothing is replaced at the space.
#[test]
fn the_word_ends_unreplaced_at_a_click_an_arrow_a_command_or_a_repeat() {
    let mut desk = Desk::on("us");
    desk.keys_of("ghbdtn", "us");
    desk.engine.on_pointer();
    desk.tap(KEY_SPACE);

    desk.keys_of("ghbdtn", "us");
    desk.tap(KEY_LEFT);
    desk.tap(KEY_SPACE);

    desk.keys_of("ghbdtn", "us");
    desk.modifier(KEY_LEFTMETA, true);
    desk.tap(KEY_C);
    desk.modifier(KEY_LEFTMETA, false);
    desk.tap(KEY_SPACE);

    desk.keys_of("ghbdtn", "us");
    assert_eq!(desk.send(KEY_N, true, true), Verdict::Pass);
    desk.send(KEY_N, false, false);
    desk.tap(KEY_SPACE);

    assert!(desk.screen.take_calls().is_empty());
}

#[test]
fn backspace_esc_enter_together_release_the_tap() {
    let mut desk = Desk::on("us");
    assert!(!desk.engine.released());
    desk.send(KEY_BACKSPACE, true, false);
    desk.send(KEY_ESC, true, false);
    assert_eq!(desk.send(KEY_ENTER, true, false), Verdict::Pass);
    assert!(desk.engine.released());
    desk.keys_of("ghbdtn", "us");
    assert_eq!(desk.send(KEY_SPACE, true, false), Verdict::Pass);
    assert!(desk.screen.take_calls().is_empty());
    desk.engine.rearm();
    assert!(!desk.engine.released());
}

#[test]
fn ctrl_option_backslash_reports_the_last_eight_decisions() {
    let mut desk = Desk::on("us");
    *desk.focus.app.borrow_mut() = Some("com.apple.textedit".into());
    for _ in 0..5 {
        desk.keys_of("ghbdtn ", "us");
        desk.keys_of("hello ", "us");
    }
    desk.modifier(KEY_LEFTCTRL, true);
    desk.modifier(KEY_LEFTALT, true);
    assert_eq!(desk.send(KEY_BACKSLASH, true, false), Verdict::Swallow);
    assert_eq!(desk.send(KEY_BACKSLASH, false, false), Verdict::Swallow);
    desk.modifier(KEY_LEFTALT, false);
    desk.modifier(KEY_LEFTCTRL, false);
    // The report waits for the selection, which names the word.
    assert!(REPORTS.with(|reports| reports.borrow().is_empty()));
    *desk.selection.selected.borrow_mut() = Some("привет".into());
    desk.run_loop();
    let reports = REPORTS.with(|reports| reports.borrow().clone());
    assert_eq!(reports.len(), 1);
    let (registry, app, selection) = &reports[0];
    assert_eq!(registry.matches("Observed {").count(), 8);
    assert_eq!(app.as_deref(), Some("com.apple.textedit"));
    assert_eq!(selection.as_deref(), Some("привет"));
    // The selection was only read, not converted.
    assert!(desk.selection.replaced.borrow().is_empty());
}

#[test]
fn ctrl_option_p_cycles_the_mode_of_the_application() {
    let mut desk = Desk::on("us");
    *desk.focus.app.borrow_mut() = Some("com.apple.textedit".into());
    desk.modifier(KEY_LEFTCTRL, true);
    desk.modifier(KEY_LEFTALT, true);
    assert_eq!(desk.send(KEY_P, true, false), Verdict::Swallow);
    assert_eq!(desk.send(KEY_P, false, false), Verdict::Swallow);
    desk.modifier(KEY_LEFTALT, false);
    desk.modifier(KEY_LEFTCTRL, false);
    let mode = desk
        .state
        .app_policy
        .read()
        .unwrap()
        .decision("com.apple.textedit")
        .mode;
    assert_eq!(mode, AppMode::Manual);
}

/// A password field that comes up while the selection is being read gets
/// nothing pasted into it.
#[test]
fn a_secure_field_appearing_before_the_selection_answers_gets_no_replacement() {
    let mut desk = Desk::on("us");
    *desk.selection.selected.borrow_mut() = Some("ghbdtn".into());
    desk.option_tap();
    assert_eq!(*desk.selection.asked.borrow(), vec![Ask::Read]);
    desk.focus.secure.set(true);
    desk.run_loop();
    assert!(desk.selection.replaced.borrow().is_empty());
    assert!(desk.screen.take_calls().is_empty());
}

/// Set by the parent test for the child process it starts.
const MAC_VARIANT_CHILD: &str = "PULINTO_TEST_RU_MAC_CHILD";

/// On the Mac's own "Russian" input source the delimiter is the `ru(mac)`
/// character of its key. `use_variants` is process-wide, so the run with
/// `ru(mac)` goes into a child process: no test alongside sees the variant.
#[test]
fn the_russian_mac_variant_gives_the_delimiter_its_own_character() {
    const NAME: &str =
        "mac_engine::tests::the_russian_mac_variant_gives_the_delimiter_its_own_character";
    const KEY_7: u16 = 8;
    if std::env::var_os(MAC_VARIANT_CHILD).is_some() {
        pulinto_core::layout::use_variants([("ru", "mac")]);
        // Profiles take their tables when built: after the variants, as on start-up.
        let mut desk = Desk::on("us");
        desk.keys_of("ghbdtn", "us");
        desk.mods.shift = true;
        assert_eq!(desk.send(KEY_7, true, false), Verdict::Swallow);
        let mac = Layout::lookup("ru", "mac").unwrap();
        let expected = mac
            .char_at(position_of_keycode(KEY_7).unwrap(), Level::Shifted)
            .unwrap();
        assert_eq!(
            desk.screen.take_calls()[0],
            Call::Type(6, format!("привет{expected}"))
        );
        return;
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([NAME, "--exact", "--test-threads=1"])
        .env(MAC_VARIANT_CHILD, "1")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "child run failed:\n{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// A fresh directory for one test's rule files.
fn rules_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "pulinto-mac-rules-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The stand removes a rules file it created; the reload then reads none.
#[test]
fn a_deleted_never_file_reads_as_no_rule() {
    let dir = rules_dir("never");
    std::fs::write(dir.join("never.txt"), "ghbdtn\n").unwrap();
    let mut desk = Desk::on("us");
    // What the menu bar program does when a rules file changes.
    *desk.state.exceptions.blocking_lock() = ExceptionManager::with_data_dir(dir.clone());
    desk.keys_of("ghbdtn", "us");
    assert_eq!(desk.tap(KEY_SPACE), Verdict::Pass);
    assert_eq!(desk.text(), "ghbdtn ");

    std::fs::remove_file(dir.join("never.txt")).unwrap();
    *desk.state.exceptions.blocking_lock() = ExceptionManager::with_data_dir(dir.clone());
    desk.keys_of("ghbdtn", "us");
    assert_eq!(desk.tap(KEY_SPACE), Verdict::Swallow);
    assert_eq!(desk.text(), "ghbdtn привет ");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The menu bar program's seam: the stamps of the rule files, `changed`, and
/// the reload of what changed. A removed file is a change, and after the
/// reload its rule is gone.
#[test]
fn a_removed_rules_file_is_seen_as_changed_and_its_rule_stops() {
    use crate::macos::rules::{self, RulesFile};
    let dir = rules_dir("stamps");
    let stamps_of = |dir: &std::path::Path| {
        RulesFile::ALL
            .iter()
            .map(|file| rules::stamp(&dir.join(file.file_name())))
            .collect::<Vec<_>>()
    };
    std::fs::write(dir.join(RulesFile::Never.file_name()), "ghbdtn\n").unwrap();
    let before = stamps_of(&dir);
    let mut desk = Desk::on("us");
    *desk.state.exceptions.blocking_lock() = ExceptionManager::with_data_dir(dir.clone());
    desk.keys_of("ghbdtn", "us");
    assert_eq!(desk.tap(KEY_SPACE), Verdict::Pass);

    std::fs::remove_file(dir.join(RulesFile::Never.file_name())).unwrap();
    let changed = rules::changed(&before, &stamps_of(&dir));
    let files: Vec<RulesFile> = changed.iter().map(|&index| RulesFile::ALL[index]).collect();
    assert_eq!(files, vec![RulesFile::Never]);
    for file in files {
        if matches!(file, RulesFile::Never | RulesFile::Always) {
            *desk.state.exceptions.blocking_lock() = ExceptionManager::with_data_dir(dir.clone());
        }
    }
    desk.keys_of("ghbdtn", "us");
    assert_eq!(desk.tap(KEY_SPACE), Verdict::Swallow);
    assert_eq!(desk.text(), "ghbdtn привет ");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_application_off_leaves_the_others_on_and_a_deleted_list_turns_it_on() {
    let dir = rules_dir("apps-off");
    std::fs::write(dir.join("excluded-apps.txt"), "com.apple.textedit\n").unwrap();
    let mut desk = Desk::on("us");
    *desk.state.app_policy.write().unwrap() = AppPolicy::with_data_dir(dir.clone());
    *desk.focus.app.borrow_mut() = Some("com.apple.textedit".into());
    desk.keys_of("ghbdtn", "us");
    assert_eq!(desk.tap(KEY_SPACE), Verdict::Pass);

    // Script Editor is in front now.
    *desk.focus.app.borrow_mut() = Some("com.apple.scripteditor2".into());
    desk.keys_of("ghbdtn", "us");
    assert_eq!(desk.tap(KEY_SPACE), Verdict::Swallow);
    assert_eq!(desk.text(), "ghbdtn привет ");

    std::fs::remove_file(dir.join("excluded-apps.txt")).unwrap();
    *desk.state.app_policy.write().unwrap() = AppPolicy::with_data_dir(dir.clone());
    *desk.focus.app.borrow_mut() = Some("com.apple.textedit".into());
    *desk.screen.layout.borrow_mut() = "us".into();
    desk.keys_of("dthcbz", "us");
    assert_eq!(desk.tap(KEY_SPACE), Verdict::Swallow);
    assert_eq!(desk.text(), "ghbdtn привет версия ");
    let _ = std::fs::remove_dir_all(&dir);
}

/// What failed rows 15 and 16 of the first Catalina stand: the undo of a
/// replacement leaves that word alone for the rest of the session, whatever
/// the rules say; another word is still replaced.
#[test]
fn a_word_whose_replacement_was_undone_stays_as_typed_for_the_session() {
    let mut desk = Desk::on("us");
    desk.keys_of("ghbdtn", "us");
    desk.tap(KEY_SPACE);
    desk.option_tap();
    assert_eq!(desk.text(), "ghbdtn ");
    *desk.screen.layout.borrow_mut() = "us".into();
    desk.keys_of("ghbdtn", "us");
    assert_eq!(desk.tap(KEY_SPACE), Verdict::Pass);
    desk.keys_of("cbcntvf", "us");
    assert_eq!(desk.tap(KEY_SPACE), Verdict::Swallow);
    assert_eq!(desk.text(), "ghbdtn ghbdtn система ");
}

/// Type `phrase` the way a person does: every word as the keys of its own
/// language, on whatever input source is current — the engine switches it.
fn type_like_a_person(desk: &mut Desk, phrase: &str) {
    for word in phrase.split(' ') {
        let own = if word.chars().any(|ch| ch.is_ascii_alphabetic()) { "us" } else { "ru" };
        desk.keys_of(word, own);
        desk.tap(KEY_SPACE);
    }
}

/// After English words the input source is ABC, and the Russian words that
/// follow come out in Latin. One the English list knows only as noise
/// (`tot` 11 against `еще` 6 544, `dct` against `все`) is still fixed:
/// agreeing context does not outweigh a reading hundreds of times more common.
#[test]
fn russian_words_after_english_ones_are_fixed_despite_english_list_noise() {
    let mut desk = Desk::on("us");
    type_like_a_person(&mut desk, "hello world еще здесь");
    assert_eq!(desk.text(), "hello world еще здесь ");
    let mut desk = Desk::on("us");
    type_like_a_person(&mut desk, "hello world все тех людей");
    assert_eq!(desk.text(), "hello world все тех людей ");
}

/// `рук` alone is `her` by frequency, a verdict the next word may take back:
/// a Russian word after it brings it back with it, as on Linux.
#[test]
fn a_word_converted_by_frequency_alone_comes_back_with_the_next_one() {
    let mut desk = Desk::on("ru");
    type_like_a_person(&mut desk, "рук");
    assert_eq!(desk.text(), "her ");
    // The source is ABC now; `нет` comes in Latin and takes `рук` back.
    type_like_a_person(&mut desk, "нет");
    assert_eq!(desk.text(), "рук нет ");
}

/// Short Russian words typed in Latin before a fixed word go with it, even
/// those the English list holds as noise (`ns` for `ты`, `vs` for `мы`), and
/// a capital letter that starts a Russian sentence (`С`).
#[test]
fn short_russian_words_go_with_the_fixed_word_after_them() {
    let mut desk = Desk::on("us");
    type_like_a_person(&mut desk, "ok да ты прав");
    assert_eq!(desk.text(), "ok да ты прав ");
    let mut desk = Desk::on("us");
    type_like_a_person(&mut desk, "hello и мы все");
    assert_eq!(desk.text(), "hello и мы все ");
    let mut desk = Desk::on("us");
    type_like_a_person(&mut desk, "it works С Бухгалтерией");
    assert_eq!(desk.text(), "it works С Бухгалтерией ");
}

/// `"Черный` typed on us arrives as `@Xthysq`: the quote key is the same on
/// both layouts and moves with the word.
#[test]
fn a_quote_opened_on_the_wrong_layout_moves_with_the_word() {
    const KEY_2: u16 = 3;
    let mut desk = Desk::on("us");
    desk.mods.shift = true;
    desk.tap(KEY_2);
    desk.mods.shift = false;
    desk.keys_of("ghbdtn", "us");
    desk.send(KEY_SPACE, true, false);
    assert_eq!(desk.screen.take_calls()[0], Call::Type(7, "\"привет".into()));
}

#[test]
fn a_quote_taken_back_by_backspace_stays_taken_back() {
    const KEY_2: u16 = 3;
    let mut desk = Desk::on("us");
    desk.mods.shift = true;
    desk.tap(KEY_2);
    desk.mods.shift = false;
    desk.send(KEY_BACKSPACE, true, false);
    desk.keys_of("ghbdtn", "us");
    desk.send(KEY_SPACE, true, false);
    assert_eq!(desk.screen.take_calls()[0], Call::Type(6, "привет".into()));
}

/// A mention stays a mention: the word after `@` is not converted.
#[test]
fn an_at_sign_before_a_word_that_stays_is_left_alone() {
    const KEY_2: u16 = 3;
    let mut desk = Desk::on("us");
    desk.mods.shift = true;
    desk.tap(KEY_2);
    desk.mods.shift = false;
    desk.keys_of("hello", "us");
    desk.send(KEY_SPACE, true, false);
    assert!(desk.screen.take_calls().is_empty());
}
