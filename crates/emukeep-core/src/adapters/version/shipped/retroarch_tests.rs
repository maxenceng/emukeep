//! RetroArch's tables: the aspect names in `retroarch.cfg` and in an override file, and the three
//! turbo keys renamed in 1.21.0, with a version on both sides of the boundary.

use super::*;
use crate::adapters::version::{Lookup, Version};
use crate::intent::{NativeKey, Value};

const FILES: [&str; 2] = ["retroarch.cfg", "Flycast.cfg"];

fn version(text: &str) -> Version {
    retroarch()
        .unwrap()
        .version(text)
        .expect("a RetroArch version")
}

fn key(file: &str, name: &str) -> NativeKey {
    NativeKey::new(file, None, name)
}

fn aspect(file: &str, at: &str, word: &str) -> Option<Value> {
    match retroarch()
        .unwrap()
        .enum_table(&key(file, "aspect_ratio_index"), &version(at))
    {
        Lookup::Found(table) => table.values.get(word).cloned(),
        other => panic!("{file} at {at}: {other:?}"),
    }
}

fn written_as(file: &str, name: &str, at: &str) -> String {
    match retroarch().unwrap().rename(&key(file, name), &version(at)) {
        Lookup::Found(rename) => rename.written_as.clone(),
        other => panic!("{name} at {at}: {other:?}"),
    }
}

#[test]
fn an_aspect_name_is_the_number_of_its_value_in_every_release_read() {
    for file in FILES {
        for at in ["1.19.1", "1.20.0", "1.21.0", "1.22.2"] {
            assert_eq!(aspect(file, at, "4_3"), Some(Value::Integer(0)), "{at}");
            assert_eq!(aspect(file, at, "16_9"), Some(Value::Integer(1)), "{at}");
            assert_eq!(aspect(file, at, "config"), Some(Value::Integer(20)), "{at}");
            assert_eq!(aspect(file, at, "core"), Some(Value::Integer(22)), "{at}");
            assert_eq!(aspect(file, at, "custom"), Some(Value::Integer(23)), "{at}");
            assert_eq!(aspect(file, at, "full"), Some(Value::Integer(24)), "{at}");
        }
    }
}

#[test]
fn a_name_the_enum_does_not_have_is_not_in_the_table() {
    for file in FILES {
        assert_eq!(aspect(file, "1.22.2", "banana"), None);
        assert_eq!(aspect(file, "1.22.2", "16:9"), None);
    }
}

#[test]
fn nothing_is_vouched_for_below_1_19_1_or_from_1_23() {
    for file in FILES {
        for at in ["1.19.0", "1.23.0", "1.30.1"] {
            assert!(
                matches!(
                    retroarch()
                        .unwrap()
                        .enum_table(&key(file, "aspect_ratio_index"), &version(at)),
                    Lookup::Unknown
                ),
                "{file} at {at}"
            );
        }
    }
}

#[test]
fn the_turbo_keys_are_written_by_their_old_names_below_1_21_0_and_their_new_from_it() {
    for file in FILES {
        for (new, old) in [
            ("input_turbo_duty_cycle", "input_duty_cycle"),
            ("input_turbo_allow_dpad", "input_allow_turbo_dpad"),
            ("input_turbo_button", "input_turbo_default_button"),
        ] {
            assert_eq!(written_as(file, new, "1.19.1"), old);
            assert_eq!(written_as(file, new, "1.20.0"), old);
            assert_eq!(written_as(file, new, "1.20.99"), old);
            assert_eq!(written_as(file, new, "1.21.0"), new);
            assert_eq!(written_as(file, new, "1.22.2"), new);
        }
    }
}

#[test]
fn the_old_turbo_names_are_refused_from_1_21_0_and_not_before() {
    for file in FILES {
        for old in [
            "input_duty_cycle",
            "input_allow_turbo_dpad",
            "input_turbo_default_button",
        ] {
            let key = key(file, old);
            assert!(
                retroarch()
                    .unwrap()
                    .dropped(&key, &version("1.20.0"))
                    .is_none(),
                "{old}"
            );
            assert!(
                retroarch()
                    .unwrap()
                    .dropped(&key, &version("1.21.0"))
                    .is_some(),
                "{old}"
            );
            assert!(
                retroarch()
                    .unwrap()
                    .dropped(&key, &version("1.22.2"))
                    .is_some(),
                "{old}"
            );
        }
    }
}
