use super::*;
use crate::adapters::version::{Lookup, Version};
use crate::intent::{NativeKey, Value};

fn eden_version(text: &str) -> Version {
    eden().unwrap().version(text).expect("an Eden version")
}

fn eden_value(key: &str, version: &str, name: &str) -> Value {
    let key = NativeKey::new("qt-config.ini", Some("Renderer"), key);
    match eden().unwrap().enum_table(&key, &eden_version(version)) {
        Lookup::Found(table) => table.values[name].clone(),
        other => panic!("{key} at {version}: {other:?}"),
    }
}

fn eden_lookup(key: &str, version: &str) -> Lookup<()> {
    let key = NativeKey::new("qt-config.ini", Some("Renderer"), key);
    match eden().unwrap().enum_table(&key, &eden_version(version)) {
        Lookup::Found(_) => Lookup::Found(()),
        Lookup::Unknown => Lookup::Unknown,
        Lookup::NotTabled => Lookup::NotTabled,
    }
}

#[test]
fn a_shipped_table_that_does_not_parse_is_an_error_that_names_it() {
    let broken = ShippedTable::new("broken", VersionScheme::Dotted, "not toml [");

    let why = broken.tables().expect_err("it does not parse");

    assert!(why.to_string().contains("shipped for broken"), "{why}");
}

#[test]
fn every_shipped_table_parses_and_has_no_overlap() {
    assert!(!SHIPPED.is_empty());
    for table in SHIPPED {
        if let Err(e) = VersionTables::parse(table.scheme, table.text) {
            panic!("{}: {e}", table.name);
        }
    }
}

#[test]
fn eden_resolution_five_is_2x_before_the_5_4x_option_and_3_2x_after() {
    // 5/4x was inserted in the 0.0.4 release candidates: rc1 is the first tag to hold it.
    assert_eq!(
        eden_value("resolution_setup", "0.0.3", "2x"),
        Value::Integer(5)
    );
    assert_eq!(
        eden_value("resolution_setup", "0.0.4-rc1", "3_2x"),
        Value::Integer(5)
    );
    assert_eq!(
        eden_value("resolution_setup", "0.0.4-rc1", "5_4x"),
        Value::Integer(4)
    );
    assert_eq!(
        eden_value("resolution_setup", "0.0.4-rc1", "2x"),
        Value::Integer(6)
    );
    assert_eq!(
        eden_value("resolution_setup", "0.2.1", "8x"),
        Value::Integer(12)
    );
    assert_eq!(
        eden_value("resolution_setup", "0.0.3", "8x"),
        Value::Integer(11)
    );
}

#[test]
fn eden_resolution_has_no_5_4x_before_it_was_added() {
    let key = NativeKey::new("qt-config.ini", Some("Renderer"), "resolution_setup");
    let Lookup::Found(old) = eden().unwrap().enum_table(&key, &eden_version("0.0.4-rc1")) else {
        panic!("a table at 0.0.4-rc1");
    };
    assert!(old.values.contains_key("5_4x"));
    let Lookup::Found(older) = eden().unwrap().enum_table(&key, &eden_version("0.0.3")) else {
        panic!("a table at 0.0.3");
    };
    assert!(!older.values.contains_key("5_4x"));
}

#[test]
fn eden_resolution_starts_at_the_first_tag_with_a_quarter_scale() {
    assert_eq!(
        eden_lookup("resolution_setup", "0.0.3-rc1"),
        Lookup::Found(())
    );
    assert_eq!(eden_lookup("resolution_setup", "0.0.2"), Lookup::Unknown);
}

#[test]
fn eden_gpu_accuracy_is_renamed_between_the_last_candidate_and_the_release() {
    // 0.0.4-rc3 still says normal, high, extreme; 0.0.4 says low, medium, high.
    assert_eq!(
        eden_value("gpu_accuracy", "0.0.3", "normal"),
        Value::Integer(0)
    );
    assert_eq!(
        eden_value("gpu_accuracy", "0.0.4-rc3", "extreme"),
        Value::Integer(2)
    );
    assert_eq!(
        eden_value("gpu_accuracy", "0.0.4", "low"),
        Value::Integer(0)
    );
    assert_eq!(
        eden_value("gpu_accuracy", "0.0.4", "high"),
        Value::Integer(2)
    );
    assert_eq!(
        eden_value("gpu_accuracy", "0.2.1", "medium"),
        Value::Integer(1)
    );
}

#[test]
fn eden_gpu_accuracy_names_do_not_cross_the_boundary() {
    let key = NativeKey::new("qt-config.ini", Some("Renderer"), "gpu_accuracy");
    let names = |version: &str| match eden().unwrap().enum_table(&key, &eden_version(version)) {
        Lookup::Found(table) => table.values.keys().cloned().collect::<Vec<_>>(),
        other => panic!("{version}: {other:?}"),
    };
    assert_eq!(names("0.0.4-rc3"), ["extreme", "high", "normal"]);
    assert_eq!(names("0.0.4"), ["high", "low", "medium"]);
}

#[test]
fn eden_versions_newer_than_the_ones_checked_are_unknown_not_guessed() {
    assert_eq!(eden_lookup("resolution_setup", "0.2.1"), Lookup::Found(()));
    assert_eq!(eden_lookup("resolution_setup", "0.2.2"), Lookup::Unknown);
    assert_eq!(
        eden_lookup("resolution_setup", "0.2.2-rc1"),
        Lookup::Unknown
    );
    assert_eq!(eden_lookup("gpu_accuracy", "0.2.2-rc1"), Lookup::Unknown);
    assert_eq!(eden_lookup("gpu_accuracy", "0.2.1"), Lookup::Found(()));
    assert_eq!(eden_lookup("gpu_accuracy", "0.3.0"), Lookup::Unknown);
}

#[test]
fn eden_versions_are_read_the_way_its_tables_were() {
    assert_eq!(eden().unwrap().scheme(), VersionScheme::DottedRc);
    // Read as plain dotted numbers, 0.0.4 would sort before 0.0.4-rc1 and get the old table.
    assert!(eden_version("0.0.4-rc1") < eden_version("0.0.4"));
}

#[test]
fn a_key_eden_has_no_table_for_is_not_tabled() {
    assert_eq!(eden_lookup("not_a_setting", "0.2.1"), Lookup::NotTabled);
}

#[test]
fn emudeck_mirrors_each_automap_toggle_into_its_settings_sh_variable() {
    for (json, var) in [
        ("dolphin", "autoMapDolphin"),
        ("cemu", "autoMapCemu"),
        ("yuzu", "autoMapSwitch"),
    ] {
        let key = NativeKey::new("settings.json", Some("automap"), json);

        assert_eq!(
            emudeck().unwrap().twin(&key),
            Some(&NativeKey::new("settings.sh", None, var)),
            "{json}"
        );
    }
}

#[test]
fn cemu_reads_sdl2_in_every_release_and_sdl3_from_the_next() {
    let version = |text: &str| VersionScheme::Dotted.parse(text).expect("a version");
    let major = |at: &str| cemu().unwrap().sdl(Some(&version(at))).map(|row| row.major);

    assert_eq!(major("2.0"), Some(2));
    assert_eq!(major("2.6"), Some(2));
    assert_eq!(major("2.7"), Some(3));
    assert_eq!(cemu().unwrap().sdl(None).map(|row| row.major), Some(3));
}
