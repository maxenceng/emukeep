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

/// The variable that points the quit combo at another `/dev/input` than the machine's, for the
/// tests that run the binary: they hand it a fixture so no real pad is read.
pub const DEV_INPUT_VARIABLE: &str = "EMUKEEP_DEV_INPUT";

/// Where the evdev nodes are: `/dev/input`, or what `EMUKEEP_DEV_INPUT` points at.
pub fn dev_input() -> PathBuf {
    std::env::var_os(DEV_INPUT_VARIABLE).map_or_else(|| PathBuf::from("/dev/input"), PathBuf::from)
}

/// The root of sysfs: `/sys`, or what `EMUKEEP_SYSFS` points at. The `Host` reads the firmware
/// under it, and detection the GPU.
pub fn sysfs() -> PathBuf {
    std::env::var_os(SYSFS_VARIABLE).map_or_else(|| PathBuf::from("/sys"), PathBuf::from)
}

/// What the display is now, on a machine that `deck` says is a Steam Deck or not (the `Host`'s
/// verdict, the one rule for it). Read once for a command.
pub fn detection(deck: bool) -> Detection {
    let env = |name: &str| std::env::var_os(name);
    detect(&Sources {
        env: &env,
        sysfs: &sysfs(),
        deck,
        x11: &SystemX11,
        hyprland: &SystemHyprland,
    })
}

/// The name of a forced profile, and what forced it.
pub type ForcedName = (String, &'static str);

/// The profile forced by `--profile`, else by `EMUKEEP_PROFILE`; the flag wins, and an empty
/// variable forces nothing. A variable that is not UTF-8 names no profile emukeep can look for,
/// so it is refused as an unknown name is, rather than taken to force nothing.
pub fn forced(
    flag: Option<&str>,
    env: &dyn Fn(&str) -> Option<OsString>,
) -> Result<Option<ForcedName>, String> {
    if let Some(name) = flag {
        return Ok(Some((name.to_owned(), "--profile")));
    }
    match env(PROFILE_VARIABLE).map(OsString::into_string) {
        None => Ok(None),
        Some(Ok(name)) if name.is_empty() => Ok(None),
        Some(Ok(name)) => Ok(Some((name, PROFILE_VARIABLE))),
        Some(Err(value)) => Err(format!(
            "{PROFILE_VARIABLE} is not UTF-8 ({}), so it names no display profile",
            value.to_string_lossy()
        )),
    }
}

/// The profile of `intent` that applies to `detection`, `None` when there is nothing to choose,
/// or why the forced one is refused.
pub fn matched(
    intent: &Intent,
    detection: &Detection,
    forced: &Result<Option<ForcedName>, String>,
) -> Result<Option<Matched>, String> {
    let forced = forced.as_ref().map_err(Clone::clone)?;
    match_profile(
        intent.profiles(),
        detection,
        forced.as_ref().map(|(name, by)| Forced { name, by }),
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
            Ok(Some(("tv".to_owned(), "--profile")))
        );
    }

    #[test]
    fn the_variable_forces_a_profile_when_there_is_no_flag() {
        assert_eq!(
            forced(None, &env(Some("deck"))),
            Ok(Some(("deck".to_owned(), PROFILE_VARIABLE)))
        );
    }

    #[test]
    fn an_empty_or_unset_variable_forces_nothing() {
        assert_eq!(forced(None, &env(Some(""))), Ok(None));
        assert_eq!(forced(None, &env(None)), Ok(None));
    }

    #[test]
    fn a_variable_that_is_not_utf8_is_refused_naming_it() {
        use std::os::unix::ffi::OsStringExt;
        let env =
            |name: &str| (name == PROFILE_VARIABLE).then(|| OsString::from_vec(vec![b't', 0xff]));

        let refusal = forced(None, &env).expect_err("not UTF-8");

        assert!(refusal.contains(PROFILE_VARIABLE), "{refusal}");
        assert_eq!(
            forced(Some("tv"), &env).map(|f| f.is_some()),
            Ok(true),
            "the flag wins"
        );
    }
}
