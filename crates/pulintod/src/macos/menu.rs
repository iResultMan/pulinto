//! What the menu bar item shows and offers, as plain data. The AppKit side
//! (`ui`) only draws these entries and sends back their commands.

use crate::i18n::{self, Lang};
use crate::xwindow::AppMode;

use super::rules::{LineError, RulesFile};

/// Why PuLinTo is or is not correcting right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Accessibility or Input Monitoring is not granted yet.
    NoPermissions,
    /// One of the two input sources is missing ("Russian" or "English").
    NoInputSource(&'static str),
    Working,
    Paused,
    /// Backspace+Esc+Enter took the tap off until «Restart».
    Released,
}

/// What a menu item does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Pause,
    Resume,
    Restart,
    /// Mode for the program in front; `None` = back to the default.
    AppMode(Option<AppMode>),
    OpenRules(RulesFile),
    OpenRulesFolder,
    WriteReport,
    ToggleAutostart,
    Language(Option<Lang>),
    Permissions,
    About,
    Uninstall,
    Quit,
}

impl Command {
    const FIXED: [Command; 18] = [
        Command::Pause,
        Command::Resume,
        Command::Restart,
        Command::AppMode(None),
        Command::AppMode(Some(AppMode::Auto)),
        Command::AppMode(Some(AppMode::Manual)),
        Command::AppMode(Some(AppMode::Off)),
        Command::OpenRulesFolder,
        Command::WriteReport,
        Command::ToggleAutostart,
        Command::Language(None),
        Command::Language(Some(Lang::Ru)),
        Command::Language(Some(Lang::En)),
        Command::Language(Some(Lang::It)),
        Command::Permissions,
        Command::About,
        Command::Uninstall,
        Command::Quit,
    ];

    fn all() -> impl Iterator<Item = Command> {
        Command::FIXED
            .into_iter()
            .chain(RulesFile::ALL.into_iter().map(Command::OpenRules))
    }

    /// The `NSMenuItem` tag of this command (never 0, AppKit's default).
    pub fn tag(self) -> isize {
        Command::all()
            .position(|command| command == self)
            .map_or(0, |index| index as isize + 1)
    }

    pub fn from_tag(tag: isize) -> Option<Command> {
        let index = usize::try_from(tag).ok()?.checked_sub(1)?;
        Command::all().nth(index)
    }
}

/// One line of the menu.
#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    /// Text without an action.
    Label(String),
    Item {
        title: String,
        command: Command,
        checked: bool,
    },
    Submenu {
        title: String,
        entries: Vec<Entry>,
    },
    Separator,
}

/// The program in front, as the per-program rules see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontApp {
    pub id: String,
    /// The mode the user set for it, if any.
    pub explicit: Option<AppMode>,
    /// The mode in force (explicit or default).
    pub effective: AppMode,
}

/// Everything the menu depends on, read when it opens.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub status: Status,
    pub fixed: u64,
    pub app: Option<FrontApp>,
    pub rules_error: Option<LineError>,
    pub autostart: bool,
    pub language: Option<Lang>,
}

/// The menu bar item: the keyboard icon, lit (orange space bar) only while working,
/// and a mark beside it when something needs the user. Different for each status.
pub fn status_icon(status: Status) -> (bool, &'static str) {
    match status {
        Status::Working => (true, ""),
        Status::Paused => (false, ""),
        Status::NoPermissions => (false, "!"),
        Status::NoInputSource(_) => (false, "?"),
        Status::Released => (false, "×"),
    }
}

/// The first line of the menu: what PuLinTo is doing.
pub fn status_text(snapshot: &Snapshot) -> String {
    match snapshot.status {
        Status::Working => i18n::tr("PuLinTo is working · words fixed: {count}")
            .replace("{count}", &snapshot.fixed.to_string()),
        Status::Paused => i18n::tr("PuLinTo is paused").to_string(),
        Status::NoPermissions => {
            i18n::tr("No permissions: PuLinTo cannot see the keyboard").to_string()
        }
        Status::NoInputSource("English") => {
            i18n::tr("No English input source: add it in System Settings or System Preferences").to_string()
        }
        Status::NoInputSource(_) => {
            i18n::tr("No Russian input source: add it in System Settings or System Preferences").to_string()
        }
        Status::Released => {
            i18n::tr("The keyboard is released (Backspace+Esc+Enter): choose Restart").to_string()
        }
    }
}

/// The menu, top to bottom.
pub fn entries(snapshot: &Snapshot) -> Vec<Entry> {
    let item = |title: &str, command: Command, checked: bool| Entry::Item {
        title: title.to_string(),
        command,
        checked,
    };
    let mut menu = vec![Entry::Label(status_text(snapshot))];
    if let Some(error) = snapshot.rules_error {
        menu.push(Entry::Label(
            i18n::tr("Error in the rules, line {line} ({file})")
                .replace("{line}", &error.line.to_string())
                .replace("{file}", &error.file.file_name()),
        ));
    }
    menu.push(Entry::Separator);

    match snapshot.status {
        Status::Working => menu.push(item(i18n::tr("Pause"), Command::Pause, false)),
        Status::Paused => menu.push(item(i18n::tr("Turn on"), Command::Resume, false)),
        Status::Released => menu.push(item(i18n::tr("Restart"), Command::Restart, false)),
        Status::NoPermissions => {
            menu.push(item(i18n::tr("Permissions…"), Command::Permissions, false))
        }
        Status::NoInputSource(_) => {}
    }

    if let Some(app) = &snapshot.app {
        let mode = |mode: AppMode| {
            item(
                mode.label(),
                Command::AppMode(Some(mode)),
                app.explicit == Some(mode),
            )
        };
        menu.push(Entry::Submenu {
            title: i18n::tr("In the application \"{class}\"").replace("{class}", &app.id),
            entries: vec![
                mode(AppMode::Auto),
                mode(AppMode::Manual),
                mode(AppMode::Off),
                Entry::Separator,
                item(
                    &format!("{} ({})", i18n::tr("Use default"), app.effective.label()),
                    Command::AppMode(None),
                    app.explicit.is_none(),
                ),
            ],
        });
    }

    let mut rules: Vec<Entry> = RulesFile::ALL
        .into_iter()
        .map(|file| item(&file.file_name(), Command::OpenRules(file), false))
        .collect();
    rules.push(Entry::Separator);
    rules.push(item(
        i18n::tr("Open the rules folder"),
        Command::OpenRulesFolder,
        false,
    ));
    menu.push(Entry::Submenu {
        title: i18n::tr("Rules…").to_string(),
        entries: rules,
    });
    menu.push(item(
        i18n::tr("Write a report"),
        Command::WriteReport,
        false,
    ));
    menu.push(Entry::Separator);
    menu.push(item(
        i18n::tr("Start at login"),
        Command::ToggleAutostart,
        snapshot.autostart,
    ));
    menu.push(Entry::Submenu {
        title: i18n::tr("Interface language").to_string(),
        entries: vec![
            item(
                i18n::tr("System language"),
                Command::Language(None),
                snapshot.language.is_none(),
            ),
            item(
                "Русский",
                Command::Language(Some(Lang::Ru)),
                snapshot.language == Some(Lang::Ru),
            ),
            item(
                "English",
                Command::Language(Some(Lang::En)),
                snapshot.language == Some(Lang::En),
            ),
            item(
                "Italiano",
                Command::Language(Some(Lang::It)),
                snapshot.language == Some(Lang::It),
            ),
        ],
    });
    menu.push(Entry::Separator);
    menu.push(item(i18n::tr("About PuLinTo"), Command::About, false));
    menu.push(item(
        i18n::tr("Uninstall PuLinTo…"),
        Command::Uninstall,
        false,
    ));
    menu.push(item(i18n::tr("Quit"), Command::Quit, false));
    menu
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The texts are translated; the tests that read them pin English.
    fn snapshot(status: Status) -> Snapshot {
        crate::i18n::set_choice(Some(Lang::En));
        Snapshot {
            status,
            fixed: 3,
            app: Some(FrontApp {
                id: "com.apple.textedit".into(),
                explicit: Some(AppMode::Manual),
                effective: AppMode::Manual,
            }),
            rules_error: None,
            autostart: true,
            language: None,
        }
    }

    fn commands(entries: &[Entry]) -> Vec<(Command, bool)> {
        let mut found = Vec::new();
        for entry in entries {
            match entry {
                Entry::Item {
                    command, checked, ..
                } => found.push((*command, *checked)),
                Entry::Submenu { entries, .. } => found.extend(commands(entries)),
                _ => {}
            }
        }
        found
    }

    fn has(entries: &[Entry], command: Command) -> bool {
        commands(entries).iter().any(|(c, _)| *c == command)
    }

    #[test]
    fn the_working_menu_has_every_item_of_the_ticket() {
        let menu = entries(&snapshot(Status::Working));
        for command in [
            Command::Pause,
            Command::AppMode(Some(AppMode::Auto)),
            Command::AppMode(Some(AppMode::Manual)),
            Command::AppMode(Some(AppMode::Off)),
            Command::AppMode(None),
            Command::OpenRules(RulesFile::Config),
            Command::OpenRules(RulesFile::Replacements),
            Command::OpenRules(RulesFile::Never),
            Command::OpenRules(RulesFile::Always),
            Command::OpenRulesFolder,
            Command::WriteReport,
            Command::ToggleAutostart,
            Command::Language(None),
            Command::Language(Some(Lang::Ru)),
            Command::Language(Some(Lang::En)),
            Command::About,
            Command::Uninstall,
            Command::Quit,
        ] {
            assert!(has(&menu, command), "{command:?}");
        }
        assert!(!has(&menu, Command::Resume));
        // The program's own mode and the autostart carry a check mark.
        let checked: Vec<Command> = commands(&menu)
            .into_iter()
            .filter(|(_, on)| *on)
            .map(|(c, _)| c)
            .collect();
        assert_eq!(
            checked,
            vec![
                Command::AppMode(Some(AppMode::Manual)),
                Command::ToggleAutostart,
                Command::Language(None)
            ]
        );
    }

    #[test]
    fn each_status_offers_its_own_way_out() {
        assert!(has(&entries(&snapshot(Status::Paused)), Command::Resume));
        assert!(has(&entries(&snapshot(Status::Released)), Command::Restart));
        assert!(has(
            &entries(&snapshot(Status::NoPermissions)),
            Command::Permissions
        ));
        let no_layout = entries(&snapshot(Status::NoInputSource("Russian")));
        assert!(!has(&no_layout, Command::Pause));
        assert_eq!(
            no_layout[0],
            Entry::Label("No Russian input source: add it in System Settings or System Preferences".into())
        );
        let titles: Vec<(bool, &str)> = [
            Status::Working,
            Status::Paused,
            Status::NoPermissions,
            Status::NoInputSource("Russian"),
            Status::Released,
        ]
        .into_iter()
        .map(status_icon)
        .collect();
        let mut unique = titles.clone();
        unique.dedup();
        assert_eq!(unique.len(), titles.len());
    }

    #[test]
    fn a_rules_error_is_shown_under_the_status() {
        let mut shot = snapshot(Status::Working);
        shot.rules_error = Some(LineError {
            file: RulesFile::Config,
            line: 7,
        });
        assert_eq!(
            entries(&shot)[1],
            Entry::Label("Error in the rules, line 7 (config.conf)".into())
        );
    }

    #[test]
    fn without_a_known_program_there_is_no_mode_submenu() {
        let mut shot = snapshot(Status::Working);
        shot.app = None;
        assert!(!has(&entries(&shot), Command::AppMode(None)));
    }

    #[test]
    fn every_command_survives_its_tag() {
        for command in Command::all() {
            let tag = command.tag();
            assert!(tag > 0);
            assert_eq!(Command::from_tag(tag), Some(command));
        }
        assert_eq!(Command::from_tag(0), None);
        assert_eq!(Command::from_tag(-1), None);
        assert_eq!(Command::from_tag(1000), None);
    }
}
