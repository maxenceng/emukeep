//! Reading a file back from other text, and listing the keys a file holds: what `check-update`
//! does with the config a probed build saved.

use emukeep_core::adapters::codec::{self, Format};
use emukeep_core::intent::{NativeKey, Value};

fn key(section: Option<&str>, key: &str) -> NativeKey {
    NativeKey::new("", section, key)
}

#[test]
fn a_file_reopens_on_other_text_in_its_own_format() {
    let before = codec::open(
        Format::QtIni,
        "qt-config.ini",
        "[UI]\nfps\\default=false\nfps=30\n",
    )
    .expect("opens");

    let after = before
        .reopen("[UI]\nfps\\default=false\nfps=60\n")
        .expect("reopens");

    assert_eq!(
        after.get(&key(Some("UI"), "fps")).expect("reads"),
        Some(Value::Integer(60))
    );
    assert_eq!(
        before.get(&key(Some("UI"), "fps")).expect("reads"),
        Some(Value::Integer(30)),
        "the original is untouched"
    );
}

#[test]
fn text_the_format_refuses_is_refused_on_reopening() {
    let json = codec::open(Format::Json, "Config.json", "{}").expect("opens");

    assert!(json.reopen("{ not json").is_err());
}

#[test]
fn an_ini_lists_its_keys_with_their_sections() {
    let ini = codec::open(
        Format::Ini,
        "PCSX2.ini",
        "[UI]\nSettingsVersion = 1\n\n[EmuCore]\nEnableCheats = true\n",
    )
    .expect("opens");

    assert_eq!(
        ini.keys(),
        [
            key(Some("UI"), "SettingsVersion"),
            key(Some("EmuCore"), "EnableCheats")
        ]
    );
}

#[test]
fn a_qt_ini_lists_a_setting_once_and_not_its_default_marker() {
    let qt = codec::open(
        Format::QtIni,
        "qt-config.ini",
        "[UI]\ncheck_for_updates\\default=false\ncheck_for_updates=false\n",
    )
    .expect("opens");

    assert_eq!(qt.keys(), [key(Some("UI"), "check_for_updates")]);
}

#[test]
fn a_retroarch_cfg_lists_keys_with_no_section() {
    let cfg = codec::open(
        Format::RetroArchCfg,
        "retroarch.cfg",
        "video_driver = \"null\"\n",
    )
    .expect("opens");

    assert_eq!(cfg.keys(), [key(None, "video_driver")]);
}

#[test]
fn a_json_lists_its_plain_values_by_the_path_to_them() {
    let json = codec::open(
        Format::Json,
        "Config.json",
        r#"{ "version": 70, "graphics": { "res_scale": 2, "backend": "Vulkan", "off": null }, "input": [ { "id": "a" } ] }"#,
    )
    .expect("opens");

    assert_eq!(
        json.keys(),
        [
            key(None, "version"),
            key(Some("graphics"), "res_scale"),
            key(Some("graphics"), "backend"),
            key(Some("input/0"), "id"),
        ]
    );
}

#[test]
fn an_xml_lists_its_leaf_elements_and_numbers_the_repeated_ones() {
    let xml = codec::open(
        Format::Xml,
        "settings.xml",
        "<content><fullscreen>true</fullscreen><GraphicPack><Entry><filename>a</filename></Entry><Entry><filename>b</filename></Entry></GraphicPack></content>",
    )
    .expect("opens");

    assert_eq!(
        xml.keys(),
        [
            key(Some("content"), "fullscreen"),
            key(Some("content/GraphicPack/Entry/0"), "filename"),
            key(Some("content/GraphicPack/Entry/1"), "filename"),
        ]
    );
}
