//! The rule files, watched for changes and checked line by line.
//!
//! The files and their format are the Linux ones; the loaders skip a line
//! they cannot use. Here the same lines are named, so the menu can say which
//! line of which file was skipped instead of the rule silently not working.

use std::path::PathBuf;
use std::time::SystemTime;

use crate::config::Mode;
use crate::hotkeys::{Action, Binding, Choice, Scheme};

/// One of the files «Rules» opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RulesFile {
    Config,
    Replacements,
    Never,
    Always,
    AppsAuto,
    AppsManual,
    AppsOff,
}

impl RulesFile {
    pub const ALL: [RulesFile; 7] = [
        RulesFile::Config,
        RulesFile::Replacements,
        RulesFile::Never,
        RulesFile::Always,
        RulesFile::AppsAuto,
        RulesFile::AppsManual,
        RulesFile::AppsOff,
    ];

    pub fn path(self) -> PathBuf {
        match self {
            RulesFile::Config => crate::config::Config::path(),
            RulesFile::Replacements => crate::paths::data_dir().join("replacements.tsv"),
            RulesFile::Never => crate::paths::data_dir().join("never.txt"),
            RulesFile::Always => crate::paths::data_dir().join("always.txt"),
            RulesFile::AppsAuto => crate::xwindow::enabled_apps_path(),
            RulesFile::AppsManual => crate::xwindow::manual_apps_path(),
            RulesFile::AppsOff => crate::xwindow::excluded_apps_path(),
        }
    }

    /// The file's name, as the menu lists it.
    pub fn file_name(self) -> String {
        self.path()
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

/// A line the loader skips: 1-based, in `file`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineError {
    pub file: RulesFile,
    pub line: usize,
}

/// The first line of `text` that the loader of `file` would skip.
pub fn first_bad_line(file: RulesFile, text: &str) -> Option<usize> {
    text.lines()
        .map(|line| line.trim_end_matches('\r'))
        .position(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                return false;
            }
            !match file {
                RulesFile::Config => config_line_ok(trimmed),
                RulesFile::Replacements => {
                    let mut fields = line.splitn(3, '\t');
                    let source = fields.next().unwrap_or("").trim();
                    let replacement = fields.next().unwrap_or("").trim();
                    !source.is_empty() && !replacement.is_empty()
                }
                RulesFile::Never | RulesFile::Always => {
                    let word = line.split('\t').next().unwrap_or("").trim();
                    word.chars().count() >= pulinto_core::exceptions::MIN_WORD_LEN
                }
                // One program per line: anything is a name.
                RulesFile::AppsAuto | RulesFile::AppsManual | RulesFile::AppsOff => true,
            }
        })
        .map(|index| index + 1)
}

fn config_line_ok(line: &str) -> bool {
    let Some((key, value)) = line.split_once('=') else {
        return false;
    };
    let (key, value) = (key.trim(), value.trim());
    let flag = |value: &str| matches!(value, "true" | "false" | "yes" | "no");
    match key {
        "mode" => Mode::parse(value).is_some() || value.eq_ignore_ascii_case("ibus"),
        "auto_enabled" | "apple_layout" => flag(value),
        "language" => matches!(value, "" | "auto" | "ru" | "en" | "it"),
        "key_hold_ms" | "post_backspace_ms" | "switch_delay_ms" => value.parse::<u64>().is_ok(),
        "hotkey_set" => Choice::parse(value).is_some(),
        "report_hotkey" | "toggle_hotkey" => value.is_empty() || bindings_ok(value),
        _ => match key
            .strip_prefix("hotkey.")
            .and_then(|rest| rest.split_once('.'))
        {
            Some((scheme, action)) => {
                Scheme::parse(scheme).is_some()
                    && Action::parse(action).is_some()
                    && bindings_ok(value)
            }
            None => false,
        },
    }
}

/// Every comma-separated binding parses and is allowed; empty means «off».
fn bindings_ok(value: &str) -> bool {
    value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .all(|item| Binding::parse(item).is_some_and(|binding| binding.validate().is_ok()))
}

/// When the file at `path` was last changed; `None` when there is none.
pub fn stamp(path: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|meta| meta.modified()).ok()
}

/// Which watched files changed between two looks (indices into the list the
/// stamps were taken from). A file that appeared or disappeared changed too.
pub fn changed(before: &[Option<SystemTime>], now: &[Option<SystemTime>]) -> Vec<usize> {
    (0..now.len())
        .filter(|&index| before.get(index) != now.get(index))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_good_config_has_no_bad_line() {
        let text = "# PuLinTo\nmode = grab\nauto_enabled = true\n\nkey_hold_ms = 8\n\
                    language = auto\nhotkey_set = apple\nhotkey.apple.word = tap:alt\n\
                    hotkey.pc.report = ctrl+alt+p\nhotkey.apple.toggle_app =\n";
        assert_eq!(first_bad_line(RulesFile::Config, text), None);
    }

    #[test]
    fn the_first_unusable_config_line_is_named() {
        // Line 3 has no `=`, line 4 an unknown key.
        let text = "mode = grab\n# fine\nauto_enabled true\nfoo = 1\n";
        assert_eq!(first_bad_line(RulesFile::Config, text), Some(3));
        assert_eq!(first_bad_line(RulesFile::Config, "mode = fast\n"), Some(1));
        assert_eq!(
            first_bad_line(RulesFile::Config, "\nkey_hold_ms = soon\n"),
            Some(2)
        );
        assert_eq!(first_bad_line(RulesFile::Config, "unknown = 1\n"), Some(1));
        assert_eq!(
            first_bad_line(RulesFile::Config, "language = de\n"),
            Some(1)
        );
        // A bare letter cannot be a hotkey: it would stop typing.
        assert_eq!(
            first_bad_line(RulesFile::Config, "mode = grab\nhotkey.apple.word = q\n"),
            Some(2)
        );
        assert_eq!(
            first_bad_line(RulesFile::Config, "hotkey.mac.word = tap:alt\n"),
            Some(1)
        );
    }

    #[test]
    fn a_replacement_needs_both_sides() {
        let text = "# source\treplacement\nкак бы\tкак-бы\nnotab\n";
        assert_eq!(first_bad_line(RulesFile::Replacements, text), Some(3));
        assert_eq!(first_bad_line(RulesFile::Replacements, "a\t\n"), Some(1));
        assert_eq!(
            first_bad_line(RulesFile::Replacements, "teh\tthe\tcom.apple.textedit\n"),
            None
        );
    }

    #[test]
    fn a_word_list_line_shorter_than_three_letters_is_skipped() {
        let text = "ghbdtn\t\tuser\nна\n";
        assert_eq!(first_bad_line(RulesFile::Never, text), Some(2));
        assert_eq!(first_bad_line(RulesFile::Always, "руддщ\n"), None);
        // Any line names a program.
        assert_eq!(
            first_bad_line(RulesFile::AppsOff, "com.apple.Terminal\nx\n"),
            None
        );
    }

    #[test]
    fn a_changed_appeared_or_removed_file_is_noticed() {
        let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(100);
        let t1 = t0 + Duration::from_secs(1);
        let before = [Some(t0), None, Some(t0), Some(t0)];
        let now = [Some(t0), Some(t1), None, Some(t1)];
        assert_eq!(changed(&before, &now), vec![1, 2, 3]);
        assert!(changed(&now, &now).is_empty());
    }
}
