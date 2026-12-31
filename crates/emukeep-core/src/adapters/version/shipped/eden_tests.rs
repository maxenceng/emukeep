//! The keys Eden dropped, each at the first release whose source no longer has it, with a
//! version on both sides of every boundary.

use super::*;
use crate::adapters::version::Version;
use crate::intent::NativeKey;

fn version(text: &str) -> Version {
    eden().unwrap().version(text).expect("an Eden version")
}

/// The release that dropped the key, when `at` is at or after it.
fn dropped(file: &str, section: &str, key: &str, at: &str) -> Option<String> {
    let key = NativeKey::new(file, Some(section), key);
    eden()
        .unwrap()
        .dropped(&key, &version(at))
        .map(|dropped| eden().unwrap().scheme().format(&dropped.from))
}

/// Each key, its sections, and the first release without it; the keys Eden saves per game are in
/// both files.
const SWITCHABLE: [(&str, &str, &str, &str); 4] = [
    ("Cpu", "cpu_debug_mode", "0.0.3", "0.0.4-rc1"),
    ("Cpu", "use_fast_cpu_time", "0.0.4", "0.1.0-rc1"),
    ("Renderer", "use_fast_gpu_time", "0.0.4", "0.1.0-rc1"),
    ("Renderer", "shader_backend", "0.1.0-rc1", "0.1.0"),
];

#[test]
fn a_switchable_key_is_dropped_from_the_release_that_removed_it_in_both_files() {
    for file in ["qt-config.ini", "custom.ini"] {
        for (section, key, before, from) in SWITCHABLE {
            assert_eq!(dropped(file, section, key, before), None, "{file} {key}");
            assert_eq!(
                dropped(file, section, key, from).as_deref(),
                Some(from),
                "{file} {key}"
            );
            assert_eq!(
                dropped(file, section, key, "0.2.1").as_deref(),
                Some(from),
                "{file} {key} stays dropped"
            );
        }
    }
}

#[test]
fn a_candidate_is_before_its_release_when_a_key_is_dropped_in_the_candidate() {
    assert_eq!(
        dropped("qt-config.ini", "Cpu", "cpu_debug_mode", "0.0.3-rc3"),
        None
    );
    assert!(dropped("qt-config.ini", "Cpu", "cpu_debug_mode", "0.0.4-rc1").is_some());
}

#[test]
fn the_keys_only_the_global_file_holds_are_dropped_from_the_first_release_after_0_2_1() {
    for (section, key) in [
        ("Debugging", "dump_shaders"),
        ("UIGameList", "show_compat"),
        ("UI", "disableControllerApplet"),
    ] {
        assert_eq!(
            dropped("qt-config.ini", section, key, "0.2.1"),
            None,
            "{key}"
        );
        assert_eq!(
            dropped("qt-config.ini", section, key, "0.2.2-rc0").as_deref(),
            Some("0.2.2-rc0"),
            "{key}"
        );
        assert!(
            dropped("custom.ini", section, key, "0.2.2").is_none(),
            "{key}"
        );
    }
}

#[test]
fn eden_reads_sdl2_in_every_release_checked_and_sdl3_after_0_2_1() {
    let major = |at: &str| eden().unwrap().sdl(Some(&version(at))).map(|row| row.major);

    assert_eq!(major("0.0.3-rc1"), Some(2));
    assert_eq!(major("0.2.1"), Some(2));
    assert_eq!(major("0.2.2-rc1"), Some(3));
    assert_eq!(eden().unwrap().sdl(None).map(|row| row.major), Some(3));
}

#[test]
fn eden_reads_compressed_files_from_0_2_2_rc0_and_not_in_any_release_before() {
    let reads = |at: &str| eden().unwrap().reads_compressed(Some(&version(at)));

    assert!(!reads("0.0.3-rc1"));
    assert!(!reads("0.2.1"));
    assert!(reads("0.2.2-rc0"));
    assert!(reads("0.2.2"));
    assert!(!eden().unwrap().reads_compressed(None));
}
