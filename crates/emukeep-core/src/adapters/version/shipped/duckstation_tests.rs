use super::*;
use crate::adapters::version::{Lookup, TranslationGap, Version};
use crate::intent::{NativeKey, Value};

fn version(text: &str) -> Version {
    duckstation()
        .unwrap()
        .version(text)
        .expect("a DuckStation version")
}

/// The files the tables are written for: the main config and a game's own file.
const FILES: [&str; 2] = ["settings.ini", "GameSettings.ini"];

fn key(file: &str, section: &str, key: &str) -> NativeKey {
    NativeKey::new(file, Some(section), key)
}

/// The name the intent's `key` is written under at build `at`.
fn written_as(key: &NativeKey, at: &str) -> Lookup<String> {
    match duckstation().unwrap().rename(key, &version(at)) {
        Lookup::Found(rename) => Lookup::Found(rename.written_as.clone()),
        Lookup::Unknown => Lookup::Unknown,
        Lookup::NotTabled => Lookup::NotTabled,
    }
}

fn is_dropped_at(key: &NativeKey, at: &str) -> bool {
    duckstation().unwrap().dropped(key, &version(at)).is_some()
}

#[test]
fn the_pgxp_depth_threshold_is_written_under_its_new_name_from_build_8722() {
    for file in FILES {
        let key = key(file, "GPU", "PGXPDepthClearThreshold");
        let found = |name: &str| Lookup::Found(name.to_owned());

        assert_eq!(
            written_as(&key, "0.1-2640"),
            Lookup::Unknown,
            "{file}: before the key"
        );
        assert_eq!(
            written_as(&key, "0.1-2641"),
            found("PGXPDepthClearThreshold")
        );
        assert_eq!(
            written_as(&key, "0.1-8721"),
            found("PGXPDepthClearThreshold")
        );
        assert_eq!(written_as(&key, "0.1-8722"), found("PGXPDepthThreshold"));
        assert_eq!(written_as(&key, "0.1-13119"), found("PGXPDepthThreshold"));
    }
}

#[test]
fn the_dma_and_run_ahead_hacks_are_written_in_cycles_from_build_12674() {
    for (old, new) in [
        ("DMAMaxSliceTicks", "DMAMaxSliceCycles"),
        ("DMAHaltTicks", "DMAHaltCycles"),
        ("GPUMaxRunAhead", "GPUMaxRunAheadCycles"),
    ] {
        for file in FILES {
            let key = key(file, "Hacks", old);
            let found = |name: &str| Lookup::Found(name.to_owned());

            assert_eq!(written_as(&key, "0.1-779"), Lookup::Unknown, "{old}");
            assert_eq!(written_as(&key, "0.1-780"), found(old), "{old}");
            assert_eq!(written_as(&key, "0.1-12673"), found(old), "{old}");
            assert_eq!(written_as(&key, "0.1-12674"), found(new), "{old}");
            assert_eq!(written_as(&key, "v0.1-12777"), found(new), "{old}");
            assert_eq!(
                written_as(&key, "0.1-13119-g77844bb79"),
                found(new),
                "{old}"
            );
        }
    }
}

#[test]
fn each_key_the_source_stopped_reading_is_dropped_from_the_build_that_did() {
    for (section, name, first_build) in [
        ("Display", "StretchVertically", 8568),
        ("GPU", "TrueColor", 8791),
        ("GPU", "ScaledDithering", 8791),
        ("GPU", "AccurateBlending", 8791),
        ("Display", "CustomAspectRatioNumerator", 9813),
        ("Display", "CustomAspectRatioDenominator", 9813),
        ("Console", "Enable8MBRAM", 12570),
    ] {
        for file in FILES {
            let key = key(file, section, name);
            assert!(
                !is_dropped_at(&key, &format!("0.1-{}", first_build - 1)),
                "{name} is read at the build before"
            );
            for at in [first_build, first_build + 1, 13119] {
                let dropped = duckstation()
                    .unwrap()
                    .dropped(&key, &version(&format!("0.1-{at}")))
                    .unwrap_or_else(|| panic!("{file} {name} at {at}"));
                assert_eq!(
                    duckstation().unwrap().scheme().format(&dropped.from),
                    format!("0.1-{first_build}"),
                    "{name}"
                );
                let translated = |value| {
                    duckstation()
                        .unwrap()
                        .translate(&key, value, &version(&format!("0.1-{at}")))
                        .map(|_| ())
                };
                assert_eq!(
                    translated(Some(&Value::Boolean(true))),
                    Err(TranslationGap::KeyDropped),
                    "{name}: a value is refused"
                );
                assert_eq!(translated(None), Ok(()), "{name}: unsetting it is not");
            }
        }
    }
}

#[test]
fn a_renamed_key_is_not_a_dropped_one_and_the_other_way_round() {
    let renamed = key("settings.ini", "GPU", "PGXPDepthClearThreshold");
    let dropped = key("settings.ini", "Display", "StretchVertically");
    assert!(!is_dropped_at(&renamed, "0.1-13119"));
    assert_eq!(written_as(&dropped, "0.1-8000"), Lookup::NotTabled);
}

#[test]
fn duckstation_versions_are_read_as_commit_counts_since_its_tag() {
    assert_eq!(
        duckstation().unwrap().scheme(),
        VersionScheme::CommitsSinceTag
    );
}

#[test]
fn duckstation_reads_sdl3_from_build_8522_and_turns_the_xbox_driver_on_from_9484() {
    let row = |at: &str| {
        duckstation()
            .unwrap()
            .sdl(Some(&version(at)))
            .expect("a row")
    };
    let has_xbox = |at: &str| {
        row(at)
            .hints
            .iter()
            .any(|(name, value)| name == "SDL_JOYSTICK_HIDAPI_XBOX" && value == "1")
    };

    assert_eq!(row("0.1-8521").major, 2);
    assert_eq!(row("0.1-8522").major, 3);
    assert!(!has_xbox("0.1-9483"));
    assert!(has_xbox("0.1-9484"));
}
