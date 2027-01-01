use super::{Check, Status};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutoMapFinding {
    NotInstalled,
    Unreadable(String),
    Read(Vec<AutoMapState>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoMapState {
    pub emulator: String,
    pub launcher_value: Option<String>,
    pub app_value: String,
    pub on: bool,
    pub on_after_emudeck_applies: bool,
}

pub(super) fn checks(finding: &AutoMapFinding) -> Vec<Check> {
    match finding {
        AutoMapFinding::NotInstalled => vec![Check::new(
            "EmuDeck AutoMap",
            Status::Ready,
            "does not apply: EmuDeck is not installed",
        )],
        AutoMapFinding::Unreadable(why) => vec![
            Check::new(
                "EmuDeck AutoMap",
                Status::Warning,
                format!("cannot be read, so whether AutoMap is on is not known: {why}"),
            )
            .fix("repair or remove the file, or let EmuDeck write it again"),
        ],
        AutoMapFinding::Read(states) => {
            let mut checks: Vec<Check> = states.iter().map(emulator).collect();
            checks.push(agreement(states));
            checks
        }
    }
}

fn emulator(state: &AutoMapState) -> Check {
    let name = &state.emulator;
    let held = match state.launcher_value.as_deref() {
        None => "unset",
        Some("") => "empty",
        Some(value) => value,
    };
    let check = format!("AutoMap of {name}");
    if state.on {
        Check::new(
            check,
            Status::Warning,
            format!(
                "on: EmuDeck's launcher rewrites {name}'s pad bindings at each launch (settings.sh: {held})"
            ),
        )
        .fix(format!(
            "turn AutoMap off for {name} in EmuDeck's settings: a binding `pads` writes is replaced at the next launch through EmuDeck"
        ))
    } else {
        Check::new(
            check,
            Status::Ready,
            format!(
                "off: EmuDeck's launcher leaves {name}'s pad bindings alone (settings.sh: {held})"
            ),
        )
    }
}

fn agreement(states: &[AutoMapState]) -> Check {
    let check = "EmuDeck settings agree";
    let says = |on| if on { "on" } else { "off" };
    let apart: Vec<String> = states
        .iter()
        .filter(|state| state.on != state.on_after_emudeck_applies)
        .map(|state| {
            format!(
                "settings.json and settings.sh disagree about {}: settings.sh gives {} now and settings.json would give {} when EmuDeck applies its settings again",
                state.emulator,
                says(state.on),
                says(state.on_after_emudeck_applies)
            )
        })
        .collect();
    if apart.is_empty() {
        return Check::new(
            check,
            Status::Ready,
            "settings.json and settings.sh agree on AutoMap",
        );
    }
    Check::new(check, Status::Warning, apart.join("; ")).fix(
        "set the toggle in both files, as an emukeep.toml entry on the key in settings.json does",
    )
}
