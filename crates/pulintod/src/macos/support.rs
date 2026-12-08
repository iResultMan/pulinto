//! Where things are on a Mac: the app bundle, its language data, the log, the
//! LaunchAgent, and which interface language the system prefers.

use std::path::{Path, PathBuf};

/// launchd label of the login item.
pub const AGENT_LABEL: &str = "ru.pulinto.agent";

/// `~/Library/LaunchAgents/ru.pulinto.agent.plist`.
pub fn launch_agent_path(home: &Path) -> PathBuf {
    home.join("Library/LaunchAgents")
        .join(format!("{AGENT_LABEL}.plist"))
}

/// `~/Library/Logs/PuLinTo/pulintod.log`.
pub fn log_path(home: &Path) -> PathBuf {
    home.join("Library/Logs/PuLinTo/pulintod.log")
}

/// The LaunchAgent that starts `executable` at login. No `KeepAlive`: «Quit»
/// in the menu must stay quit until the next login.
pub fn launch_agent_plist(executable: &Path) -> String {
    let program = xml_escape(&executable.to_string_lossy());
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         \t<key>Label</key>\n\
         \t<string>{AGENT_LABEL}</string>\n\
         \t<key>ProgramArguments</key>\n\
         \t<array>\n\
         \t\t<string>{program}</string>\n\
         \t</array>\n\
         \t<key>RunAtLoad</key>\n\
         \t<true/>\n\
         \t<key>LimitLoadToSessionType</key>\n\
         \t<string>Aqua</string>\n\
         \t<key>ProcessType</key>\n\
         \t<string>Interactive</string>\n\
         </dict>\n\
         </plist>\n"
    )
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The `.app` the executable sits in (`…/PuLinTo.app/Contents/MacOS/pulintod`),
/// `None` when it runs from a build directory.
pub fn app_bundle(executable: &Path) -> Option<PathBuf> {
    let macos = executable.parent()?;
    let contents = macos.parent()?;
    let bundle = contents.parent()?;
    let is_bundle = macos.file_name()? == "MacOS"
        && contents.file_name()? == "Contents"
        && bundle.extension()? == "app";
    is_bundle.then(|| bundle.to_path_buf())
}

/// A copy macOS runs from a place that goes away: the mounted disk image or
/// App Translocation. Start at login must not point there.
pub fn is_temporary_location(executable: &Path) -> bool {
    executable.starts_with("/Volumes") || executable.to_string_lossy().contains("/AppTranslocation/")
}

/// The directory holding `languages/` (and `dict/`): the app's
/// `Contents/Resources`, or, run from a source checkout, the `data/` of the
/// nearest directory above the executable that has one.
pub fn data_root(executable: &Path, exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    if let Some(bundle) = app_bundle(executable) {
        let resources = bundle.join("Contents/Resources");
        if exists(&resources.join("languages")) {
            return Some(resources);
        }
    }
    executable
        .ancestors()
        .skip(1)
        .map(|dir| dir.join("data"))
        .find(|data| exists(&data.join("languages")))
}

/// Interface language from `NSLocale.preferredLanguages` (`ru-RU`, `en-GB`,
/// `it`): the first entry decides, as the first locale variable does on
/// Linux; a language PuLinTo has no table for gets English.
pub fn language_from_preferred(preferred: &[String]) -> &'static str {
    let Some(first) = preferred.first() else {
        return "en";
    };
    let code = first.split(['-', '_']).next().unwrap_or("").to_lowercase();
    match code.as_str() {
        "ru" => "ru",
        "it" => "it",
        _ => "en",
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn disk_image_and_translocation_are_temporary() {
        use super::is_temporary_location;
        use std::path::Path;
        assert!(is_temporary_location(Path::new("/Volumes/PuLinTo/PuLinTo.app/Contents/MacOS/pulintod")));
        assert!(is_temporary_location(Path::new(
            "/private/var/folders/x/T/AppTranslocation/ABC/d/PuLinTo.app/Contents/MacOS/pulintod"
        )));
        assert!(!is_temporary_location(Path::new("/Applications/PuLinTo.app/Contents/MacOS/pulintod")));
    }

    use super::*;

    #[test]
    fn the_launch_agent_starts_the_binary_inside_the_app_at_login() {
        let exe = Path::new("/Applications/PuLinTo.app/Contents/MacOS/pulintod");
        let plist = launch_agent_plist(exe);
        assert!(plist.starts_with("<?xml version=\"1.0\""));
        assert!(plist.contains("<key>Label</key>\n\t<string>ru.pulinto.agent</string>"));
        assert!(plist.contains(
            "<key>ProgramArguments</key>\n\t<array>\n\t\t<string>/Applications/PuLinTo.app/Contents/MacOS/pulintod</string>\n\t</array>"
        ));
        assert!(plist.contains("<key>RunAtLoad</key>\n\t<true/>"));
        // Quit from the menu must stay quit.
        assert!(!plist.contains("KeepAlive"));
        assert!(plist.trim_end().ends_with("</plist>"));
    }

    #[test]
    fn a_path_with_markup_characters_is_escaped_in_the_plist() {
        let plist = launch_agent_plist(Path::new("/Users/a&b/<x>.app/Contents/MacOS/pulintod"));
        assert!(
            plist.contains("<string>/Users/a&amp;b/&lt;x&gt;.app/Contents/MacOS/pulintod</string>")
        );
    }

    #[test]
    fn the_plist_and_the_log_live_in_the_user_library() {
        let home = Path::new("/Users/u");
        assert_eq!(
            launch_agent_path(home),
            PathBuf::from("/Users/u/Library/LaunchAgents/ru.pulinto.agent.plist")
        );
        assert_eq!(
            log_path(home),
            PathBuf::from("/Users/u/Library/Logs/PuLinTo/pulintod.log")
        );
    }

    #[test]
    fn the_bundle_is_found_only_from_its_macos_directory() {
        assert_eq!(
            app_bundle(Path::new(
                "/Applications/PuLinTo.app/Contents/MacOS/pulintod"
            )),
            Some(PathBuf::from("/Applications/PuLinTo.app"))
        );
        assert_eq!(
            app_bundle(Path::new("/src/pulinto/target/release/pulintod")),
            None
        );
        assert_eq!(app_bundle(Path::new("/x/Contents/MacOS/pulintod")), None);
    }

    #[test]
    fn language_data_comes_from_the_app_else_from_the_checkout() {
        let app_exe = Path::new("/Applications/PuLinTo.app/Contents/MacOS/pulintod");
        let have = |dirs: &'static [&'static str]| {
            move |path: &Path| dirs.iter().any(|d| Path::new(d) == path)
        };
        assert_eq!(
            data_root(
                app_exe,
                have(&["/Applications/PuLinTo.app/Contents/Resources/languages"])
            ),
            Some(PathBuf::from(
                "/Applications/PuLinTo.app/Contents/Resources"
            ))
        );
        let repo_exe = Path::new("/src/pulinto/target/release/pulintod");
        assert_eq!(
            data_root(repo_exe, have(&["/src/pulinto/data/languages"])),
            Some(PathBuf::from("/src/pulinto/data"))
        );
        assert_eq!(data_root(repo_exe, have(&[])), None);
    }

    #[test]
    fn the_first_preferred_language_decides() {
        let list = |items: &[&str]| items.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(language_from_preferred(&list(&["ru-RU", "en-US"])), "ru");
        assert_eq!(language_from_preferred(&list(&["it"])), "it");
        assert_eq!(language_from_preferred(&list(&["en-GB", "ru-RU"])), "en");
        assert_eq!(language_from_preferred(&list(&["de-DE", "ru-RU"])), "en");
        assert_eq!(language_from_preferred(&list(&["zh-Hans-CN"])), "en");
        assert_eq!(language_from_preferred(&[]), "en");
    }
}
