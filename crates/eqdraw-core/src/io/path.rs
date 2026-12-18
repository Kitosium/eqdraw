//! path resolution without environment access

use std::path::{Path, PathBuf};

/// resolved directories used by the application.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Paths {
    /// configuration directory, when one can be resolved.
    pub config_dir: Option<PathBuf>,
    /// state directory, when one can be resolved.
    pub state_dir: Option<PathBuf>,
}

impl Paths {
    /// builds paths from already-resolved directories.
    #[must_use]
    pub fn new(config_dir: Option<PathBuf>, state_dir: Option<PathBuf>) -> Self {
        Self {
            config_dir,
            state_dir,
        }
    }

    /// applies the documented precedence.
    ///
    /// * config: explicit override, else `$XDG_CONFIG_HOME/eqdraw`, else
    ///   `$HOME/.config/eqdraw`
    /// * state: explicit override, else `$XDG_STATE_HOME/eqdraw`, else
    ///   `$HOME/.local/state/eqdraw`
    #[must_use]
    pub fn resolve(
        config_override: Option<PathBuf>,
        config_home: Option<PathBuf>,
        state_override: Option<PathBuf>,
        state_home: Option<PathBuf>,
        home: Option<PathBuf>,
    ) -> Self {
        let config_dir = config_override
            .or_else(|| config_home.map(|path| path.join("eqdraw")))
            .or_else(|| {
                home.as_ref()
                    .map(|path| path.join(".config").join("eqdraw"))
            });
        let state_dir = state_override
            .or_else(|| state_home.map(|path| path.join("eqdraw")))
            .or_else(|| home.map(|path| path.join(".local").join("state").join("eqdraw")));
        Self {
            config_dir,
            state_dir,
        }
    }

    /// path of the autosaved session, when a state directory is available.
    #[must_use]
    pub fn session_path(&self) -> Option<PathBuf> {
        self.state_dir.as_ref().map(|dir| dir.join("session.eqd"))
    }

    /// path of a named configuration file, when a config directory is available.
    #[must_use]
    pub fn config_file(&self, name: impl AsRef<Path>) -> Option<PathBuf> {
        self.config_dir.as_ref().map(|dir| dir.join(name))
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use std::path::PathBuf;

    use super::Paths;

    #[test]
    fn xdg_variables_win_over_home() {
        let paths = Paths::resolve(
            None,
            Some(PathBuf::from("/xdg/config")),
            None,
            Some(PathBuf::from("/xdg/state")),
            Some(PathBuf::from("/home/user")),
        );
        assert_eq!(paths.config_dir, Some(PathBuf::from("/xdg/config/eqdraw")));
        assert_eq!(paths.state_dir, Some(PathBuf::from("/xdg/state/eqdraw")));
    }

    #[test]
    fn home_is_the_fallback() {
        let paths = Paths::resolve(None, None, None, None, Some(PathBuf::from("/home/user")));
        assert_eq!(
            paths.config_dir,
            Some(PathBuf::from("/home/user/.config/eqdraw"))
        );
        assert_eq!(
            paths.state_dir,
            Some(PathBuf::from("/home/user/.local/state/eqdraw"))
        );
    }

    #[test]
    fn explicit_overrides_win() {
        let paths = Paths::resolve(
            Some(PathBuf::from("/custom/config")),
            Some(PathBuf::from("/xdg/config")),
            Some(PathBuf::from("/custom/state")),
            Some(PathBuf::from("/xdg/state")),
            Some(PathBuf::from("/home/user")),
        );
        assert_eq!(paths.config_dir, Some(PathBuf::from("/custom/config")));
        assert_eq!(paths.state_dir, Some(PathBuf::from("/custom/state")));
    }

    #[test]
    fn missing_environment_yields_no_paths() {
        let paths = Paths::resolve(None, None, None, None, None);
        assert_eq!(paths, Paths::default());
        assert!(paths.session_path().is_none());
        assert!(paths.config_file("keys.conf").is_none());
    }

    #[test]
    fn session_and_config_paths_are_joined() {
        let paths = Paths::new(Some(PathBuf::from("/cfg")), Some(PathBuf::from("/state")));
        assert_eq!(
            paths.session_path(),
            Some(PathBuf::from("/state/session.eqd"))
        );
        assert_eq!(
            paths.config_file("theme.conf"),
            Some(PathBuf::from("/cfg/theme.conf"))
        );
    }
}
