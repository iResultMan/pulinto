//! The macOS engine: the word, the decision and the replacement, run inside
//! the event tap's callback on the main thread.
//!
//! Platform-neutral on purpose: keys arrive evdev-numbered, and everything
//! the engine does to the world goes through [`MacOutput`], [`MacFocus`] and
//! [`MacSelection`], so the whole behaviour is tested on Linux with fakes.
//!
//! The decision is the one the grab engine takes (`word_decision`); what
//! differs is the delivery. A Mac can type Unicode directly, so every
//! replacement follows the X11 path of the grab engine: erase, type the
//! decided text with the delimiter's character, switch the input source. The
//! delimiter is swallowed while the word is judged and posted again after the
//! replacement, so the application never sees it first.
//!
//! The log carries counts, layouts and stages, never the text typed: the only
//! place words go is the report the user asks for.

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use pulinto_core::cascade::{self, LanguageProfile};
use pulinto_core::layout::{self, Layout, Level};
use pulinto_data::profile::{self, Profile};
use pulinto_input::keymap::{
    position_of_keycode, APPLE_VENDOR_ID, KEY_BACKSPACE, KEY_CAPSLOCK, KEY_ENTER, KEY_ESC,
    KEY_KPENTER, KEY_LEFTSHIFT, KEY_MINUS, KEY_SPACE, KEY_TAB,
};
use pulinto_layout::{LayoutController, LayoutError};

use crate::hotkeys::{Action, TapRelease, TapTracker};
use crate::replace::{self, Fix, Learning, SelectionFix, WordDelimiter};
use crate::report::{Observed, Registry};
use crate::scanword::{self, KeyRole, ScanWord};
use crate::word_decision::{self, Context, ShortWordBehind, WordInput, WordOutcome};
use crate::xwindow::AppMode;
use crate::SwitcherState;

/// Modifier flags as the tap reports them with every event.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub cmd: bool,
    pub caps: bool,
}

/// One key transition, evdev-numbered. A modifier comes as a press or a
/// release of its own code, with `mods` already reflecting it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyIn {
    pub code: u16,
    pub pressed: bool,
    pub autorepeat: bool,
    pub mods: Mods,
}

/// What the tap does with the event it handed over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    Swallow,
    /// Pass it, but behind the events the engine posted that have not yet
    /// gone through the tap: the tap swallows it and posts a copy.
    Requeue,
}

/// What the engine may do to the world.
pub trait MacOutput {
    /// Backspace `erase` times, then `text` as Unicode.
    fn erase_and_type(&self, erase: usize, text: &str);
    /// Post a key the engine swallowed (a held delimiter).
    fn post_key(&self, code: u16, mods: Mods, pressed: bool);
    /// Select the input source of a layout id (`us`, `ru`); true = confirmed.
    fn select_layout(&self, layout_id: &str) -> bool;
    /// Layout id of the current input source, empty when unknown.
    fn current_layout(&self) -> String;
    /// Events posted earlier have not all come through the tap yet: a key
    /// passed now would reach the application before them.
    fn in_flight(&self) -> bool;
}

/// The focused application, as the per-application rules key it.
pub trait MacFocus {
    /// Bundle id in lower case.
    fn app_id(&self) -> Option<String>;
    /// Secure keyboard entry (a password field) is on.
    fn secure_input(&self) -> bool;
}

/// The selected text of the focused application. Both requests answer
/// later, on the main run loop, through [`MacEngine::on_selection_read`] and
/// [`MacEngine::on_selection_replaced`]; never inside the call.
pub trait MacSelection {
    fn request_read(&self);
    fn request_replace(&self, text: &str);
}

/// A selection request whose answer has not come yet.
enum Pending {
    /// Convert what is selected, unless keys were typed since `generation`.
    Convert { generation: u64 },
    /// The report waits for the selection to name the word.
    Report { app: Option<String> },
    /// The selection `text` (read in `from`'s layout) is being replaced by
    /// `target`, `to`'s reading of it.
    Replace {
        generation: u64,
        text: String,
        target: String,
        from: usize,
        to: usize,
    },
}

/// Writes the report file; [`Registry::report`] outside the tests.
pub type ReportWriter =
    fn(&Registry, Option<&str>, Option<&str>) -> std::io::Result<std::path::PathBuf>;

const SHIFT: [u16; 2] = [42, 54];
const CTRL: [u16; 2] = [29, 97];
const ALT: [u16; 2] = [56, 100];
const META: [u16; 2] = [125, 126];

/// An Apple keyboard has no Pause: the Apple set's Pause bindings are reached
/// by tapping Option (`Shift+Pause` is `Shift`, then an Option tap).
const KEY_PAUSE: u16 = 119;

/// Home, Up, Page Up, Left, Right, End, Down, Page Down, Insert, Forward Delete.
const NAVIGATION: std::ops::RangeInclusive<u16> = 102..=111;

/// How long the last replacement is trusted for the Option cycle: the engine
/// does not see the focus change, and a stale snapshot would erase text in
/// the window the user has moved to.
const BLIND_TRUST: Duration = Duration::from_secs(5);

pub struct MacEngine {
    state: Arc<SwitcherState>,
    profiles: Vec<Profile>,
    reports: Arc<Registry>,
    pub report_writer: ReportWriter,
    learning: Learning,
    word: ScanWord,
    context: Context,
    tap: TapTracker,
    /// The Option tap candidate went down with Shift held.
    tap_with_shift: bool,
    /// Mouse clicks so far: a click while Option is held is no tap.
    clicks: u64,
    /// Keys whose press was swallowed and whose release must be too.
    swallowed: Vec<u16>,
    /// Backspace, Esc, Enter held right now.
    panic_down: [bool; 3],
    paused: bool,
    released: bool,
    /// Secure input was on at the last key: its entry is logged once.
    secure: bool,
    pending: Option<Pending>,
    /// Counts what moves the caret or retires a selection (a key press, a
    /// click): an answer about the selection asked for before is stale.
    generation: u64,
}

impl MacEngine {
    pub fn new(state: Arc<SwitcherState>, profiles: Vec<Profile>, reports: Arc<Registry>) -> Self {
        Self {
            state,
            profiles,
            reports,
            report_writer: Registry::report,
            learning: Learning::default(),
            word: ScanWord::default(),
            context: Context::default(),
            tap: TapTracker::default(),
            tap_with_shift: false,
            clicks: 0,
            swallowed: Vec::new(),
            panic_down: [false; 3],
            paused: false,
            released: false,
            secure: false,
            pending: None,
            generation: 0,
        }
    }

    /// One key from the tap, on the main thread; the replacement, if any, is
    /// posted before this returns. While posted events are still on their
    /// way, a key that would pass is requeued behind them instead.
    pub fn on_key(
        &mut self,
        ev: &KeyIn,
        out: &dyn MacOutput,
        focus: &dyn MacFocus,
        sel: &dyn MacSelection,
    ) -> Verdict {
        if self.released {
            return Verdict::Pass;
        }
        if self.emergency(ev) {
            eprintln!("Backspace+Esc+Enter: the keyboard is released until PuLinTo is restarted from the menu");
            self.forget();
            self.released = true;
            return Verdict::Pass;
        }
        // The release (or repeat) of a key whose press went no further.
        if let Some(index) = self.swallowed.iter().position(|code| *code == ev.code) {
            if !ev.pressed {
                self.swallowed.remove(index);
                return Verdict::Swallow;
            }
            if ev.autorepeat {
                return Verdict::Swallow;
            }
            // A new press after a lost release: the mark is stale.
            self.swallowed.remove(index);
        }
        if focus.secure_input() {
            // Straight to the log (the diag sink is silenced there), once per
            // entry, and never with what is typed.
            if !self.secure {
                eprintln!("Entered secure input: keys pass untouched until it is off");
                self.secure = true;
            }
            self.forget();
            return Verdict::Pass;
        }
        self.secure = false;
        let verdict = self.judge(ev, out, focus, sel);
        // A key let through now would overtake the replacement still on its
        // way and land before its delimiter, or be erased by it.
        if verdict == Verdict::Pass && out.in_flight() {
            return Verdict::Requeue;
        }
        verdict
    }

    /// The verdict on a key once secure input and the emergency are ruled out.
    fn judge(
        &mut self,
        ev: &KeyIn,
        out: &dyn MacOutput,
        focus: &dyn MacFocus,
        sel: &dyn MacSelection,
    ) -> Verdict {
        if self.paused {
            return Verdict::Pass;
        }
        // A held key repeats on screen but not in the buffer: the word there
        // is no longer the one buffered.
        if ev.autorepeat {
            self.forget();
            return Verdict::Pass;
        }
        if is_modifier(ev.code) {
            self.on_modifier(ev, out, focus, sel);
            return Verdict::Pass;
        }
        if !ev.pressed {
            return Verdict::Pass;
        }
        self.on_press(ev, out, focus, sel)
    }

    /// A mouse click, or keys that went by unseen (the system disabled the tap):
    /// the caret may be anywhere now.
    pub fn on_pointer(&mut self) {
        self.clicks += 1;
        self.generation += 1;
        self.forget_word();
    }

    /// The answer to [`MacSelection::request_read`].
    pub fn on_selection_read(
        &mut self,
        text: Option<String>,
        focus: &dyn MacFocus,
        sel: &dyn MacSelection,
    ) {
        match self.pending.take() {
            Some(Pending::Report { app }) => self.write_report(text.as_deref(), app.as_deref()),
            Some(Pending::Convert { generation }) => {
                if generation != self.generation || self.paused || self.released {
                    pulinto_core::diag!(
                        "Keys typed while the selection was read: it is not converted"
                    );
                    return;
                }
                // A password field came up meanwhile: nothing is pasted there.
                if focus.secure_input() {
                    pulinto_core::diag!("Secure input: the selection is not converted");
                    return;
                }
                if let Some(text) = text {
                    self.convert_selection(text, sel);
                }
            }
            // A replacement is under way; this answer is not for it.
            other => self.pending = other,
        }
    }

    /// The answer to [`MacSelection::request_replace`].
    pub fn on_selection_replaced(&mut self, ok: bool, out: &dyn MacOutput) {
        let Some(Pending::Replace {
            generation,
            text,
            target,
            from,
            to,
        }) = self.pending.take()
        else {
            return;
        };
        if !ok {
            eprintln!("The selection could not be replaced");
            return;
        }
        // Keys typed meanwhile went after the new text: neither the input
        // source nor the cycle may be taken from a caret that has moved on.
        if generation != self.generation {
            pulinto_core::diag!(
                "Keys typed while the selection was replaced: its cycle is not kept"
            );
            return;
        }
        select(out, self.profiles[to].layout_id());
        // A word the user came back to and fixed by hand teaches the
        // "always" list, like the Option tap on a word being typed.
        let word = text.trim();
        let one_word =
            word.chars().any(char::is_alphabetic) && !word.chars().any(char::is_whitespace);
        let teach_manual = one_word && {
            let refs = profile::refs(&self.profiles);
            !cascade::decide(word, &refs, from, &[]).convert
        };
        self.learning.remember_selection(SelectionFix {
            text: target.clone(),
            shown: to,
        });
        if teach_manual {
            let mut exceptions = self.state.exceptions.blocking_lock();
            self.learning
                .settle_started(word, target.trim(), &mut exceptions);
        }
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        if paused {
            self.forget();
        }
    }

    /// The emergency combination was pressed: the tap must be removed, and
    /// until then every key passes.
    pub fn released(&self) -> bool {
        self.released
    }

    /// The tap is back (restart from the menu).
    pub fn rearm(&mut self) {
        self.released = false;
        self.panic_down = [false; 3];
        self.forget();
    }

    fn emergency(&mut self, ev: &KeyIn) -> bool {
        let slot = match ev.code {
            KEY_BACKSPACE => 0,
            KEY_ESC => 1,
            KEY_ENTER => 2,
            _ => return false,
        };
        if ev.autorepeat {
            return false;
        }
        self.panic_down[slot] = ev.pressed;
        ev.pressed && self.panic_down.iter().all(|down| *down)
    }

    fn forget_word(&mut self) {
        self.learning.invalidate_last();
        self.word.clear();
        self.context.clear();
    }

    fn forget(&mut self) {
        self.generation += 1;
        self.forget_word();
        self.tap = TapTracker::default();
        self.tap_with_shift = false;
    }

    fn app_mode(&self, app: Option<&str>) -> AppMode {
        app.and_then(|app| {
            self.state
                .app_policy
                .read()
                .ok()
                .map(|policy| policy.decision(app).mode)
        })
        .unwrap_or(AppMode::Auto)
    }

    fn allowed(&self, action: Action, app: Option<&str>) -> bool {
        !action.respects_app_policy() || self.app_mode(app) != AppMode::Off
    }

    fn on_modifier(
        &mut self,
        ev: &KeyIn,
        out: &dyn MacOutput,
        focus: &dyn MacFocus,
        sel: &dyn MacSelection,
    ) {
        let keys = self.state.hotkeys.set_for(APPLE_VENDOR_ID);
        let code = ev.code;
        if ev.pressed {
            // Anything pressed while a candidate is held makes a combination.
            if self.tap.is_down() {
                self.tap.other_key();
                self.forget_word();
                return;
            }
            let own = group_of(code);
            let others: Vec<u16> = held_codes(ev.mods)
                .into_iter()
                .filter(|held| !own.contains(held))
                .collect();
            let with_shift = !others.is_empty() && others.iter().all(|held| SHIFT.contains(held));
            let bound = if with_shift {
                ALT.contains(&code) && keys.chord_action(KEY_PAUSE, &[KEY_LEFTSHIFT]).is_some()
            } else {
                others.is_empty() && keys.tap_action(code).is_some()
            };
            if bound {
                self.tap.press(code, false, self.clicks);
                self.tap_with_shift = with_shift;
                return;
            }
            // An Option that is no tap starts a combination of its own.
            if ALT.contains(&code) {
                self.forget_word();
            }
            return;
        }
        if self.tap.release(code, self.clicks) != TapRelease::Tap {
            return;
        }
        let action = if self.tap_with_shift {
            keys.chord_action(KEY_PAUSE, &[KEY_LEFTSHIFT])
        } else {
            keys.tap_action(code)
        };
        let Some(action) = action else {
            return;
        };
        let app = focus.app_id();
        if self.allowed(action, app.as_deref()) {
            self.fire(action, app, out, sel);
        } else {
            pulinto_core::diag!("Tap {code} passed to the application: PuLinTo is off here");
        }
    }

    fn on_press(
        &mut self,
        ev: &KeyIn,
        out: &dyn MacOutput,
        focus: &dyn MacFocus,
        sel: &dyn MacSelection,
    ) -> Verdict {
        let code = ev.code;
        self.generation += 1;
        let keys = self.state.hotkeys.set_for(APPLE_VENDOR_ID);
        let held = held_codes(ev.mods);
        // The Apple arrangement follows the input source on a Mac: its chord
        // is left to the application.
        if let Some(action) = keys
            .chord_action(code, &held)
            .filter(|action| *action != Action::AppleLayout)
        {
            let app = focus.app_id();
            if self.allowed(action, app.as_deref()) {
                self.tap.other_key();
                self.swallowed.push(code);
                self.fire(action, app, out, sel);
                return Verdict::Swallow;
            }
        }
        if self.tap.is_down() {
            self.tap.other_key();
        }
        // Cmd, Ctrl and Option combinations belong to the application.
        if held.iter().any(|held| !SHIFT.contains(held)) {
            self.forget_word();
            return Verdict::Pass;
        }
        // Something new is typed: the last replacement is no longer at the caret.
        self.learning.invalidate_last();
        if NAVIGATION.contains(&code) {
            self.word.clear();
            self.context.clear();
            return Verdict::Pass;
        }
        match code {
            KEY_BACKSPACE => {
                if self.word.is_empty() {
                    self.context.short_tail.clear();
                }
                self.word.pop();
                Verdict::Pass
            }
            KEY_ESC => {
                self.word.clear();
                self.context.short_tail.clear();
                Verdict::Pass
            }
            // Caps Lock switches the input source on many Macs: letters on
            // its two sides are not one word.
            KEY_CAPSLOCK => {
                self.word.clear();
                self.context.note_layout_chord();
                Verdict::Pass
            }
            KEY_SPACE | KEY_ENTER | KEY_KPENTER | KEY_TAB => {
                self.on_delimiter(ev, ev.mods.shift, out, focus)
            }
            _ => self.on_other(ev, out, focus),
        }
    }

    /// A key of the alphanumeric block: part of the word, or its end.
    fn on_other(&mut self, ev: &KeyIn, out: &dyn MacOutput, focus: &dyn MacFocus) -> Verdict {
        let code = ev.code;
        let Some(position) = position_of_keycode(code) else {
            return Verdict::Pass;
        };
        let layout = self.layout_snapshot(out);
        let current = scanword::current_profile(&layout, &self.profiles, &self.word);
        let here = self.profiles[current].layout();
        // Caps Lock gives capitals on a Mac with or without Shift.
        let shift = ev.mods.shift
            || (ev.mods.caps
                && here
                    .char_at(position, Level::Unshifted)
                    .is_some_and(char::is_alphabetic));
        let letter = Layout::by_id("us")
            .and_then(|us| us.char_at(position, Level::Unshifted))
            .is_some_and(|ch| ch.is_ascii_alphabetic());
        let others = self
            .profiles
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != current)
            .map(|(_, profile)| profile.layout());
        // The full stop of an initial typed on the wrong layout, the hyphen
        // inside a word, the `@` of an address: they join the word and the
        // boundary judges the whole.
        if !letter && scanword::ends_an_initial(&self.word, here, others.clone(), code, shift) {
            self.word.push(code, shift);
            return Verdict::Pass;
        }
        if !letter && code == KEY_MINUS && !shift && !self.word.is_empty() {
            self.word.push(code, shift);
            return Verdict::Pass;
        }
        if !letter && scanword::is_at_sign_key(&self.word, here, others.clone(), code, shift) {
            self.word.push_ambiguous(code, shift);
            return Verdict::Pass;
        }
        if letter {
            self.word.push(code, shift);
            return Verdict::Pass;
        }
        match scanword::classify(here, others.clone(), code, shift) {
            KeyRole::Letter => {
                self.word.push(code, shift);
                Verdict::Pass
            }
            // Punctuation here, a letter elsewhere: decided at the boundary.
            KeyRole::Ambiguous(_) => {
                self.word.push_ambiguous(code, shift);
                Verdict::Pass
            }
            _ => {
                let quote = self.word.is_empty()
                    && scanword::is_opening_quote(here, others, code, shift);
                let verdict = self.on_delimiter(ev, shift, out, focus);
                if quote {
                    self.word.note_quote(code, shift);
                }
                verdict
            }
        }
    }

    /// The delimiter is held back while the word is judged; a replacement
    /// goes in first and the delimiter after it.
    fn on_delimiter(
        &mut self,
        ev: &KeyIn,
        shift: bool,
        out: &dyn MacOutput,
        focus: &dyn MacFocus,
    ) -> Verdict {
        let code = ev.code;
        // Only the cascade's own verdict below may keep the short words
        // behind the caret.
        let mut tail = std::mem::take(&mut self.context.short_tail);
        let app = focus.app_id();
        let layout = self.layout_snapshot(out);
        let outcome = word_decision::decide_word(
            WordInput {
                word: &self.word,
                delimiter: code,
                shift,
                app: app.as_deref(),
                layout: &layout,
                profiles: &self.profiles,
                learning: &self.learning,
                context: &mut self.context,
            },
            &self.state,
        );

        let (current, text, mut decision, lone_after_chord) = match outcome {
            WordOutcome::AppOff => {
                self.learning.invalidate_last();
                self.word.clear();
                self.context.clear();
                return Verdict::Pass;
            }
            WordOutcome::ManualApp { original, shown } => {
                self.remember_finished_word(original, shown, code, shift);
                self.word.clear();
                self.context.clear();
                return Verdict::Pass;
            }
            WordOutcome::Empty => {
                self.word.clear();
                return Verdict::Pass;
            }
            WordOutcome::Keep { original, shown } => {
                self.remember_finished_word(original, shown, code, shift);
                self.word.clear();
                return Verdict::Pass;
            }
            WordOutcome::AutoReplace {
                current,
                text,
                fixed,
                typo_delimiter,
            } => {
                pulinto_core::diag!(
                    "User auto-replacement: {} → {} characters",
                    text.chars().count(),
                    fixed.chars().count()
                );
                let here = self.profiles[current].layout();
                if typo_delimiter.is_some() {
                    // The delimiter is part of the typo and goes with it.
                    out.erase_and_type(self.word.len(), &fixed);
                    self.swallowed.push(code);
                } else {
                    let delimiter =
                        word_decision::delimiter_char(code, shift, Some(here), Some(here));
                    self.deliver(ev, out, self.word.len(), fixed, delimiter, None);
                }
                self.learning.invalidate_last();
                self.state.conversion_count.fetch_add(1, Ordering::SeqCst);
                remember(&mut self.context, here.id);
                self.word.clear();
                return Verdict::Swallow;
            }
            WordOutcome::Split { current, position } => {
                return self.finish_split(ev, shift, out, current, position, None);
            }
            WordOutcome::Compound {
                current,
                text,
                position,
                target,
            } => {
                pulinto_core::diag!(
                    "Compound «abbreviation-hyphen-word» ({} characters): left part → {target}",
                    text.chars().count()
                );
                return self.finish_split(ev, shift, out, current, position, Some(target));
            }
            WordOutcome::Cascade {
                current,
                text,
                decision,
                lone_after_chord,
            } => (current, text, decision, lone_after_chord),
        };

        // Every verdict goes into the registry; `applied` is filled in by
        // the delivery.
        let mut observed = snapshot(
            &layout,
            &self.profiles,
            &self.word,
            &text,
            &self.context,
            &decision,
        );
        let here = self.profiles[current].layout();

        if decision.convert {
            // A quote opened on the wrong layout moves with the word.
            if self.word.take_in_quote(decision.layout_id) {
                decision.text.insert(0, '"');
            }
            pulinto_core::diag!(
                "Replacement: {} characters, {} → {} (stage: {:?})",
                text.chars().count(),
                here.id,
                decision.layout_id,
                decision.stage
            );
            let target = Layout::by_id(decision.layout_id);
            let shown = self.index_of(decision.layout_id).unwrap_or(current);
            let shown_layout = target.unwrap_or(self.profiles[shown].layout());
            // The short and doubtful words behind go with the word, as text.
            let behind = tail_to_rewrite(&tail, &self.profiles, shown);
            if !behind.is_empty() {
                pulinto_core::diag!("Along with the word — short words behind: {}", behind.len());
            }
            let (erase, replacement) =
                with_tail_text(behind, shown_layout, self.word.len(), &decision.text);
            let delimiter = word_decision::delimiter_char(code, shift, Some(here), target);
            let fix = Fix {
                strokes: self.word.replay_keys(),
                original: text,
                shown,
                delimiter: safe_word_delimiter(code, shift, here, shown_layout),
            };
            self.deliver(
                ev,
                out,
                erase,
                replacement,
                delimiter,
                Some(decision.layout_id),
            );
            self.learning.remember(fix);
            observed.applied = true;
            self.reports.note(observed);
            self.state.conversion_count.fetch_add(1, Ordering::SeqCst);
            remember(&mut self.context, decision.layout_id);
            // A converted collision word stays open to the word after it:
            // shown in the target profile now, one space from what comes next
            // (`рук` shown as `her` comes back before a Russian word).
            if decision.doubtful && code == KEY_SPACE {
                self.context.short_tail.push(ShortWordBehind {
                    strokes: self.word.replay_keys(),
                    shown,
                    doubtful: true,
                });
            }
            self.word.clear();
            return Verdict::Swallow;
        }

        self.reports.note(observed);
        // A lone letter left unjudged after a layout switch is no evidence
        // of the language; the word after it decides for both.
        if !lone_after_chord {
            remember(&mut self.context, decision.layout_id);
        }
        let mut verdict = Verdict::Pass;
        // A word kept in its own language settles the doubtful words before
        // it: they are retyped in this layout along with it.
        if !matches!(
            decision.stage,
            cascade::Stage::Undecided | cascade::Stage::StopRule(_)
        ) {
            let behind = tail_to_rewrite(&tail, &self.profiles, current);
            if !behind.is_empty() && behind.iter().any(|behind| behind.doubtful) {
                pulinto_core::diag!(
                    "Word behind rewritten after the next one: {} (→ {})",
                    behind.len(),
                    here.id
                );
                let (erase, replacement) = with_tail_text(behind, here, self.word.len(), &text);
                let delimiter = word_decision::delimiter_char(code, shift, Some(here), Some(here));
                self.deliver(ev, out, erase, replacement, delimiter, None);
                verdict = Verdict::Swallow;
                tail = Vec::new();
            }
        }
        self.remember_finished_word(current, current, code, shift);
        // A short word left as typed, or a collision frequency alone decided,
        // stays open to the word after it while one space separates them.
        if (self.word.len() <= 2 || decision.doubtful) && code == KEY_SPACE {
            self.context.short_tail = tail;
            self.context.short_tail.push(ShortWordBehind {
                strokes: self.word.replay_keys(),
                shown: current,
                doubtful: decision.doubtful,
            });
        }
        self.word.clear();
        verdict
    }

    /// Erase, type the text with the delimiter's character (a delimiter that
    /// is no character — Space, Enter, Tab — is posted again as the key it
    /// was), then switch the input source.
    fn deliver(
        &mut self,
        ev: &KeyIn,
        out: &dyn MacOutput,
        erase: usize,
        mut text: String,
        delimiter: Option<char>,
        layout_id: Option<&str>,
    ) {
        if let Some(ch) = delimiter {
            text.push(ch);
        }
        out.erase_and_type(erase, &text);
        match delimiter {
            // Typed already; its physical release has no press to end.
            Some(_) => self.swallowed.push(ev.code),
            // The press is posted; the physical release follows it.
            None => out.post_key(ev.code, ev.mods, true),
        }
        // Switching the input source takes a while: everything of the
        // replacement is posted before it, so nothing typed meanwhile can
        // get between the word and its delimiter.
        if let Some(layout_id) = layout_id {
            select(out, layout_id);
        }
    }

    /// A token that is two words with a punctuation key between them, each
    /// judged on its own (`forced_left`: the left part is known to move
    /// there). No `Fix`: the Option cycle would retype the whole under one
    /// layout.
    fn finish_split(
        &mut self,
        ev: &KeyIn,
        shift: bool,
        out: &dyn MacOutput,
        current: usize,
        position: usize,
        forced_left: Option<&'static str>,
    ) -> Verdict {
        let here = self.profiles[current].layout();
        let Some((text, last)) = self.split_token(current, position, forced_left) else {
            self.word.clear();
            return Verdict::Pass;
        };
        let last_layout = self
            .index_of(last)
            .map(|index| self.profiles[index].layout())
            .unwrap_or(here);
        let delimiter =
            word_decision::delimiter_char(ev.code, shift, Some(here), Some(last_layout));
        let switch = (last != here.id).then_some(last);
        self.deliver(ev, out, self.word.len(), text, delimiter, switch);
        self.state.conversion_count.fetch_add(1, Ordering::SeqCst);
        self.learning.invalidate_last();
        self.word.clear();
        Verdict::Swallow
    }

    /// The token's new text and the layout it ends in, or `None` when both
    /// parts stay as typed.
    fn split_token(
        &mut self,
        current: usize,
        position: usize,
        forced_left: Option<&'static str>,
    ) -> Option<(String, &'static str)> {
        let strokes = self.word.replay_keys();
        let (left, rest) = strokes.split_at(position);
        let (&key, right) = rest.split_first()?;
        let refs = profile::refs(&self.profiles);
        let here = self.profiles[current].layout();
        let left_text = ScanWord::render_keys(left, here);
        let right_text = ScanWord::render_keys(right, here);
        let (left_to, right_to) = if let Some(to) = forced_left {
            remember(&mut self.context, to);
            remember(&mut self.context, here.id);
            (Some(to), None)
        } else {
            let left_decision = cascade::decide(&left_text, &refs, current, &self.context);
            remember(&mut self.context, left_decision.layout_id);
            let right_decision = (!right.is_empty())
                .then(|| cascade::decide(&right_text, &refs, current, &self.context));
            if let Some(decision) = &right_decision {
                remember(&mut self.context, decision.layout_id);
            }
            (
                left_decision.convert.then_some(left_decision.layout_id),
                right_decision
                    .as_ref()
                    .and_then(|decision| decision.convert.then_some(decision.layout_id)),
            )
        };
        if left_to.is_none() && right_to.is_none() {
            pulinto_core::diag!(
                "Two-word token ({}+{} characters): both stay in place",
                left_text.chars().count(),
                right_text.chars().count()
            );
            return None;
        }
        let mark = word_decision::delimiter_char(key.0, key.1, Some(here), Some(here))?;
        pulinto_core::diag!(
            "Two-word token ({}+{} characters): left → {}, right → {}",
            left_text.chars().count(),
            right_text.chars().count(),
            left_to.unwrap_or("in place"),
            right_to.unwrap_or("in place")
        );
        let layout_of = |id: &str| {
            self.profiles
                .iter()
                .find(|profile| profile.layout_id() == id)
                .map(Profile::layout)
                .unwrap_or(here)
        };
        let mut text = left_to.map_or(left_text, |to| ScanWord::render_keys(left, layout_of(to)));
        text.push(mark);
        text.push_str(
            &right_to.map_or(right_text, |to| ScanWord::render_keys(right, layout_of(to))),
        );
        // The input source ends where the grab engine leaves it: on the left
        // word's layout when nothing follows it, else on the right word's.
        let last = match left_to {
            Some(to) if right.is_empty() => to,
            _ => right_to.unwrap_or(here.id),
        };
        Some((text, last))
    }

    fn remember_finished_word(&self, original: usize, shown: usize, code: u16, shift: bool) {
        self.learning.remember(Fix {
            strokes: self.word.replay_keys(),
            original: self.word.text(self.profiles[original].layout()),
            shown,
            delimiter: safe_word_delimiter(
                code,
                shift,
                self.profiles[original].layout(),
                self.profiles[shown].layout(),
            ),
        });
    }

    fn fire(
        &mut self,
        action: Action,
        app: Option<String>,
        out: &dyn MacOutput,
        sel: &dyn MacSelection,
    ) {
        pulinto_core::diag!("Hotkey: {}", action.id());
        match action {
            Action::Word => self.manual_toggle(out, sel),
            Action::Selection => self.selection_step(out, sel),
            Action::ToggleApp => {
                self.forget_word();
                let Some(app) = app else {
                    eprintln!("Cannot switch PuLinTo for the current application: it is unknown");
                    return;
                };
                let cycled = self
                    .state
                    .app_policy
                    .write()
                    .map_err(|_| "the application policy is locked".to_string())
                    .and_then(|mut policy| policy.cycle(&app).map_err(|error| error.to_string()));
                match cycled {
                    Ok(mode) => println!("PuLinTo for {app}: {}", mode.label()),
                    Err(error) => {
                        eprintln!("Cannot switch PuLinTo for the current application: {error}")
                    }
                }
            }
            // The selection names the offending word; the report is written
            // when it comes, or at once while another request is under way.
            Action::Report => {
                if self.pending.is_some() {
                    self.write_report(None, app.as_deref());
                } else {
                    self.pending = Some(Pending::Report { app });
                    sel.request_read();
                }
            }
            // The arrangement follows the input source on a Mac.
            Action::AppleLayout => {}
        }
    }

    /// The Option tap: the word being typed, else the last replacement, else
    /// the selection; again — the next reading of the same.
    fn manual_toggle(&mut self, out: &dyn MacOutput, sel: &dyn MacSelection) {
        // The user has taken the words behind the caret into their own hands.
        self.context.short_tail.clear();
        if self
            .learning
            .remembered_at()
            .is_some_and(|at| at.elapsed() > BLIND_TRUST)
        {
            pulinto_core::diag!(
                "The last replacement is older than {} s and is not cycled",
                BLIND_TRUST.as_secs()
            );
            self.learning.invalidate_last();
        }

        // ── 1. The word being typed: a cycle of its readings ──
        if !self.word.is_empty() {
            let layout = self.layout_snapshot(out);
            let from = self
                .word
                .shown_profile()
                .unwrap_or_else(|| scanword::current_profile(&layout, &self.profiles, &self.word));
            let to = (from + 1) % self.profiles.len();
            let text = self.word.text(self.profiles[from].layout());
            // A learning signal for the "always" list, settled after the step.
            let first_step = self.word.shown_profile().is_none();
            let teach_manual = first_step && {
                let refs = profile::refs(&self.profiles);
                !cascade::decide(&text, &refs, from, &self.context).convert
            };
            let original_text = self
                .word
                .text(self.profiles[self.word.original_profile().unwrap_or(from)].layout());
            let target_text = self.word.text(self.profiles[to].layout());
            pulinto_core::diag!(
                "Option cycle: {} characters, {} → {}",
                text.chars().count(),
                self.profiles[from].layout_id(),
                self.profiles[to].layout_id()
            );
            out.erase_and_type(self.word.len(), &target_text);
            select(out, self.profiles[to].layout_id());
            {
                let mut exceptions = self.state.exceptions.blocking_lock();
                if teach_manual {
                    self.learning
                        .settle_started(&original_text, &target_text, &mut exceptions);
                } else if !first_step {
                    self.learning
                        .settle_continued(&original_text, &target_text, &mut exceptions);
                }
            }
            self.word.set_shown_from(from, to);
            self.word.mark_converted();
            self.state.conversion_count.fetch_add(1, Ordering::SeqCst);
            return;
        }

        // ── 2. The word just finished: a cycle of the last replacement ──
        if let Some(fix) = self.learning.take_last() {
            match replace::plan_word_cycle(&fix, &self.profiles) {
                Some(cycle) => {
                    pulinto_core::diag!(
                        "Option cycle of the last word: {} characters, {} → {}",
                        cycle.current_text.chars().count(),
                        self.profiles[fix.shown].layout_id(),
                        self.profiles[cycle.to].layout_id()
                    );
                    let mut text = cycle.target_text.clone();
                    text.push(cycle.delimiter.ch);
                    out.erase_and_type(cycle.erase, &text);
                    select(out, self.profiles[cycle.to].layout_id());
                    // Back to the reading as typed: possibly a rejection of
                    // the replacement; where the presses end settles it.
                    if cycle.target_text == fix.original {
                        self.learning.mark_reverted(&fix.original);
                    } else {
                        self.learning.unmark_reverted(&fix.original);
                    }
                    {
                        let mut exceptions = self.state.exceptions.blocking_lock();
                        self.learning.settle(
                            &fix.original,
                            &cycle.current_text,
                            &cycle.target_text,
                            &mut exceptions,
                        );
                    }
                    self.learning.remember_cycled(Fix {
                        shown: cycle.to,
                        ..fix
                    });
                    return;
                }
                // Enter or Tab after it: erasing across the line edge eats
                // someone else's text.
                None => self.learning.remember_cycled(fix),
            }
        }

        // ── 3. The selection ──
        self.selection_step(out, sel);
    }

    fn write_report(&self, selection: Option<&str>, app: Option<&str>) {
        match (self.report_writer)(&self.reports, selection, app) {
            Ok(path) => println!("Bug report written: {}", path.display()),
            Err(error) => eprintln!("Report not written: {error}"),
        }
    }

    /// Replace the selection with its reading in the next layout; again —
    /// the text just put in its place. The selection is asked for, and
    /// converted when it comes (`on_selection_read`).
    fn selection_step(&mut self, out: &dyn MacOutput, sel: &dyn MacSelection) {
        // The text put in place of the selection is under the caret, no
        // longer selected: it is erased and typed again.
        if let Some(previous) = self.learning.take_selection() {
            let from = previous.shown;
            let to = (from + 1) % self.profiles.len();
            let target_text = layout::convert(
                &previous.text,
                self.profiles[from].layout(),
                self.profiles[to].layout(),
            );
            pulinto_core::diag!(
                "Option cycle of the selection: {} characters → {}",
                previous.text.chars().count(),
                self.profiles[to].layout_id()
            );
            out.erase_and_type(previous.text.chars().count(), &target_text);
            select(out, self.profiles[to].layout_id());
            {
                let mut exceptions = self.state.exceptions.blocking_lock();
                self.learning
                    .settle_selection(&target_text, &mut exceptions);
            }
            self.learning.remember_selection_cycled(SelectionFix {
                text: target_text,
                shown: to,
            });
            self.word.clear();
            self.context.clear();
            return;
        }
        if self.pending.is_some() {
            pulinto_core::diag!("A selection request is still under way: the hotkey waits for it");
            return;
        }
        self.pending = Some(Pending::Convert {
            generation: self.generation,
        });
        sel.request_read();
    }

    /// The selection has come and nothing was typed since: ask for it to be
    /// replaced by its reading in the next layout.
    fn convert_selection(&mut self, text: String, sel: &dyn MacSelection) {
        // The first step goes by the letters alone: Cyrillic reads as
        // Russian and goes to Latin, anything else the other way round.
        let from = self
            .profiles
            .iter()
            .position(|profile| {
                text.chars()
                    .any(|ch| ch.is_alphabetic() && profile.layout().contains(ch))
            })
            .unwrap_or(0);
        let to = (from + 1) % self.profiles.len();
        let target = layout::convert(
            &text,
            self.profiles[from].layout(),
            self.profiles[to].layout(),
        );
        pulinto_core::diag!(
            "Selection conversion: {} characters, {} → {}",
            text.chars().count(),
            self.profiles[from].layout_id(),
            self.profiles[to].layout_id()
        );
        // The word being typed is not where the caret will be.
        self.word.clear();
        self.context.clear();
        sel.request_replace(&target);
        self.pending = Some(Pending::Replace {
            generation: self.generation,
            text,
            target,
            from,
            to,
        });
    }

    fn index_of(&self, layout_id: &str) -> Option<usize> {
        self.profiles
            .iter()
            .position(|profile| profile.layout_id() == layout_id)
    }

    fn layout_snapshot(&self, out: &dyn MacOutput) -> InputSource {
        InputSource {
            current: out.current_layout(),
            ids: self
                .profiles
                .iter()
                .map(|profile| profile.layout_id().to_string())
                .collect(),
        }
    }
}

/// The input source as one read of it: what the decision needs from a
/// layout controller. Switching goes through [`MacOutput::select_layout`].
struct InputSource {
    current: String,
    ids: Vec<String>,
}

impl LayoutController for InputSource {
    fn name(&self) -> &'static str {
        "macos"
    }

    fn get_current_group(&self) -> Result<u8, LayoutError> {
        self.ids
            .iter()
            .position(|id| *id == self.current)
            .and_then(|index| u8::try_from(index).ok())
            .ok_or(LayoutError::Unsupported)
    }

    fn set_group(&self, _group: u8) -> Result<(), LayoutError> {
        Err(LayoutError::Unsupported)
    }

    fn layout_ids(&self) -> Vec<String> {
        self.ids.clone()
    }

    fn current_layout_id(&self) -> Option<String> {
        (!self.current.is_empty()).then(|| self.current.clone())
    }
}

fn select(out: &dyn MacOutput, layout_id: &str) {
    if !out.select_layout(layout_id) {
        eprintln!("The {layout_id} input source did not confirm the switch — typing on faith");
    }
}

fn is_modifier(code: u16) -> bool {
    [SHIFT, CTRL, ALT, META]
        .iter()
        .any(|group| group.contains(&code))
}

fn group_of(code: u16) -> [u16; 2] {
    [SHIFT, CTRL, ALT, META]
        .into_iter()
        .find(|group| group.contains(&code))
        .unwrap_or([code, code])
}

/// The modifiers held, as the left keys of their groups.
fn held_codes(mods: Mods) -> Vec<u16> {
    [
        (mods.shift, SHIFT[0]),
        (mods.ctrl, CTRL[0]),
        (mods.alt, ALT[0]),
        (mods.cmd, META[0]),
    ]
    .into_iter()
    .filter_map(|(down, code)| down.then_some(code))
    .collect()
}

/// A space and a printable mark can be erased with the word and typed again
/// by the Option cycle; Enter and Tab cannot.
fn safe_word_delimiter(
    code: u16,
    shift: bool,
    typed_layout: &Layout,
    shown_layout: &Layout,
) -> Option<WordDelimiter> {
    if code == KEY_SPACE {
        return Some(WordDelimiter {
            key: (code, false),
            ch: ' ',
        });
    }
    if matches!(code, KEY_TAB | KEY_ENTER | KEY_KPENTER) {
        return None;
    }
    word_decision::delimiter_char(code, shift, Some(typed_layout), Some(shown_layout)).map(|ch| {
        WordDelimiter {
            key: (code, shift),
            ch,
        }
    })
}

/// The part of `tail` to rewrite along with a word converted into `to`: the
/// words nearest the caret that are no word where they were typed and are one
/// in the target language (`ща` → `of`). The grab engine's rule, kept the same.
fn tail_to_rewrite<'a>(
    tail: &'a [ShortWordBehind],
    profiles: &[Profile],
    to: usize,
) -> &'a [ShortWordBehind] {
    const MARGIN: u64 = 20;
    let target = &profiles[to];
    let fits = |behind: &ShortWordBehind| {
        let typed = &profiles[behind.shown];
        let as_typed = ScanWord::render_keys(&behind.strokes, typed.layout());
        let as_meant = ScanWord::render_keys(&behind.strokes, target.layout());
        if behind.doubtful {
            return behind.shown != to
                && (target.in_dictionary(&as_meant.to_lowercase())
                    || pulinto_core::short_words::is_valid_short_word(
                        &as_meant,
                        target.layout_id(),
                    ));
        }
        let outweighed = match typed.word_frequency(&as_typed) {
            None => true,
            Some(typed_count) => target
                .word_frequency(&as_meant)
                .is_some_and(|meant_count| meant_count >= typed_count.saturating_mul(MARGIN)),
        };
        behind.shown != to
            && !pulinto_core::short_words::is_valid_short_word(&as_typed, typed.layout_id())
            && pulinto_core::short_words::is_valid_short_word(&as_meant, target.layout_id())
            && outweighed
    };
    let keep_from = tail
        .iter()
        .rposition(|behind| !fits(behind))
        .map_or(0, |index| index + 1);
    &tail[keep_from..]
}

/// The tail words under `layout`, each with its space, in front of `text`;
/// and how many characters that replaces.
fn with_tail_text(
    behind: &[ShortWordBehind],
    layout: &Layout,
    word_len: usize,
    text: &str,
) -> (usize, String) {
    let mut erase = word_len;
    let mut out = String::new();
    for short in behind {
        out.push_str(&ScanWord::render_keys(&short.strokes, layout));
        out.push(' ');
        erase += short.strokes.len() + 1;
    }
    out.push_str(text);
    (erase, out)
}

/// The decision and the state it was taken against, for the report.
fn snapshot(
    layout: &dyn LayoutController,
    profiles: &[Profile],
    word: &ScanWord,
    text: &str,
    context: &[&'static str],
    decision: &cascade::Decision,
) -> Observed {
    Observed {
        at: crate::report::now_ms(),
        typed: text.to_string(),
        strokes: word.replay_keys(),
        readings: profiles
            .iter()
            .map(|profile| (profile.layout_id().to_string(), word.text(profile.layout())))
            .collect(),
        current_layout: layout
            .current_layout_id()
            .unwrap_or_else(|| "unknown".into()),
        loaded_layouts: layout.layout_ids(),
        context: context.iter().map(|lang| (*lang).to_string()).collect(),
        stage: format!("{:?}", decision.stage),
        converted_to: decision.convert.then(|| decision.text.clone()),
        applied: false,
    }
}

fn remember(context: &mut Vec<&'static str>, layout_id: &'static str) {
    context.insert(0, layout_id);
    context.truncate(2);
}

#[cfg(test)]
mod tests;
