//! The display, as this machine has it: reads it with the real X server, Hyprland socket and
//! sysfs, and matches the intent's profiles against it. `emukeep-core` reads none of these
//! itself, so the composition root builds the sources and hands the verdict to `apply` and
//! `doctor` as a value.

use std::ffi::OsString;
use std::path::PathBuf;

use emukeep_core::display::{
    Detection, Forced, Matched, Sources, SystemHyprland, SystemX11, detect, match_profile,
};
use emukeep_core::intent::Intent;

/// The variable that forces a profile, below `--profile`.
pub const PROFILE_VARIABLE: &str = "EMUKEEP_PROFILE";

/// The variable that points detection at another sysfs than `/sys`, for the tests that run the
/// binary: they hand it a fixture so the machine's own hardware never decides one.
pub const SYSFS_VARIABLE: &str = "EMUKEEP_SYSFS";

/// What the display is now. Read once for a command.
pub fn detection() -> Detection {
    let env = |name: &str| std::env::var_os(name);
    let sysfs = env(SYSFS_VARIABLE).map_or_else(|| PathBuf::from("/sys"), PathBuf::from);
    detect(&Sources {
        env: &env,
        sysfs: &sysfs,
        x11: &SystemX11,
        hyprland: &SystemHyprland,
    })
}

/// The profile forced by `--profile`, else by `EMUKEEP_PROFILE`; the flag wins, and an empty
/// variable forces nothing. The name, and what it came from.
pub fn forced(
    flag: Option<&str>,
    env: &dyn Fn(&str) -> Option<OsString>,
) -> Option<(String, &'static str)> {
    if let Some(name) = flag {
        return Some((name.to_owned(), "--profile"));
    }
    env(PROFILE_VARIABLE)
        .and_then(|value| value.into_string().ok())
        .filter(|name| !name.is_empty())
        .map(|name| (name, PROFILE_VARIABLE))
}

/// The profile of `intent` that applies to `detection`, or why the forced one is refused.
pub fn matched(
    intent: &Intent,
    detection: &Detection,
    forced: Option<&(String, &'static str)>,
) -> Result<Matched, String> {
    match_profile(
        intent.profiles(),
        detection,
        forced.map(|(name, by)| Forced { name, by }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(value: Option<&'static str>) -> impl Fn(&str) -> Option<OsString> {
        move |name| (name == PROFILE_VARIABLE).then(|| value.map(OsString::from))?
    }

    #[test]
    fn the_flag_wins_over_the_variable() {
        assert_eq!(
            forced(Some("tv"), &env(Some("deck"))),
            Some(("tv".to_owned(), "--profile"))
        );
    }

    #[test]
    fn the_variable_forces_a_profile_when_there_is_no_flag() {
        assert_eq!(
            forced(None, &env(Some("deck"))),
            Some(("deck".to_owned(), PROFILE_VARIABLE))
        );
    }

    #[test]
    fn an_empty_or_unset_variable_forces_nothing() {
        assert_eq!(forced(None, &env(Some(""))), None);
        assert_eq!(forced(None, &env(None)), None);
    }
}
