use std::fmt;
use std::path::PathBuf;

use super::ConnectedPad;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Setup {
    hints: Vec<(String, String)>,
    env: Vec<(String, String)>,
}

impl Setup {
    pub fn new(
        hints: Vec<(String, String)>,
        env: impl IntoIterator<Item = (String, String)>,
    ) -> Self {
        let mut env: Vec<(String, String)> = env
            .into_iter()
            .filter(|(name, _)| name.starts_with("SDL_"))
            .collect();
        env.sort();
        env.dedup_by(|later, earlier| later.0 == earlier.0);
        Self { hints, env }
    }

    pub fn hints(&self) -> &[(String, String)] {
        &self.hints
    }

    pub fn env(&self) -> &[(String, String)] {
        &self.env
    }

    pub(super) fn fingerprint(&self) -> String {
        let pairs = |pairs: &[(String, String)]| {
            pairs
                .iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        format!("hints:\n{}\nenv:\n{}", pairs(&self.hints), pairs(&self.env))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Library {
    File(PathBuf),
    Sandbox {
        app_id: String,
        libraries: Vec<PathBuf>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumerateError {
    pub message: String,
}

impl EnumerateError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for EnumerateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for EnumerateError {}

pub trait PadEnumerator {
    fn enumerate(
        &self,
        library: &Library,
        setup: &Setup,
    ) -> Result<Vec<ConnectedPad>, EnumerateError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn only_the_variables_sdl_reads_are_kept_and_in_name_order() {
        let setup = Setup::new(
            Vec::new(),
            pairs(&[
                ("PATH", "/usr/bin"),
                ("SDL_JOYSTICK_DEVICE", "/dev/input/js0"),
                ("HOME", "/home/user"),
                ("SDL_GAMECONTROLLER_IGNORE_DEVICES", "0x28de/0x11ff"),
            ]),
        );

        assert_eq!(
            setup.env(),
            pairs(&[
                ("SDL_GAMECONTROLLER_IGNORE_DEVICES", "0x28de/0x11ff"),
                ("SDL_JOYSTICK_DEVICE", "/dev/input/js0"),
            ])
        );
    }

    #[test]
    fn environments_that_differ_only_in_what_sdl_ignores_are_the_same_setup() {
        let one = Setup::new(Vec::new(), pairs(&[("PWD", "/a"), ("SDL_X", "1")]));
        let other = Setup::new(Vec::new(), pairs(&[("SDL_X", "1"), ("PWD", "/b")]));

        assert_eq!(one.fingerprint(), other.fingerprint());
    }

    #[test]
    fn a_hint_or_a_variable_that_differs_is_another_setup() {
        let base = Setup::new(pairs(&[("SDL_A", "1")]), pairs(&[("SDL_X", "1")]));
        let hint = Setup::new(pairs(&[("SDL_A", "0")]), pairs(&[("SDL_X", "1")]));
        let var = Setup::new(pairs(&[("SDL_A", "1")]), pairs(&[("SDL_X", "2")]));

        assert_ne!(base.fingerprint(), hint.fingerprint());
        assert_ne!(base.fingerprint(), var.fingerprint());
    }
}
