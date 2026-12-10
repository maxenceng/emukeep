//! Where the intent dir is: `--intent`, then `EMUKEEP_INTENT`, then the XDG config dir.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Which setting chose the intent dir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntentDirSource {
    Flag,
    EnvVar,
    XdgConfigHome,
    Home,
}

/// The intent dir and what chose it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntentDir {
    pub path: PathBuf,
    pub source: IntentDirSource,
}

/// Why no intent dir could be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocateError {
    /// The chosen path does not exist.
    Missing(IntentDir),
    /// The chosen path exists but is not a directory.
    NotADir(IntentDir),
    /// The chosen path could not be inspected (permissions, I/O); the message says why.
    Unreadable(IntentDir, String),
    /// Nothing chose a dir and `HOME` is unset, so `~/.config/emukeep` has no meaning.
    NoHome,
}

impl IntentDirSource {
    fn describe(self) -> &'static str {
        match self {
            Self::Flag => "--intent",
            Self::EnvVar => "EMUKEEP_INTENT",
            Self::XdgConfigHome => "XDG_CONFIG_HOME",
            Self::Home => "HOME",
        }
    }
}

impl std::fmt::Display for LocateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing(dir) => write!(
                f,
                "the intent dir {} (from {}) does not exist",
                dir.path.display(),
                dir.source.describe()
            ),
            Self::NotADir(dir) => write!(
                f,
                "the intent dir {} (from {}) is not a directory",
                dir.path.display(),
                dir.source.describe()
            ),
            Self::Unreadable(dir, why) => write!(
                f,
                "the intent dir {} (from {}) cannot be read: {why}",
                dir.path.display(),
                dir.source.describe()
            ),
            Self::NoHome => write!(
                f,
                "no intent dir: pass --intent, or set EMUKEEP_INTENT, XDG_CONFIG_HOME or HOME"
            ),
        }
    }
}

impl std::error::Error for LocateError {}

/// Resolves the intent dir. `env` looks up an environment variable, so tests never read the real one.
///
/// An empty variable counts as unset, and so does a relative `XDG_CONFIG_HOME`, as the XDG base
/// directory spec says.
pub fn locate(
    flag: Option<&Path>,
    env: impl Fn(&str) -> Option<OsString>,
) -> Result<IntentDir, LocateError> {
    let set = |name: &str| {
        env(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    let chosen = if let Some(path) = flag {
        IntentDir {
            path: path.to_owned(),
            source: IntentDirSource::Flag,
        }
    } else if let Some(path) = set("EMUKEEP_INTENT") {
        IntentDir {
            path,
            source: IntentDirSource::EnvVar,
        }
    } else if let Some(config) = set("XDG_CONFIG_HOME").filter(|path| path.is_absolute()) {
        IntentDir {
            path: config.join("emukeep"),
            source: IntentDirSource::XdgConfigHome,
        }
    } else if let Some(home) = set("HOME") {
        IntentDir {
            path: home.join(".config/emukeep"),
            source: IntentDirSource::Home,
        }
    } else {
        return Err(LocateError::NoHome);
    };

    match std::fs::metadata(&chosen.path) {
        Ok(meta) if meta.is_dir() => Ok(chosen),
        Ok(_) => Err(LocateError::NotADir(chosen)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Err(LocateError::Missing(chosen)),
        Err(err) => Err(LocateError::Unreadable(chosen, err.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env_of(vars: &[(&str, &Path)]) -> impl Fn(&str) -> Option<OsString> + use<> {
        let vars: HashMap<String, OsString> = vars
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.as_os_str().to_owned()))
            .collect();
        move |name| vars.get(name).cloned()
    }

    #[test]
    fn the_flag_wins_over_everything() {
        let flag = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let env = env_of(&[
            ("EMUKEEP_INTENT", other.path()),
            ("XDG_CONFIG_HOME", other.path()),
            ("HOME", other.path()),
        ]);

        let found = locate(Some(flag.path()), env).unwrap();

        assert_eq!(
            found,
            IntentDir {
                path: flag.path().to_owned(),
                source: IntentDirSource::Flag
            }
        );
    }

    #[test]
    fn the_env_var_wins_over_xdg_config_home() {
        let dir = tempfile::tempdir().unwrap();
        let xdg = tempfile::tempdir().unwrap();
        std::fs::create_dir(xdg.path().join("emukeep")).unwrap();
        let env = env_of(&[
            ("EMUKEEP_INTENT", dir.path()),
            ("XDG_CONFIG_HOME", xdg.path()),
        ]);

        let found = locate(None, env).unwrap();

        assert_eq!(found.path, dir.path());
        assert_eq!(found.source, IntentDirSource::EnvVar);
    }

    #[test]
    fn xdg_config_home_wins_over_home() {
        let xdg = tempfile::tempdir().unwrap();
        std::fs::create_dir(xdg.path().join("emukeep")).unwrap();
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join(".config/emukeep")).unwrap();
        let env = env_of(&[("XDG_CONFIG_HOME", xdg.path()), ("HOME", home.path())]);

        let found = locate(None, env).unwrap();

        assert_eq!(found.path, xdg.path().join("emukeep"));
        assert_eq!(found.source, IntentDirSource::XdgConfigHome);
    }

    #[test]
    fn home_config_is_the_last_resort() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join(".config/emukeep")).unwrap();
        let env = env_of(&[("HOME", home.path())]);

        let found = locate(None, env).unwrap();

        assert_eq!(found.path, home.path().join(".config/emukeep"));
        assert_eq!(found.source, IntentDirSource::Home);
    }

    #[test]
    fn an_empty_or_relative_variable_is_skipped() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join(".config/emukeep")).unwrap();
        let env = env_of(&[
            ("EMUKEEP_INTENT", Path::new("")),
            ("XDG_CONFIG_HOME", Path::new("relative/config")),
            ("HOME", home.path()),
        ]);

        let found = locate(None, env).unwrap();

        assert_eq!(found.source, IntentDirSource::Home);
    }

    #[test]
    fn a_missing_dir_is_refused_naming_its_path_and_what_chose_it() {
        let home = tempfile::tempdir().unwrap();
        let wanted = home.path().join("nowhere");
        let env = env_of(&[("EMUKEEP_INTENT", &wanted), ("HOME", home.path())]);

        let refused = locate(None, env).unwrap_err();

        assert_eq!(
            refused.to_string(),
            format!(
                "the intent dir {} (from EMUKEEP_INTENT) does not exist",
                wanted.display()
            )
        );
    }

    #[test]
    fn a_file_in_place_of_the_dir_is_refused() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("intent.toml");
        std::fs::write(&file, "").unwrap();

        let refused = locate(Some(&file), env_of(&[])).unwrap_err();

        assert!(matches!(refused, LocateError::NotADir(_)));
    }

    #[test]
    fn no_home_and_nothing_else_is_refused() {
        assert_eq!(locate(None, env_of(&[])).unwrap_err(), LocateError::NoHome);
    }
}
