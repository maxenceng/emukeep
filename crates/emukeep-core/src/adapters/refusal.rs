use super::RunState;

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
