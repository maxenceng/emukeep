use super::{Check, Status};
use crate::display::Matched;

const NAME: &str = "display";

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
