//! EmuDeck's AutoMap state, read from the EmuDeck adapter and handed to `doctor` as a value.
//!
//! The adapter reads no other target and `doctor` names no frontend's types, so this crate, which
//! holds them both, is where the one becomes the other.

use std::collections::BTreeMap;

use emukeep_core::adapters::{AutoMap, EmuDeckAdapter};
use emukeep_core::doctor::{AutoMapFinding, AutoMapState};

use crate::pads::{AutoMapState as PadsAutoMapState, AutoMapView};

/// What reading AutoMap on this machine found.
pub fn finding(emudeck: &EmuDeckAdapter) -> AutoMapFinding {
    match emudeck.automap() {
        Ok(None) => AutoMapFinding::NotInstalled,
        Ok(Some(states)) => AutoMapFinding::Read(states.into_iter().map(state).collect()),
        Err(err) => AutoMapFinding::Unreadable(err.to_string()),
    }
}

/// What reading AutoMap on this machine found, as `pads` reads it: whether each emulator's pad
/// bindings are rewritten at each launch, and which setting turns that off.
pub fn view(emudeck: &EmuDeckAdapter, home: &std::path::Path) -> AutoMapView {
    match emudeck.automap() {
        Ok(None) => AutoMapView::Known(BTreeMap::new()),
        Ok(Some(states)) => AutoMapView::Known(
            states
                .into_iter()
                .map(|automap| {
                    let setting = format!(
                        "`{}` in {}",
                        automap.emulator.json_setting(),
                        home.join(".config/EmuDeck/settings.json").display()
                    );
                    (
                        automap.emulator.name().to_owned(),
                        PadsAutoMapState {
                            on: automap.on,
                            setting,
                        },
                    )
                })
                .collect(),
        ),
        Err(err) => AutoMapView::Unreadable(err.to_string()),
    }
}

fn state(automap: AutoMap) -> AutoMapState {
    AutoMapState {
        emulator: automap.emulator.name().to_owned(),
        launcher_value: automap.launcher_value,
        app_value: automap.app_value,
        on: automap.on,
        on_after_emudeck_applies: automap.on_after_emudeck_applies,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use emukeep_core::adapters::Host;

    use super::*;

    fn emudeck(home: &Path, product: Option<&str>) -> EmuDeckAdapter {
        let host = Host {
            product_name: product.map(str::to_owned),
            ..Host::at(home)
        };
        EmuDeckAdapter::new("emudeck", host)
    }

    fn settings(home: &Path, json: &str, sh: &str) {
        let dir = home.join(".config/EmuDeck");
        fs::create_dir_all(&dir).expect("create the EmuDeck dir");
        fs::write(dir.join("settings.json"), json).expect("write settings.json");
        fs::write(dir.join("settings.sh"), sh).expect("write settings.sh");
    }

    #[test]
    fn a_home_without_emudeck_is_not_installed() {
        let home = tempfile::tempdir().expect("temp dir");

        assert_eq!(
            finding(&emudeck(home.path(), None)),
            AutoMapFinding::NotInstalled
        );
    }

    #[test]
    fn the_adapters_state_reaches_doctor_as_it_is_for_each_emulator() {
        let home = tempfile::tempdir().expect("temp dir");
        settings(
            home.path(),
            "{\"automap\": {\"dolphin\": false, \"cemu\": true, \"yuzu\": false}}\n",
            "autoMapDolphin=false\nautoMapCemu=\nautoMapSwitch=true\n",
        );

        let found = finding(&emudeck(home.path(), Some("Jupiter")));

        let AutoMapFinding::Read(states) = found else {
            panic!("{found:?}");
        };
        let seen: Vec<_> = states
            .iter()
            .map(|s| {
                (
                    s.emulator.as_str(),
                    s.on,
                    s.on_after_emudeck_applies,
                    s.launcher_value.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                ("dolphin", false, false, Some("false")),
                // Empty is off on a Deck, and the json would make it on.
                ("cemu", false, true, Some("")),
                ("ryubing", true, false, Some("true")),
            ]
        );
    }

    #[test]
    fn a_file_that_cannot_be_read_is_told_to_doctor_with_its_reason() {
        let home = tempfile::tempdir().expect("temp dir");
        settings(
            home.path(),
            "{}\n",
            "autoMapDolphin=false\nnot an assignment\n",
        );

        let found = finding(&emudeck(home.path(), None));

        let AutoMapFinding::Unreadable(why) = found else {
            panic!("{found:?}");
        };
        assert!(why.contains("settings.sh:2"), "{why}");
    }
}
