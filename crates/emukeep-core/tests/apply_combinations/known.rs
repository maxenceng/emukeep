//! The cases that fail because of a defect not fixed yet, each as narrow as the defect is known to
//! be, and the verdict on a run: an unlisted failure fails, and so does a listed case that passes.

use crate::check::{Case, Run};

pub struct Known {
    pub target: &'static str,
    /// What goes wrong, in words.
    pub symptom: &'static str,
    /// The cases it shows in: every one of them must fail this way.
    pub shows_in: fn(&Case) -> bool,
    /// What the failure of each says.
    pub says: &'static str,
}

/// A combination applied to the untouched home that has a game's layout and its own entry on a key
/// that layout writes.
fn game_entry_beside_game_layout(case: &Case) -> bool {
    case.from.is_none()
        && case.forbidden.is_none()
        && ["game layout", "game native"]
            .iter()
            .all(|kind| case.to.contains(kind))
}

fn global_entry_on_a_hotkey(case: &Case) -> bool {
    case.forbidden == Some("a global entry on a hotkey's key")
}

const fn overridden(target: &'static str, symptom: &'static str, says: &'static str) -> Known {
    Known {
        target,
        symptom,
        shows_in: game_entry_beside_game_layout,
        says,
    }
}

const fn hotkey_not_refused(target: &'static str) -> Known {
    Known {
        target,
        symptom: "a global native entry on a key `[hotkeys]` writes is not refused, and the hotkey \
                  replaces its value",
        shows_in: global_entry_on_a_hotkey,
        says: "expected `also written by`: not refused",
    }
}

pub const ALL: &[Known] = &[
    overridden(
        "cemu",
        "a game's own `controller1` loses to the profile of the game's layout",
        "gameProfiles/00050000101c9500.ini Controller/controller1 is Some([\"emukeep-wiiu-00050000101c9500\"])",
    ),
    overridden(
        "eden",
        "a game's own `player_0_profile_name` loses to the profile of the game's layout",
        "custom/01007300020FA000.ini Controls/player_0_profile_name is Some([\"emukeep-switch-01007300020FA000\"])",
    ),
    overridden(
        "dolphin",
        "a game's own `PadProfile1` loses to the profile of the game's layout",
        "GameSettings/GALE01.ini Controls/PadProfile1 is Some([\"emukeep-gamecube-GALE01\"])",
    ),
    overridden(
        "retroarch",
        "a game's own button in a core's override file loses to the game's layout",
        "Flycast/Crazy Taxi.cfg /input_player1_a_btn is Some([\"\\\"0\\\"\"])",
    ),
    overridden(
        "pcsx2",
        "a game's own `InputProfileName` loses to the profile of the game's layout",
        "SLUS-21269_28703748.ini EmuCore/InputProfileName is Some([\"emukeep-ps2-SLUS-21269_28703748\"])",
    ),
    overridden(
        "duckstation",
        "a game's own `InputProfileName` loses to the profile of the game's layout",
        "SLUS-00594.ini ControllerPorts/InputProfileName is Some([\"emukeep-ps1-SLUS-00594\"])",
    ),
    overridden(
        "ryubing",
        "a game's own `use_input_global_config` loses to the game's layout",
        "01007300020fa000/Config.json /use_input_global_config is Some([\"false\"])",
    ),
    hotkey_not_refused("eden"),
    hotkey_not_refused("dolphin"),
    hotkey_not_refused("retroarch"),
    hotkey_not_refused("pcsx2"),
    hotkey_not_refused("duckstation"),
];

/// What is wrong with `run` of `target`, given what is `known`; nothing when every failure is
/// listed and every listed case fails.
pub fn verdict(target: &str, run: &Run, known: &[Known]) -> Vec<String> {
    let mine: Vec<&Known> = known
        .iter()
        .filter(|entry| entry.target == target)
        .collect();
    let mut wrong = Vec::new();
    for (case, problems) in &run.cases {
        let listed: Vec<_> = mine.iter().filter(|entry| (entry.shows_in)(case)).collect();
        for problem in problems {
            if !listed.iter().any(|entry| problem.contains(entry.says)) {
                wrong.push(format!("not listed: {case}: {problem}"));
            }
        }
        for entry in listed {
            if !problems.iter().any(|problem| problem.contains(entry.says)) {
                wrong.push(format!(
                    "listed and passes: {case}: {} (take it off the list if it is fixed)",
                    entry.symptom
                ));
            }
        }
    }
    for entry in mine {
        if !run.cases.keys().any(|case| (entry.shows_in)(case)) {
            wrong.push(format!("listed and no case: {}", entry.symptom));
        }
    }
    // A broken rule shows in thousands of cases, and the first few say which.
    if wrong.len() > 20 {
        let more = wrong.len() - 20;
        wrong.truncate(20);
        wrong.push(format!("and {more} more"));
    }
    wrong
}
