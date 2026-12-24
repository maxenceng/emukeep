//! Refusing to write what a target that runs would overwrite, as every command that writes a
//! target's files does.

use super::RunState;

/// Why `name` must not be written now, when it must not, for the command `writer` that would write
/// it: it runs, and would overwrite what is written when it exits; or whether it runs is not
/// known, as the running processes could not be listed, unless `force` vouches that it does not.
/// A target known to run is refused with `force` too.
pub fn running_refusal(name: &str, state: RunState, force: bool, writer: &str) -> Option<String> {
    match state {
        RunState::Running => Some(format!(
            "{name} is running: close it first, as it would overwrite what {writer} writes when it exits"
        )),
        RunState::CannotList if !force => Some(format!(
            "whether {name} runs is not known, as the running processes could not be listed: close it, then run again with --force"
        )),
        RunState::CannotList | RunState::NotRunning | RunState::Undeclared => None,
    }
}
