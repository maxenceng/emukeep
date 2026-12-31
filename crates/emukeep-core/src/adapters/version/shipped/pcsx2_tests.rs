use super::*;
use crate::adapters::version::{Lookup, Version};
use crate::intent::{NativeKey, Value};

fn version(text: &str) -> Version {
    pcsx2().unwrap().version(text).expect("a PCSX2 version")
}

/// A key of `PCSX2.ini`; the tables hold each of the three enums for a game's own file as well.
fn key(file: &str, section: &str, key: &str) -> NativeKey {
    NativeKey::new(file, Some(section), key)
}

fn value(key: &NativeKey, at: &str, name: &str) -> Value {
    match pcsx2().unwrap().enum_table(key, &version(at)) {
        Lookup::Found(table) => table.values[name].clone(),
        other => panic!("{key} at {at}: {other:?}"),
    }
}

fn lookup(key: &NativeKey, at: &str) -> Lookup<()> {
    match pcsx2().unwrap().enum_table(key, &version(at)) {
        Lookup::Found(_) => Lookup::Found(()),
        Lookup::Unknown => Lookup::Unknown,
        Lookup::NotTabled => Lookup::NotTabled,
    }
}

const FILES: [&str; 2] = ["PCSX2.ini", "GameSettings.ini"];

#[test]
fn renderer_gains_vulkan_metal_and_direct3d_12_in_the_releases_that_added_them() {
    for file in FILES {
        let renderer = key(file, "EmuCore/GS", "Renderer");
        let has = |at: &str, name: &str| match pcsx2().unwrap().enum_table(&renderer, &version(at))
        {
            Lookup::Found(table) => table.values.contains_key(name),
            other => panic!("{at}: {other:?}"),
        };

        // Auto, Direct3D 11, the null renderer, OpenGL and the software renderer are the first.
        assert_eq!(value(&renderer, "1.7.2187", "auto"), Value::Integer(-1));
        assert_eq!(value(&renderer, "1.7.2187", "dx11"), Value::Integer(3));
        assert_eq!(value(&renderer, "1.7.2187", "null"), Value::Integer(11));
        assert_eq!(value(&renderer, "1.7.2187", "ogl"), Value::Integer(12));
        assert_eq!(value(&renderer, "1.7.2187", "sw"), Value::Integer(13));

        assert!(!has("1.7.2207", "vk") && has("1.7.2208", "vk"), "{file}");
        assert!(
            !has("1.7.2548", "metal") && has("1.7.2549", "metal"),
            "{file}"
        );
        assert!(
            !has("1.7.2604", "dx12") && has("1.7.2605", "dx12"),
            "{file}"
        );
        assert_eq!(value(&renderer, "1.7.2208", "vk"), Value::Integer(14));
        assert_eq!(value(&renderer, "1.7.2549", "metal"), Value::Integer(17));
        assert_eq!(value(&renderer, "1.7.2605", "dx12"), Value::Integer(15));
        // The last range holds every release through the 2.9 nightlies.
        assert_eq!(value(&renderer, "2.0.0", "dx12"), Value::Integer(15));
        assert_eq!(value(&renderer, "2.9.226", "vk"), Value::Integer(14));
        assert_eq!(value(&renderer, "2.9.226", "auto"), Value::Integer(-1));
    }
}

#[test]
fn renderer_is_unknown_before_the_first_release_checked_and_from_2_10() {
    for file in FILES {
        let renderer = key(file, "EmuCore/GS", "Renderer");
        assert_eq!(lookup(&renderer, "1.7.2186"), Lookup::Unknown, "{file}");
        assert_eq!(lookup(&renderer, "1.7.2187"), Lookup::Found(()), "{file}");
        assert_eq!(lookup(&renderer, "2.9.226"), Lookup::Found(()), "{file}");
        assert_eq!(lookup(&renderer, "2.9.999"), Lookup::Found(()), "{file}");
        assert_eq!(lookup(&renderer, "2.10"), Lookup::Unknown, "{file}");
        assert_eq!(lookup(&renderer, "2.10.1"), Lookup::Unknown, "{file}");
    }
}

#[test]
fn accurate_blending_unit_called_its_top_level_ultra_until_it_was_renamed_maximum() {
    for file in FILES {
        let unit = key(file, "EmuCore/GS", "accurate_blending_unit");
        let names = |at: &str| match pcsx2().unwrap().enum_table(&unit, &version(at)) {
            Lookup::Found(table) => table.values.keys().cloned().collect::<Vec<_>>(),
            other => panic!("{at}: {other:?}"),
        };
        let levels = ["minimum", "basic", "medium", "high", "full"];

        for (at, top) in [
            ("1.7.2187", "ultra"),
            ("1.7.2653", "ultra"),
            ("1.7.2654", "maximum"),
            ("2.9.226", "maximum"),
        ] {
            assert_eq!(value(&unit, at, top), Value::Integer(5), "{file} {at}");
            for (n, level) in levels.iter().enumerate() {
                assert_eq!(value(&unit, at, level), Value::Integer(n as i64));
            }
            assert_eq!(names(at).len(), 6, "{file} {at}: {:?}", names(at));
        }
        assert!(!names("1.7.2653").contains(&"maximum".to_owned()));
        assert!(!names("1.7.2654").contains(&"ultra".to_owned()));
        assert_eq!(lookup(&unit, "1.7.2186"), Lookup::Unknown);
        assert_eq!(lookup(&unit, "2.10"), Lookup::Unknown);
    }
}

#[test]
fn ee_cycle_rate_names_its_seven_rates_from_the_release_that_labelled_them() {
    for file in FILES {
        let rate = key(file, "EmuCore/Speedhacks", "EECycleRate");
        for at in ["1.7.3624", "2.0.0", "2.9.226"] {
            for (name, native) in [
                ("underclock_50", -3),
                ("underclock_60", -2),
                ("underclock_75", -1),
                ("normal_speed", 0),
                ("overclock_130", 1),
                ("overclock_180", 2),
                ("overclock_300", 3),
            ] {
                assert_eq!(
                    value(&rate, at, name),
                    Value::Integer(native),
                    "{file} {at}"
                );
            }
        }
        assert_eq!(lookup(&rate, "1.7.3623"), Lookup::Unknown, "{file}");
        assert_eq!(lookup(&rate, "1.7.3624"), Lookup::Found(()), "{file}");
        assert_eq!(lookup(&rate, "2.9.226"), Lookup::Found(()), "{file}");
        assert_eq!(lookup(&rate, "2.10"), Lookup::Unknown, "{file}");
    }
}

/// The name the intent's `OutputVolume` is written under at `at`.
fn written_as(at: &str) -> Lookup<String> {
    let volume = key("PCSX2.ini", "SPU2/Output", "OutputVolume");
    match pcsx2().unwrap().rename(&volume, &version(at)) {
        Lookup::Found(rename) => Lookup::Found(rename.written_as.clone()),
        Lookup::Unknown => Lookup::Unknown,
        Lookup::NotTabled => Lookup::NotTabled,
    }
}

#[test]
fn the_output_volume_is_written_as_standard_volume_from_2_5_220() {
    let found = |name: &str| Lookup::Found(name.to_owned());
    assert_eq!(written_as("1.7.5776"), Lookup::Unknown, "before the key");
    assert_eq!(written_as("1.7.5777"), found("OutputVolume"));
    assert_eq!(written_as("2.5.219"), found("OutputVolume"));
    assert_eq!(written_as("2.5.220"), found("StandardVolume"));
    assert_eq!(written_as("2.9.226"), found("StandardVolume"));
    assert_eq!(
        written_as("2.10"),
        Lookup::Unknown,
        "not read from there on"
    );
}

#[test]
fn mcd_folder_auto_manage_is_dropped_from_2_7_64() {
    let key = key("PCSX2.ini", "EmuCore", "McdFolderAutoManage");
    let dropped = |at: &str| {
        pcsx2()
            .unwrap()
            .dropped(&key, &version(at))
            .map(|dropped| pcsx2().unwrap().scheme().format(&dropped.from))
    };
    assert_eq!(dropped("2.7.63"), None);
    assert_eq!(dropped("2.7.64").as_deref(), Some("2.7.64"));
    assert_eq!(dropped("2.9.226").as_deref(), Some("2.7.64"));
    assert_eq!(dropped("2.10").as_deref(), Some("2.7.64"));
}

#[test]
fn pcsx2_reads_sdl3_from_2_3_198() {
    let major = |at: &str| {
        pcsx2()
            .unwrap()
            .sdl(Some(&version(at)))
            .map(|row| row.major)
    };

    assert_eq!(major("2.0.0"), Some(2));
    assert_eq!(major("2.3.197"), Some(2));
    assert_eq!(major("2.3.198"), Some(3));
    assert_eq!(major("2.9.258"), Some(3));
}
