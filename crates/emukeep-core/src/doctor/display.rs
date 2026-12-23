//! The display check: what was detected, the profile that matched and why. It is report-only for
//! what is unknown (a warning, never missing: apply and launch go on with `default`), and missing
//! only when `--profile` or `EMUKEEP_PROFILE` names a profile the intent does not have.
//!
//! The command that runs `doctor` detects the display and matches it, so this context reads no
//! display itself and names no `x11rb` or sysfs.

use super::{Check, Status};
use crate::display::Matched;

const NAME: &str = "display";

/// The check for what matching found, or the reason a forced profile was refused; none when there
/// was nothing to choose.
pub(super) fn check(found: Result<Option<Matched>, String>) -> Option<Check> {
    Some(match found {
        Err(why) => Check::new(NAME, Status::Missing, why)
            .fix("name a profile of the intent with --profile or EMUKEEP_PROFILE, or drop it"),
        Ok(None) => return None,
        Ok(Some(matched)) => {
            let unknown = matched.unknown_inputs();
            let detail = format!("profile `{}`: {}", matched.profile, matched.why);
            let mut check = if unknown.is_empty() {
                Check::new(NAME, Status::Ready, detail)
            } else {
                Check::new(NAME, Status::Warning, detail).fix(
                    "profiles whose rule needs an unknown input do not match; name one with --profile to force it",
                )
            };
            check.messages = matched.detection.lines();
            check
        }
    })
}
