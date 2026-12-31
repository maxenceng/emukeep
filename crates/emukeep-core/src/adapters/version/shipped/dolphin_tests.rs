use super::*;
use crate::adapters::version::{Lookup, Version};
use crate::intent::{NativeKey, Value};

fn version(text: &str) -> Version {
    dolphin().unwrap().version(text).expect("a Dolphin version")
}

fn gfx(key: &str) -> NativeKey {
    NativeKey::new("GFX.ini", Some("Settings"), key)
}

fn value(key: &str, at: &str, name: &str) -> Value {
    match dolphin().unwrap().enum_table(&gfx(key), &version(at)) {
        Lookup::Found(table) => table.values[name].clone(),
        other => panic!("{key} at {at}: {other:?}"),
    }
}

fn lookup(key: &str, at: &str) -> Lookup<()> {
    match dolphin().unwrap().enum_table(&gfx(key), &version(at)) {
        Lookup::Found(_) => Lookup::Found(()),
        Lookup::Unknown => Lookup::Unknown,
        Lookup::NotTabled => Lookup::NotTabled,
    }
}

#[test]
fn dolphin_aspect_ratio_has_names_from_the_first_release_checked_to_the_last() {
    assert_eq!(value("AspectRatio", "2407", "auto"), Value::Integer(0));
    assert_eq!(value("AspectRatio", "2407", "raw"), Value::Integer(6));
    assert_eq!(
        value("AspectRatio", "2609b", "force_wide"),
        Value::Integer(1)
    );
    assert_eq!(
        value("AspectRatio", "2609-207", "custom_stretch"),
        Value::Integer(5),
        "a dev build is inside the range of its month"
    );
}

#[test]
fn dolphin_enums_are_unknown_on_both_sides_of_the_releases_checked() {
    assert_eq!(lookup("AspectRatio", "2406"), Lookup::Unknown);
    assert_eq!(lookup("AspectRatio", "2407"), Lookup::Found(()));
    assert_eq!(lookup("AspectRatio", "2609b"), Lookup::Found(()));
    assert_eq!(lookup("AspectRatio", "2612"), Lookup::Found(()));
    assert_eq!(lookup("AspectRatio", "2612a"), Lookup::Found(()));
    assert_eq!(lookup("AspectRatio", "2612-114"), Lookup::Found(()));
    assert_eq!(lookup("AspectRatio", "2701"), Lookup::Unknown);
}

#[test]
fn dolphin_offers_twelve_times_the_resolution_up_to_the_last_release_checked() {
    let largest = |at: &str| match dolphin()
        .unwrap()
        .scale(&gfx("InternalResolution"), &version(at))
    {
        Lookup::Found(scale) => Some(scale.max),
        _ => None,
    };
    for at in ["2407", "2609b", "2612", "2612a", "2612-114"] {
        assert_eq!(largest(at), Some(12), "{at}");
    }
    assert_eq!(largest("2406"), None);
    assert_eq!(largest("2701"), None);
}

#[test]
fn dolphin_shader_compilation_mode_names_its_four_modes() {
    let at = ["2407", "2609b", "2609-207", "2612"];
    for version in at {
        let mode = |name| value("ShaderCompilationMode", version, name);
        assert_eq!(mode("synchronous"), Value::Integer(0));
        assert_eq!(mode("synchronous_ubershaders"), Value::Integer(1));
        assert_eq!(mode("asynchronous_ubershaders"), Value::Integer(2));
        assert_eq!(mode("asynchronous_skip_rendering"), Value::Integer(3));
    }
    assert_eq!(lookup("ShaderCompilationMode", "2406"), Lookup::Unknown);
    assert_eq!(lookup("ShaderCompilationMode", "2701"), Lookup::Unknown);
}

/// The version that dropped `key`, as the tables write it.
fn dropped_in(file: &str, section: &str, key: &str, at: &str) -> Option<String> {
    let key = NativeKey::new(file, Some(section), key);
    dolphin()
        .unwrap()
        .dropped(&key, &version(at))
        .map(|dropped| dolphin().unwrap().scheme().format(&dropped.from))
}

#[test]
fn dolphin_dropped_each_key_in_the_first_release_whose_source_lacks_it() {
    // (file, section, key, first release without it, the release before)
    let drops = [
        ("GFX.ini", "Settings", "UseFFV1", "2503", "2412"),
        ("Dolphin.ini", "Core", "AudioStretch", "2506", "2503a"),
        (
            "Dolphin.ini",
            "Core",
            "AudioStretchMaxLatency",
            "2506",
            "2503a",
        ),
        ("Dolphin.ini", "GBA", "Threads", "2606", "2603a"),
    ];
    for (file, section, key, release, before) in drops {
        assert_eq!(
            dropped_in(file, section, key, before),
            None,
            "{key} at {before}"
        );
        assert_eq!(
            dropped_in(file, section, key, release).as_deref(),
            Some(release),
            "{key} at {release}"
        );
        assert_eq!(
            dropped_in(file, section, key, "2609b").as_deref(),
            Some(release),
            "{key} at 2609b"
        );
    }
}

#[test]
fn dolphin_dropped_bb_dump_port_in_a_dev_build_before_the_release_that_lacks_it() {
    let at = |version| dropped_in("Dolphin.ini", "Core", "BBDumpPort", version);
    assert_eq!(at("2609"), None);
    assert_eq!(at("2609-206"), None, "one commit before the drop");
    assert_eq!(
        at("2609b"),
        None,
        "the hotfix branch does not hold master's commit"
    );
    assert_eq!(at("2609-207").as_deref(), Some("2609-207"));
    assert_eq!(at("2612").as_deref(), Some("2609-207"));
}

#[test]
fn dolphin_reads_sdl2_up_to_2506_and_sdl3_from_2509_with_the_hints_of_each_release() {
    let row = |at: &str| dolphin().unwrap().sdl(Some(&version(at))).expect("a row");
    let names =
        |at: &str| -> Vec<String> { row(at).hints.iter().map(|(name, _)| name.clone()).collect() };

    assert_eq!(row("2407").major, 2);
    assert_eq!(row("2506").major, 2);
    assert_eq!(row("2509").major, 3);
    assert!(names("2509").is_empty());
    assert_eq!(names("2512"), ["SDL_JOYSTICK_HIDAPI_GAMECUBE"]);
    assert_eq!(
        names("2603"),
        [
            "SDL_JOYSTICK_HIDAPI_COMBINE_JOY_CONS",
            "SDL_JOYSTICK_HIDAPI_VERTICAL_JOY_CONS",
            "SDL_JOYSTICK_HIDAPI_GAMECUBE"
        ]
    );
    assert_eq!(dolphin().unwrap().sdl(None).map(|row| row.major), Some(3));
}
