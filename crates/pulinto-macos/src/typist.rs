//! The stand's typist: argument parsing and planning which keys produce a text
//! on a given layout. Posting the keys is in `bin/pulinto-typist.rs` (macOS).

use pulinto_core::layout::{Layout, Level};
use pulinto_input::keymap::POSITION_TO_EVDEV_KEYCODE;
use pulinto_input::mac_keymap::mac_from_evdev;

use crate::keys::{KVK_RETURN, KVK_SPACE, KVK_TAB};

pub const USAGE: &str =
    "usage: pulinto-typist [--delay-ms N] [--layout ru|us] [--own-keys] [--select-all] [--option-tap] [TEXT]\n       pulinto-typist --current-layout";

/// Pause between keys when `--delay-ms` is not given.
pub const DEFAULT_DELAY_MS: u64 = 30;

/// What one run of the typist does, in this order: print the current layout,
/// switch the layout, select all, type the text, tap Option.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypistArgs {
    pub delay_ms: u64,
    /// `ru` or `us`: input source to select before typing.
    pub layout: Option<String>,
    pub select_all: bool,
    pub option_tap: bool,
    /// Print `ru`, `us` or `other`: the input source in effect.
    pub current_layout: bool,
    /// Type each letter with the key of its own language (Cyrillic on the
    /// Russian layout, the rest on US), whatever input source is current —
    /// the way a person types who forgot to switch.
    pub own_keys: bool,
    pub text: Option<String>,
}

/// One key press: `kVK_*` code and whether Shift is held for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stroke {
    pub mac_code: u16,
    pub shift: bool,
}

/// Parse the arguments after the program name. `Err` carries the message to print.
pub fn parse_args(args: impl IntoIterator<Item = String>) -> Result<TypistArgs, String> {
    let mut parsed = TypistArgs {
        delay_ms: DEFAULT_DELAY_MS,
        layout: None,
        select_all: false,
        option_tap: false,
        current_layout: false,
        own_keys: false,
        text: None,
    };
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--delay-ms" => {
                let value = args.next().ok_or("--delay-ms needs a number")?;
                parsed.delay_ms = value.parse().map_err(|_| format!("--delay-ms: not a number: {value}"))?;
            }
            "--layout" => {
                let value = args.next().ok_or("--layout needs ru or us")?;
                if value != "ru" && value != "us" {
                    return Err(format!("--layout: expected ru or us, got {value}"));
                }
                parsed.layout = Some(value);
            }
            "--select-all" => parsed.select_all = true,
            "--option-tap" => parsed.option_tap = true,
            "--current-layout" => parsed.current_layout = true,
            "--own-keys" => parsed.own_keys = true,
            option if option.starts_with("--") => return Err(format!("unknown option {option}\n{USAGE}")),
            _ if parsed.text.is_some() => return Err(format!("only one text argument\n{USAGE}")),
            _ => parsed.text = Some(arg),
        }
    }
    if parsed.text.is_none() && !parsed.select_all && !parsed.option_tap && !parsed.current_layout {
        return Err(USAGE.to_string());
    }
    Ok(parsed)
}

/// Keys that type `text` on `layout`. `Err` names the first character the
/// layout cannot produce.
pub fn plan(text: &str, layout: &Layout) -> Result<Vec<Stroke>, char> {
    text.chars()
        .map(|ch| {
            let plain = |mac_code| Ok(Stroke { mac_code, shift: false });
            match ch {
                ' ' => plain(KVK_SPACE),
                '\n' => plain(KVK_RETURN),
                '\t' => plain(KVK_TAB),
                _ => {
                    let (position, level) = layout.position_of(ch).ok_or(ch)?;
                    let mac_code = mac_from_evdev(POSITION_TO_EVDEV_KEYCODE[position]).ok_or(ch)?;
                    Ok(Stroke { mac_code, shift: level == Level::Shifted })
                }
            }
        })
        .collect()
}

/// Keys that type `text` letter by letter in its own language: Cyrillic on
/// `ru`, everything else on `us`.
pub fn plan_own_keys(text: &str, ru: &Layout, us: &Layout) -> Result<Vec<Stroke>, char> {
    let mut strokes = Vec::with_capacity(text.len());
    let mut buf = [0u8; 4];
    for ch in text.chars() {
        let layout = if matches!(ch, 'а'..='я' | 'А'..='Я' | 'ё' | 'Ё') { ru } else { us };
        strokes.extend(plan(ch.encode_utf8(&mut buf), layout)?);
    }
    Ok(strokes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Result<TypistArgs, String> {
        parse_args(list.iter().map(|arg| (*arg).to_string()))
    }

    #[test]
    fn text_alone_uses_the_defaults() {
        assert_eq!(
            args(&["ghbdtn "]),
            Ok(TypistArgs {
                delay_ms: DEFAULT_DELAY_MS,
                layout: None,
                select_all: false,
                option_tap: false,
                current_layout: false,
                own_keys: false,
                text: Some("ghbdtn ".into()),
            })
        );
    }

    #[test]
    fn every_option_is_read() {
        let parsed = args(&["--delay-ms", "5", "--layout", "ru", "--select-all", "--option-tap", "x"]).unwrap();
        assert_eq!(parsed.delay_ms, 5);
        assert_eq!(parsed.layout.as_deref(), Some("ru"));
        assert!(parsed.select_all && parsed.option_tap);
        assert_eq!(parsed.text.as_deref(), Some("x"));
        // An action without text is a whole run.
        assert!(args(&["--option-tap"]).is_ok());
    }

    #[test]
    fn the_current_layout_is_a_whole_run() {
        let parsed = args(&["--current-layout"]).unwrap();
        assert!(parsed.current_layout);
        assert_eq!(parsed.text, None);
        assert!(!args(&["x"]).unwrap().current_layout);
    }

    #[test]
    fn bad_arguments_are_refused() {
        assert!(args(&[]).is_err());
        assert!(args(&["--layout", "de", "x"]).is_err());
        assert!(args(&["--delay-ms", "soon", "x"]).is_err());
        assert!(args(&["--delay-ms"]).is_err());
        assert!(args(&["--loud", "x"]).is_err());
        assert!(args(&["one", "two"]).is_err());
    }

    #[test]
    fn own_keys_type_each_letter_in_its_language() {
        assert!(args(&["--own-keys", "x"]).unwrap().own_keys);
        let ru = Layout::lookup("ru", "").unwrap();
        let us = Layout::lookup("us", "").unwrap();
        // `hi привет`: the keys of `hi ghbdtn`.
        assert_eq!(plan_own_keys("hi привет", ru, us), plan("hi ghbdtn", us));
    }

    #[test]
    fn latin_keys_on_the_us_layout() {
        let us = Layout::lookup("us", "").unwrap();
        let strokes = plan("ghbdtn \n\tA", us).unwrap();
        let codes: Vec<u16> = strokes.iter().map(|stroke| stroke.mac_code).collect();
        // kVK_ANSI_G, H, B, D, T, N, Space, Return, Tab, A.
        assert_eq!(codes, [0x05, 0x04, 0x0B, 0x02, 0x11, 0x2D, 0x31, 0x24, 0x30, 0x00]);
        assert!(strokes[..9].iter().all(|stroke| !stroke.shift));
        assert!(strokes[9].shift);
    }

    #[test]
    fn russian_keys_follow_the_variant() {
        let standard = Layout::lookup("ru", "").unwrap();
        let mac = Layout::lookup("ru", "mac").unwrap();
        // П is on the G key, shifted, in both.
        assert_eq!(plan("П", standard).unwrap(), [Stroke { mac_code: 0x05, shift: true }]);
        // ё: grave key on the PC layout, backslash key on the Apple one.
        assert_eq!(plan("ё", standard).unwrap(), [Stroke { mac_code: 0x32, shift: false }]);
        assert_eq!(plan("ё", mac).unwrap(), [Stroke { mac_code: 0x2A, shift: false }]);
    }

    #[test]
    fn a_character_off_the_layout_is_named() {
        let us = Layout::lookup("us", "").unwrap();
        assert_eq!(plan("aж", us), Err('ж'));
    }
}
