//! Azahar's tables: each enum's names, the renamed vsync key and the dropped one, with a version
//! on both sides of every boundary.

use super::*;
use crate::adapters::version::{Lookup, Version};
use crate::intent::{NativeKey, Value};

const FILES: [&str; 2] = ["qt-config.ini", "custom.ini"];

fn version(text: &str) -> Version {
    azahar().unwrap().version(text).expect("an Azahar version")
}

fn key(file: &str, section: &str, key: &str) -> NativeKey {
    NativeKey::new(file, Some(section), key)
}

fn value(file: &str, section: &str, name: &str, at: &str, word: &str) -> Value {
    match azahar()
        .unwrap()
        .enum_table(&key(file, section, name), &version(at))
    {
        Lookup::Found(table) => table.values[word].clone(),
        other => panic!("{name} at {at}: {other:?}"),
    }
}

fn found(file: &str, section: &str, name: &str, at: &str) -> bool {
    matches!(
        azahar()
            .unwrap()
            .enum_table(&key(file, section, name), &version(at)),
        Lookup::Found(_)
    )
}

#[test]
fn a_layout_name_is_the_index_the_desktop_build_reads() {
    for file in FILES {
        for (word, index) in [("default", 0), ("single", 1), ("separate_windows", 4)] {
            assert_eq!(
                value(file, "Layout", "layout_option", "2127.1.1", word),
                Value::Integer(index),
                "{file} {word}"
            );
        }
        assert_eq!(
            value(file, "Layout", "layout_option", "2127.1.1", "hybrid"),
            Value::Integer(5)
        );
        assert_eq!(
            value(file, "Layout", "layout_option", "2120", "custom"),
            Value::Integer(6)
        );
    }
}

#[test]
fn the_graphics_api_and_the_texture_filter_keep_their_indexes_from_2120_to_2128_0_alpha1() {
    for file in FILES {
        for at in ["2120", "2124", "2127.1.1", "2128.0-alpha1"] {
            assert_eq!(
                value(file, "Renderer", "graphics_api", at, "vulkan"),
                Value::Integer(2)
            );
            assert_eq!(
                value(file, "Renderer", "texture_filter", at, "mmpx"),
                Value::Integer(5)
            );
        }
    }
}

#[test]
fn antialiasing_has_names_from_2127_0_rc1_and_none_before() {
    for file in FILES {
        assert!(!found(file, "Renderer", "antialiasing", "2126.2"), "{file}");
        assert!(
            !found(file, "Renderer", "antialiasing", "2127.0-alpha4"),
            "{file}"
        );
        for at in ["2127.0-rc1", "2127.0", "2127.1.1", "2128.0-alpha1"] {
            for (word, index) in [("msaa_4x", 2), ("msaa_16x", 4)] {
                assert_eq!(
                    value(file, "Renderer", "antialiasing", at, word),
                    Value::Integer(index),
                    "{file} {at}"
                );
            }
        }
    }
}

#[test]
fn names_end_after_2128_0_alpha1_the_newest_version_read() {
    for file in FILES {
        for (section, name) in [
            ("Layout", "layout_option"),
            ("Renderer", "graphics_api"),
            ("Renderer", "texture_filter"),
            ("Renderer", "antialiasing"),
        ] {
            assert!(found(file, section, name, "2128.0-alpha1"), "{file} {name}");
            for past in ["2128.0-alpha2", "2128.0-beta1", "2128"] {
                assert!(!found(file, section, name, past), "{file} {name} {past}");
            }
        }
    }
    assert!(!found("qt-config.ini", "Layout", "layout_option", "2119"));
}

fn written_as(file: &str, at: &str) -> String {
    match azahar()
        .unwrap()
        .rename(&key(file, "Renderer", "use_vsync"), &version(at))
    {
        Lookup::Found(rename) => rename.written_as.clone(),
        other => panic!("{file} at {at}: {other:?}"),
    }
}

#[test]
fn vsync_is_written_as_use_vsync_new_through_2123_4_1_and_use_vsync_from_2124_rc1() {
    for file in FILES {
        assert_eq!(written_as(file, "2120"), "use_vsync_new", "{file}");
        assert_eq!(written_as(file, "2123.4.1"), "use_vsync_new", "{file}");
        for at in ["2124-rc1", "2124", "2127.1.1", "2128.0-alpha1"] {
            assert_eq!(written_as(file, at), "use_vsync", "{file} {at}");
        }
        assert!(matches!(
            azahar().unwrap().rename(
                &key(file, "Renderer", "use_vsync"),
                &version("2128.0-alpha2")
            ),
            Lookup::Unknown
        ));
    }
}

#[test]
fn the_old_vsync_name_is_a_dropped_key_from_2124_rc1() {
    for file in FILES {
        let old = key(file, "Renderer", "use_vsync_new");
        assert!(
            azahar()
                .unwrap()
                .dropped(&old, &version("2123.4.1"))
                .is_none()
        );
        assert!(
            azahar()
                .unwrap()
                .dropped(&old, &version("2124-rc1"))
                .is_some()
        );
    }
}

#[test]
fn turbo_speed_is_not_a_desktop_key() {
    for file in FILES {
        assert!(
            !azahar()
                .unwrap()
                .is_tabled(&key(file, "Renderer", "turbo_speed"))
        );
    }
}

#[test]
fn azahar_versions_are_dotted_numbers_and_a_pre_release_comes_before_its_release() {
    assert!(version("2127.0") == version("2127"));
    assert!(version("2127.1.1") > version("2127.1"));
    let order = [
        "2127.1.1",
        "2128.0-alpha1",
        "2128.0-alpha2",
        "2128.0-beta1",
        "2128.0-rc1",
        "2128.0-rc10",
        "2128",
        "2128.0.1",
    ];
    for pair in order.windows(2) {
        assert!(version(pair[0]) < version(pair[1]), "{pair:?}");
    }
    for text in ["2128.0-gamma1", "2128.0-alpha", "2128.0-rc1-2", "1.2.3.4"] {
        assert!(azahar().unwrap().version(text).is_none(), "{text}");
    }
}

#[test]
fn an_azahar_pre_release_is_written_back_as_its_tag_is() {
    for text in [
        "2124",
        "2127.1",
        "2127.1.1",
        "2128.0-alpha1",
        "2127.0-rc5",
        "2126.1-beta2",
    ] {
        assert_eq!(azahar().unwrap().scheme().format(&version(text)), text);
    }
    // The tags up to 2124 have no minor number, which a pre-release is always written with.
    assert_eq!(
        azahar().unwrap().scheme().format(&version("2124-rc1")),
        "2124.0-rc1"
    );
}

#[test]
fn azahar_reads_input_through_sdl2_in_every_release() {
    for at in ["2120", "2127.1.1", "2200"] {
        let row = azahar().unwrap().sdl(Some(&version(at))).expect("a row");

        assert_eq!((row.major, row.hints.len()), (2, 0), "{at}");
    }
}

#[test]
fn azahar_offers_ten_times_the_resolution_up_to_2126_0_and_eighteen_from_2126_1() {
    let key = NativeKey::new("qt-config.ini", Some("Renderer"), "resolution_factor");
    let max = |at: &str| match azahar()
        .unwrap()
        .scale(&key, &azahar().unwrap().version(at).expect("a version"))
    {
        Lookup::Found(table) => Some(table.max),
        Lookup::Unknown | Lookup::NotTabled => None,
    };

    assert_eq!(max("2120"), Some(10));
    assert_eq!(max("2126.0"), Some(10));
    assert_eq!(max("2126.1-rc1"), Some(10), "held to what it also takes");
    assert_eq!(max("2126.1"), Some(18));
    assert_eq!(max("2127.1.1"), Some(18));
    assert_eq!(max("2128.0-alpha1"), Some(18));
    assert_eq!(max("2128.0-alpha2"), None, "nobody has read it");
}
