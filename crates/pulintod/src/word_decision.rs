//! Whether a finished word is changed, and into what.
//!
//! Everything a delimiter sets in motion before a single key is sent: the
//! application's mode, the global switch, the user's lists, the words the user
//! has taken back, the exact replacements, the token planner and the cascade.
//! No input or output happens here, so both engines — grab on Linux and the
//! event tap on macOS — reach exactly the same verdict for the same keys, and
//! each carries it out with its own means.

use std::sync::atomic::Ordering;

use pulinto_core::cascade;
use pulinto_core::layout::{Layout, Level};
use pulinto_data::profile::{self, Profile};
use pulinto_input::keymap::{position_of_keycode, KEY_MINUS};
use pulinto_layout::LayoutController;

use crate::replace::Learning;
use crate::scanword::{self, ScanWord};
use crate::xwindow::AppMode;
use crate::SwitcherState;

/// Languages of the last words, and the short words just behind the caret that
/// may yet turn out to belong to the next word's language.
///
/// Typed without touching the layout, the first word of an English phrase
/// after Russian text is often two letters: `ща` for `of`. On its own it cannot
/// be told from a typo, and the context still says Russian, so it is kept. The
/// next word settles it (`еру` → `the`) — and then the short one is rewritten
/// with it. That is the tail. It is only valid while nothing but single spaces
/// separates it from the caret, so every place that drops the language context
/// — a click, an arrow, Enter, an application shortcut — drops it too, through
/// the same `clear`.
#[derive(Default)]
pub struct Context {
    pub langs: Vec<&'static str>,
    pub short_tail: Vec<ShortWordBehind>,
    /// The layout chord was the last thing typed. The words before it are
    /// still the context — the switch may have been habit — but it may also
    /// have been deliberate, and then a single letter typed next (`c`, `b`, a
    /// list item or a variable) must not be converted on the strength of
    /// the language before the switch. The first finished word settles it.
    pub after_chord: bool,
}

/// A word behind the caret that the next word may still rewrite: a kept short
/// word, or a longer one whose two readings are both words and which only
/// frequency chose between (`doubtful`). Kept as keys and as the profile it
/// is shown in.
pub struct ShortWordBehind {
    pub strokes: Vec<(u16, bool)>,
    pub shown: usize,
    pub doubtful: bool,
}

impl Context {
    pub fn clear(&mut self) {
        self.langs.clear();
        self.short_tail.clear();
        self.after_chord = false;
    }

    /// The layout chord was typed: the word is over, the short-word tail is
    /// no longer one space from the caret in the same language, the words
    /// before stay as context.
    pub fn note_layout_chord(&mut self) {
        self.short_tail.clear();
        self.after_chord = true;
    }
}

impl std::ops::Deref for Context {
    type Target = Vec<&'static str>;
    fn deref(&self) -> &Self::Target {
        &self.langs
    }
}

impl std::ops::DerefMut for Context {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.langs
    }
}

/// Everything the verdict on one finished word depends on besides the shared
/// rules in [`SwitcherState`].
pub struct WordInput<'a> {
    pub word: &'a ScanWord,
    /// The key that ended the word, evdev-numbered, and whether Shift was down.
    pub delimiter: u16,
    pub shift: bool,
    /// The focused application's key for the per-application rules: WM_CLASS
    /// on Linux, the bundle id on macOS. `None` when it is not known.
    pub app: Option<&'a str>,
    pub layout: &'a dyn LayoutController,
    pub profiles: &'a [Profile],
    pub learning: &'a Learning,
    pub context: &'a mut Context,
}

/// The verdict. Profiles are indexes into [`WordInput::profiles`].
#[derive(Debug)]
pub enum WordOutcome {
    /// The application is off, or in manual mode with nothing typed: the
    /// last correction is forgotten, the language context dropped, the
    /// delimiter passed on.
    AppOff,
    /// The application is in manual mode: the word stays and is remembered
    /// for the hotkey, the language context is dropped.
    ManualApp { original: usize, shown: usize },
    /// Nothing was typed before the delimiter.
    Empty,
    /// The word stays as it is and is remembered for the hotkey under these
    /// readings: automation off, already converted by hand, on the "never"
    /// list, or taken back by the user once.
    Keep { original: usize, shown: usize },
    /// A user's exact replacement. With `typo_delimiter` the rule's source
    /// ends in the delimiter, which is consumed with the word.
    AutoReplace {
        current: usize,
        text: String,
        fixed: String,
        typo_delimiter: Option<char>,
    },
    /// Two words with a punctuation key at `position` between them.
    Split { current: usize, position: usize },
    /// A Latin abbreviation, a hyphen and a word (`шз-адрес`): only the part
    /// before `position` moves, to `target`.
    Compound {
        current: usize,
        text: String,
        position: usize,
        target: &'static str,
    },
    /// The cascade's verdict on the whole word, "always convert" applied.
    /// `lone_after_chord`: a single letter right after the layout chord,
    /// kept unjudged.
    Cascade {
        current: usize,
        text: String,
        decision: cascade::Decision,
        lone_after_chord: bool,
    },
}

/// The character a delimiter key stands for when a word typed on `source` is
/// shown on `target`; `None` when it is no character there (Enter, Tab, a key
/// outside the alphanumeric block) or a letter on both.
///
/// The target layout decides: the user typed the word in it mentally, and `/`
/// gives a full stop there. A key that is a letter in the target (`.` is `ю`)
/// gets here only once the dictionary has called it a mark, so then what it
/// drew where it was pressed stays.
pub fn delimiter_char(
    code: u16,
    shift: bool,
    source: Option<&Layout>,
    target: Option<&Layout>,
) -> Option<char> {
    let position = position_of_keycode(code)?;
    let level = if shift {
        Level::Shifted
    } else {
        Level::Unshifted
    };
    let drawn = |layout: Option<&Layout>| layout.and_then(|layout| layout.char_at(position, level));
    drawn(target)
        .filter(|ch| !ch.is_alphabetic())
        .or_else(|| drawn(source).filter(|ch| !ch.is_alphabetic()))
}

/// Decide what happens to the word the delimiter has just finished.
pub fn decide_word(input: WordInput, state: &SwitcherState) -> WordOutcome {
    let WordInput {
        word,
        delimiter,
        shift,
        app,
        layout,
        profiles,
        learning,
        context,
    } = input;
    let auto_on = state.auto_enabled.load(Ordering::SeqCst);

    let app_mode = app
        .and_then(|app| {
            state
                .app_policy
                .read()
                .ok()
                .map(|policy| policy.decision(app).mode)
        })
        .unwrap_or(AppMode::Auto);

    // Manual-only applications still remember the just-finished word so Alt
    // after a space works exactly as it does in automatic mode. Fully-off
    // applications keep no editable snapshot and receive the key unchanged.
    if app_mode != AppMode::Auto {
        if app_mode == AppMode::Manual && !word.is_empty() {
            let current = scanword::current_profile(layout, profiles, word);
            return WordOutcome::ManualApp {
                original: word.original_profile().unwrap_or(current),
                shown: word.shown_profile().unwrap_or(current),
            };
        }
        return WordOutcome::AppOff;
    }

    if word.is_empty() {
        return WordOutcome::Empty;
    }

    let current = scanword::current_profile(layout, profiles, word);
    let shown = word.shown_profile().unwrap_or(current);
    let original = word.original_profile().unwrap_or(current);
    let here = profiles[current].layout();
    let text = word.text(here);

    // A manual Alt has already changed the word before the delimiter, or automation is off.
    // Either way the word must still be remembered: the next Alt after the
    // space has to cycle exactly it, not some old word corrected earlier.
    if word.already_converted() || !auto_on {
        return WordOutcome::Keep { original, shown };
    }

    // The never/always lists: a word the user explicitly excluded is not
    // auto-corrected whatever the cascade thinks of it.
    let exceptions = state.exceptions.blocking_lock();
    if exceptions.is_word_excluded_in(&text, app) {
        return WordOutcome::Keep {
            original: current,
            shown: current,
        };
    }

    // A word the user has already taken back once. Re-applying the correction
    // the user had just rejected is the "it keeps fighting me" complaint in
    // its purest form.
    if learning.is_reverted(&text) {
        return WordOutcome::Keep {
            original: current,
            shown: current,
        };
    }

    // Exact personal replacements are separate from language recognition. A
    // source may include the punctuation key that ended the scanner token
    // (`ещ\\`), in which case that key is part of the typo and is consumed.
    let delimited_typo = delimiter_char(delimiter, shift, Some(here), Some(here)).and_then(|ch| {
        state
            .autocorrect
            .blocking_lock()
            .fix_delimited_typo_in(&text, ch, app)
            .map(|fixed| (ch, fixed))
    });
    if let Some((ch, fixed)) = delimited_typo {
        return WordOutcome::AutoReplace {
            current,
            text,
            fixed,
            typo_delimiter: Some(ch),
        };
    }

    // Ordinary exact rules end at (rather than contain) the separator. They
    // are checked before the language cascade and without its three-key floor,
    // so a short abbreviation can expand into a full phrase.
    let exact_replacement = state
        .autocorrect
        .blocking_lock()
        .fix_user_word_in(&text, app);
    if let Some(fixed) = exact_replacement {
        return WordOutcome::AutoReplace {
            current,
            text,
            fixed,
            typo_delimiter: None,
        };
    }

    let refs = profile::refs(profiles);

    // The doubtful keys get their final say here, where the token is finished.
    // A token that turns out to be two words with a stop between them is left
    // alone: converting it as one produced `надоюпредставили` from `надо.` plus
    // `представили`.
    if let scanword::WordPlan::Split(position) = scanword::plan_word(word, &refs, current, context)
    {
        // A split only if the left word really was typed on this layout. If
        // it converts to a language where the key is a letter, the typist
        // was on that language all along — and a Russian typist puts the
        // full stop on another key, so this one was `ю`. The token is then
        // one word for the cascade.
        let strokes = word.replay_keys();
        let left_text = ScanWord::render_keys(&strokes[..position], here);
        let left = cascade::decide(&left_text, &refs, current, context);
        // A right part that is a word of this layout's own language was meant
        // as typed (`afqk.txt`, `cfqn.ru`: a file name, a domain) — the stop
        // is a stop, and the left word is judged on its own.
        let right_text = ScanWord::render_keys(&strokes[position + 1..], here);
        // So is a domain or a file extension after a full stop (`cfqn.ru`,
        // `main.py`, `.mp3`), which the cascade cannot judge on its own. A
        // list, not a length: `yfuhtdf.ncz` is `нагреваются`, one word with
        // the `ю` key inside, and `ncz` is no extension.
        let (mark_code, mark_shift) = strokes[position];
        let level_of = |shift: bool| {
            if shift {
                Level::Shifted
            } else {
                Level::Unshifted
            }
        };
        let stop_here = position_of_keycode(mark_code)
            .and_then(|p| here.char_at(p, level_of(mark_shift)))
            == Some('.');
        let right_is_a_word_here = !right_text.is_empty() && {
            let right = cascade::decide(&right_text, &refs, current, context);
            !right.convert
                && (right.stage == cascade::Stage::Dictionary
                    || (stop_here && pulinto_core::stop_rules::is_dot_suffix(&right_text)))
        };
        let key_is_letter_there = left.convert
            && !right_is_a_word_here
            && Layout::by_id(left.layout_id)
                .and_then(|layout| {
                    let position = position_of_keycode(mark_code)?;
                    layout.char_at(position, level_of(mark_shift))
                })
                .is_some_and(char::is_alphabetic);
        if !key_is_letter_there {
            return WordOutcome::Split { current, position };
        }
        pulinto_core::diag!(
            "The mark at position {position} is a letter: the left part is Russian, and the full stop is on another key there"
        );
    }

    // `шз-адрес`: a Latin abbreviation left on the Russian layout in front of a
    // hyphen and a Russian word. Only the abbreviation moves; judged as one
    // token the whole would be turned to `ip-flhtc`.
    if let Some((position, target)) = cascade::latin_prefix_compound(&text, &refs, current, context)
    {
        let strokes = word.replay_keys();
        if strokes.len() == text.chars().count() && strokes[position].0 == KEY_MINUS {
            return WordOutcome::Compound {
                current,
                text,
                position,
                target,
            };
        }
    }

    // Right after the layout chord a lone letter is not judged by the words
    // before the switch: it is kept, and goes into the short-word tail,
    // where the next word may still carry it along (`b еру` → `и ты`). Any
    // other word settles whether the switch was meant.
    let after_chord = std::mem::take(&mut context.after_chord);
    let lone_after_chord = after_chord && word.len() == 1;
    let mut decision = if lone_after_chord {
        cascade::Decision {
            convert: false,
            layout_id: here.id,
            text: text.clone(),
            stage: cascade::Stage::Undecided,
            doubtful: false,
        }
    } else {
        cascade::decide(&text, &refs, current, context)
    };

    // "Always convert" wins over a cascade "keep", but never over a stop rule.
    // The engines retype the keys under the new layout, so flipping
    // `convert`/`layout_id` is enough.
    if !decision.convert
        && !matches!(decision.stage, cascade::Stage::StopRule(_))
        && exceptions.is_always_word_in(&text, app)
    {
        let target_index = (current + 1) % profiles.len();
        decision.layout_id = profiles[target_index].layout().id;
        decision.convert = true;
    }

    WordOutcome::Cascade {
        current,
        text,
        decision,
        lone_after_chord,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8};
    use std::sync::RwLock;

    use pulinto_core::autocorrect::AutoCorrectEngine;
    use pulinto_core::exceptions::ExceptionManager;
    use pulinto_input::keymap::POSITION_TO_EVDEV_KEYCODE;

    use crate::hotkeys::{HotkeyConfig, HotkeyStore};
    use crate::xwindow::AppPolicy;

    /// A keymap holding one layout, as the desktop would report it.
    struct OnLayout(&'static str);

    impl LayoutController for OnLayout {
        fn name(&self) -> &'static str {
            "test"
        }
        fn get_current_group(&self) -> Result<u8, pulinto_layout::LayoutError> {
            Ok(0)
        }
        fn set_group(&self, _group: u8) -> Result<(), pulinto_layout::LayoutError> {
            Ok(())
        }
        fn layout_ids(&self) -> Vec<String> {
            vec![self.0.to_string()]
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

    /// The keys that type `text` on `layout`, joined into a word the way the
    /// grab loop joins them: a key that is punctuation here and a letter on
    /// another layout, or the `@` key, is marked doubtful.
    fn typed(text: &str, layout: &str) -> ScanWord {
        let here = Layout::by_id(layout).unwrap();
        let others: Vec<&Layout> = ["us", "ru"]
            .iter()
            .filter(|id| **id != layout)
            .map(|id| Layout::by_id(id).unwrap())
            .collect();
        let mut word = ScanWord::default();
        for ch in text.chars() {
            let (position, level) = here.position_of(ch).unwrap();
            let code = POSITION_TO_EVDEV_KEYCODE[position];
            let shift = level == Level::Shifted;
            match scanword::classify(here, others.iter().copied(), code, shift) {
                scanword::KeyRole::Ambiguous(_) => word.push_ambiguous(code, shift),
                _ if ch == '@' => word.push_ambiguous(code, shift),
                _ => word.push(code, shift),
            }
        }
        word
    }

    struct Case<'a> {
        word: ScanWord,
        layout: &'static str,
        delimiter: u16,
        shift: bool,
        app: Option<&'a str>,
        context: Context,
        learning: Learning,
    }

    fn case(text: &str, layout: &'static str) -> Case<'static> {
        Case {
            word: typed(text, layout),
            layout,
            delimiter: KEY_SPACE,
            shift: false,
            app: None,
            context: Context::default(),
            learning: Learning::default(),
        }
    }

    fn decide(mut case: Case, state: &SwitcherState) -> (WordOutcome, Context) {
        let profiles = profiles();
        let outcome = decide_word(
            WordInput {
                word: &case.word,
                delimiter: case.delimiter,
                shift: case.shift,
                app: case.app,
                layout: &OnLayout(case.layout),
                profiles: &profiles,
                learning: &case.learning,
                context: &mut case.context,
            },
            state,
        );
        (outcome, case.context)
    }

    fn profiles() -> Vec<Profile> {
        profile::all()
    }

    fn index(id: &str) -> usize {
        profiles().iter().position(|p| p.layout_id() == id).unwrap()
    }

    const KEY_SPACE: u16 = pulinto_input::keymap::KEY_SPACE;

    /// What reaches the screen: the replacement text and its layout, or
    /// `None` when the word stays as typed.
    fn change(outcome: &WordOutcome) -> Option<(String, Option<&'static str>)> {
        match outcome {
            WordOutcome::Cascade { decision, .. } if decision.convert => {
                Some((decision.text.clone(), Some(decision.layout_id)))
            }
            WordOutcome::AutoReplace { fixed, .. } => Some((fixed.clone(), None)),
            _ => None,
        }
    }

    /// Words alone, rules empty, application ordinary: the cascade decides.
    #[test]
    fn words_get_the_cascade_verdict() {
        let english: &[&'static str] = &["us", "us"];
        // Typed text, layout, language context, expected text and layout.
        type Row = (
            &'static str,
            &'static str,
            &'static [&'static str],
            Option<(&'static str, &'static str)>,
        );
        let rows: &[Row] = &[
            ("ghbdtn", "us", &[], Some(("привет", "ru"))),
            ("руддщ", "ru", &[], Some(("hello", "us"))),
            ("привет", "ru", &[], None),
            ("hello", "us", &[], None),
            // Addresses, URLs and code stay as typed.
            ("ivan@mail.ru", "us", &[], None),
            ("https:", "us", &[], None),
            ("utf8", "us", &[], None),
            ("pr0n", "us", &[], None),
            ("x86", "us", &[], None),
            ("getElementById", "us", &[], None),
            // An acronym in English text stays; typed on the Russian layout
            // it becomes the acronym.
            ("API", "us", english, None),
            ("NASA", "us", english, None),
            ("README", "us", english, None),
            ("ФЗШ", "ru", english, Some(("API", "us"))),
            ("ЫЙД", "ru", english, Some(("SQL", "us"))),
        ];
        for (text, layout, context, expected) in rows {
            let mut case = case(text, layout);
            case.context.langs = context.to_vec();
            let (outcome, _) = decide(case, &state());
            let got = change(&outcome);
            let want = expected.map(|(text, layout)| (text.to_string(), Some(layout)));
            assert_eq!(got, want, "{text} on {layout}: {outcome:?}");
        }
    }

    #[test]
    fn the_never_list_keeps_a_word_everywhere_or_in_its_application() {
        let state = state();
        state
            .exceptions
            .blocking_lock()
            .add_word_exception_scoped("ghbdtn", "com.apple.textedit")
            .unwrap();
        let mut here = case("ghbdtn", "us");
        here.app = Some("com.apple.TextEdit");
        let (outcome, _) = decide(here, &state);
        let us = index("us");
        assert!(
            matches!(outcome, WordOutcome::Keep { original, shown } if original == us && shown == us),
            "{outcome:?}"
        );
        let mut elsewhere = case("ghbdtn", "us");
        elsewhere.app = Some("com.apple.Notes");
        let (outcome, _) = decide(elsewhere, &state);
        assert_eq!(change(&outcome).map(|c| c.0), Some("привет".into()));

        let state = self::state();
        state
            .exceptions
            .blocking_lock()
            .add_word_exception("ghbdtn")
            .unwrap();
        let (outcome, _) = decide(case("ghbdtn", "us"), &state);
        assert!(matches!(outcome, WordOutcome::Keep { .. }), "{outcome:?}");
    }

    #[test]
    fn the_always_list_converts_a_kept_word_but_not_past_a_stop_rule() {
        let state = state();
        state
            .exceptions
            .blocking_lock()
            .add_always_word("hello")
            .unwrap();
        state
            .exceptions
            .blocking_lock()
            .add_always_word("pr0n")
            .unwrap();
        let (outcome, _) = decide(case("hello", "us"), &state);
        assert!(
            matches!(&outcome, WordOutcome::Cascade { decision, .. } if decision.convert && decision.layout_id == "ru"),
            "{outcome:?}"
        );
        let (outcome, _) = decide(case("pr0n", "us"), &state);
        assert_eq!(change(&outcome), None);
    }

    #[test]
    fn a_word_taken_back_once_is_not_converted_again() {
        let reverted = case("ghbdtn", "us");
        reverted.learning.mark_reverted("ghbdtn");
        let (outcome, _) = decide(reverted, &state());
        assert!(matches!(outcome, WordOutcome::Keep { .. }), "{outcome:?}");
    }

    #[test]
    fn user_replacements_come_before_the_cascade() {
        let state = state();
        state
            .autocorrect
            .blocking_lock()
            .add_user_replacement("спб", "Санкт-Петербург")
            .unwrap();
        state
            .autocorrect
            .blocking_lock()
            .add_user_replacement("ещ\\", "ещё")
            .unwrap();
        let (outcome, _) = decide(case("спб", "ru"), &state);
        assert!(
            matches!(&outcome, WordOutcome::AutoReplace { fixed, typo_delimiter: None, .. } if fixed == "Санкт-Петербург"),
            "{outcome:?}"
        );
        // The backslash key ends the token and is part of the typo.
        let mut slash = case("ещ", "ru");
        slash.delimiter = 43;
        let (outcome, _) = decide(slash, &state);
        assert!(
            matches!(&outcome, WordOutcome::AutoReplace { fixed, typo_delimiter: Some('\\'), .. } if fixed == "ещё"),
            "{outcome:?}"
        );
    }

    /// Application modes, by WM_CLASS or by bundle id.
    #[test]
    fn the_application_mode_gates_the_word() {
        let state = state();
        state
            .app_policy
            .write()
            .unwrap()
            .set_mode("com.apple.TextEdit", AppMode::Off)
            .unwrap();
        let off = |app: &'static str, text: &str| {
            let mut c = case(text, "us");
            c.app = Some(app);
            c.context.langs = vec!["us"];
            let (outcome, context) = decide(c, &state);
            (outcome, context.langs.len())
        };
        for app in [
            "KeePassXC",
            "com.apple.keychainaccess",
            "com.apple.TextEdit",
        ] {
            assert!(matches!(off(app, "ghbdtn").0, WordOutcome::AppOff), "{app}");
        }
        for app in ["Alacritty", "com.apple.Terminal", "com.microsoft.VSCode"] {
            assert!(
                matches!(off(app, "ghbdtn").0, WordOutcome::ManualApp { .. }),
                "{app}"
            );
        }
        // Manual with nothing typed forgets like Off.
        assert!(matches!(
            off("com.apple.Terminal", "").0,
            WordOutcome::AppOff
        ));
        assert_eq!(
            change(&off("com.apple.Notes", "ghbdtn").0).map(|c| c.0),
            Some("привет".into())
        );
    }

    #[test]
    fn nothing_typed_or_automation_off_leaves_the_word() {
        let (outcome, _) = decide(case("", "us"), &state());
        assert!(matches!(outcome, WordOutcome::Empty));

        let state = state();
        state.auto_enabled.store(false, Ordering::SeqCst);
        let (outcome, _) = decide(case("ghbdtn", "us"), &state);
        assert!(matches!(outcome, WordOutcome::Keep { .. }), "{outcome:?}");
    }

    #[test]
    fn a_word_already_converted_by_hand_is_kept_as_shown() {
        let mut converted = case("ghbdtn", "us");
        converted.word.mark_converted();
        let (outcome, _) = decide(converted, &state());
        assert!(matches!(outcome, WordOutcome::Keep { .. }), "{outcome:?}");
    }

    #[test]
    fn a_lone_letter_after_the_layout_chord_is_kept_and_settles_the_chord() {
        let mut lone = case("c", "us");
        lone.context.langs = vec!["ru", "ru"];
        lone.context.after_chord = true;
        let (outcome, context) = decide(lone, &state());
        assert!(
            matches!(&outcome, WordOutcome::Cascade { decision, lone_after_chord: true, .. } if !decision.convert),
            "{outcome:?}"
        );
        assert!(!context.after_chord);
    }

    #[test]
    fn a_latin_abbreviation_before_a_hyphen_moves_alone() {
        let (outcome, _) = decide(case("шз-адрес", "ru"), &state());
        assert!(
            matches!(
                outcome,
                WordOutcome::Compound {
                    position: 2,
                    target: "us",
                    ..
                }
            ),
            "{outcome:?}"
        );
    }

    /// The delimiter keeps the character the target layout has for it: `&`
    /// (Shift+7) after a word moved to the Apple Russian layout is a full
    /// stop, on the plain Russian layout a question mark; `/` is a full stop
    /// there.
    #[test]
    fn the_delimiter_follows_the_target_layout() {
        let us = Layout::by_id("us");
        let ru_mac = Layout::lookup("ru", "mac");
        let ru = Layout::lookup("ru", "");
        assert_eq!(delimiter_char(8, true, us, ru_mac), Some('.'));
        assert_eq!(delimiter_char(8, true, us, ru), Some('?'));
        assert_eq!(delimiter_char(53, false, us, ru), Some('.'));
        // A key that is a letter in the target keeps what it drew where typed.
        assert_eq!(delimiter_char(52, false, us, ru), Some('.'));
        assert_eq!(delimiter_char(KEY_SPACE, false, us, ru), None);
    }
}
