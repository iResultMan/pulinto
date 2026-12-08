//! Where the daemon keeps its configuration and data.
//!
//! Linux: config in `$XDG_CONFIG_HOME/pulinto` (or `~/.config/pulinto`), data in
//! `$XDG_DATA_HOME/pulinto` (or `~/.local/share/pulinto`).
//! macOS: both in `~/Library/Application Support/PuLinTo`.

use std::path::PathBuf;

/// Directory of `config.conf`.
pub fn config_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    return data_dir();
    #[cfg(not(target_os = "macos"))]
    return xdg_config_dir(
        std::env::var("HOME").ok(),
        std::env::var("XDG_CONFIG_HOME").ok(),
    );
}

/// Directory of the rule lists, replacements and reports. The same one
/// `pulinto_core` reads exceptions and replacements from.
pub fn data_dir() -> PathBuf {
    pulinto_core::exceptions::default_data_dir()
}

#[cfg(any(not(target_os = "macos"), test))]
fn xdg_config_dir(home: Option<String>, xdg_config_home: Option<String>) -> PathBuf {
    let base = xdg_config_home
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(home.unwrap_or_else(|| ".".into())).join(".config"));
    base.join("pulinto")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_dir_follows_xdg_on_linux() {
        assert_eq!(
            xdg_config_dir(Some("/home/u".into()), None),
            PathBuf::from("/home/u/.config/pulinto")
        );
        assert_eq!(
            xdg_config_dir(Some("/home/u".into()), Some("/cfg".into())),
            PathBuf::from("/cfg/pulinto")
        );
        assert_eq!(
            xdg_config_dir(None, None),
            PathBuf::from("./.config/pulinto")
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_data_dir_is_the_xdg_one() {
        let base = std::env::var("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()))
                    .join(".local/share")
            });
        assert_eq!(data_dir(), base.join("pulinto"));
    }
}
