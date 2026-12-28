//! Golden edits on real files: each edit changes the bytes of the edited entry and no others.
//!
//! A case names the fixture, the key and the edit, and one piece of the file as it stands before
//! and after; every byte outside that piece must be unchanged.

mod support;

use emukeep_core::intent::{NativeKey, Value};
use support::edits::{Edit, load, run, set, text, unset};

#[test]
fn a_changed_value_changes_only_its_bytes() {
    let cases = [
        set(
            "emudeck/cemu/settings.xml",
            Some("content"),
            "logflag",
            Value::Integer(1),
            "<logflag>0<",
            "<logflag>1<",
        ),
        set(
            "emudeck/dolphin/GFX.ini",
            Some("Enhancements"),
            "ForceTrueColor",
            Value::Boolean(false),
            "ForceTrueColor = True",
            "ForceTrueColor = False",
        ),
        set(
            "emudeck/retroarch/retroarch.cfg",
            None,
            "video_vsync",
            Value::Boolean(false),
            "video_vsync = \"true\"",
            "video_vsync = \"false\"",
        ),
        set(
            "emudeck/pcsx2/PCSX2.ini",
            Some("EmuCore/GS"),
            "FramerateNTSC",
            Value::Float(60.0),
            "FramerateNTSC = 59.94",
            "FramerateNTSC = 60.0",
        ),
        set(
            "emudeck/duckstation/settings.ini",
            Some("GPU"),
            "ResolutionScale",
            Value::Integer(5),
            "ResolutionScale = 3",
            "ResolutionScale = 5",
        ),
        set(
            "emudeck/ryujinx/Config.json",
            None,
            "res_scale",
            Value::Integer(2),
            "\"res_scale\": 1,",
            "\"res_scale\": 2,",
        ),
        set(
            "emudeck/rpcs3/config.yml",
            Some("Core"),
            "PPU Threads",
            Value::Integer(4),
            "PPU Threads: 2\n",
            "PPU Threads: 4\n",
        ),
        set(
            "emudeck/shadps4/config.toml",
            Some("General"),
            "Fullscreen",
            Value::Boolean(false),
            "Fullscreen = true",
            "Fullscreen = false",
        ),
        set(
            "emudeck/emulationstation/es_settings.xml",
            None,
            "ThemeSet",
            text("es-de-theme"),
            "value=\"es-epicnoir\"",
            "value=\"es-de-theme\"",
        ),
        set(
            "machine/es-de/es_settings.xml",
            None,
            "MaxVRAM",
            Value::Integer(4096),
            "name=\"MaxVRAM\" value=\"2048\"",
            "name=\"MaxVRAM\" value=\"4096\"",
        ),
        set(
            "machine/ppsspp/ppsspp.ini",
            Some("Recent"),
            "MaxRecent",
            Value::Integer(10),
            "MaxRecent = 60",
            "MaxRecent = 10",
        ),
        set(
            "machine/retroarch/Flycast.opt",
            None,
            "reicast_texupscale_max_filtered_texture_size",
            text("512"),
            "size = \"256\"",
            "size = \"512\"",
        ),
        set(
            "machine/shadps4/config.toml",
            Some("General"),
            "userName",
            text("player"),
            "userName = \"shadPS4\"",
            "userName = \"player\"",
        ),
        set(
            "machine/rpcs3/config.yml",
            Some("Video"),
            "Renderer",
            text("OpenGL"),
            "Renderer: Vulkan",
            "Renderer: OpenGL",
        ),
        set(
            "machine/rpcs3-new/config.yml",
            Some("Video"),
            "Resolution Scale",
            Value::Integer(200),
            "Resolution Scale: 100",
            "Resolution Scale: 200",
        ),
        set(
            "machine/cemu/settings.xml",
            Some("content"),
            "language",
            Value::Integer(3),
            "<language>0<",
            "<language>3<",
        ),
    ];
    for case in &cases {
        run(case);
    }
}

#[test]
fn a_qt_edit_also_writes_the_default_line_false() {
    // The default line follows the value in these files.
    run(&set(
        "emudeck/eden/qt-config.ini",
        Some("Renderer"),
        "anti_aliasing",
        Value::Integer(2),
        "anti_aliasing=0\nanti_aliasing\\default=true\n",
        "anti_aliasing=2\nanti_aliasing\\default=false\n",
    ));
    // A matching variant keeps its bytes; only the default flag changes.
    run(&set(
        "machine/azahar/qt-config.ini",
        Some("Core"),
        "cpu_clock_percentage",
        Value::Integer(100),
        "cpu_clock_percentage\\default=true",
        "cpu_clock_percentage\\default=false",
    ));
    // A different number replaces the variant with a plain number.
    run(&set(
        "machine/azahar/qt-config.ini",
        Some("Core"),
        "cpu_clock_percentage",
        Value::Integer(150),
        "cpu_clock_percentage=@Variant(\\0\\0\\0\\x81\\0\\0\\0\\0\\0\\0\\0\\x64)\ncpu_clock_percentage\\default=true",
        "cpu_clock_percentage=150\ncpu_clock_percentage\\default=false",
    ));
}

#[test]
fn a_value_already_held_changes_no_byte() {
    let cases = [
        (
            "emudeck/cemu/settings.xml",
            Some("content"),
            "logflag",
            Value::Integer(0),
        ),
        (
            "emudeck/dolphin/GFX.ini",
            Some("Enhancements"),
            "PostProcessingShader",
            text("(off)"),
        ),
        (
            "emudeck/retroarch/retroarch.cfg",
            None,
            "video_vsync",
            Value::Boolean(true),
        ),
        (
            "emudeck/pcsx2/PCSX2.ini",
            Some("EmuCore/GS"),
            "FramerateNTSC",
            Value::Float(59.94),
        ),
        (
            "emudeck/ryujinx/Config.json",
            None,
            "version",
            Value::Integer(73),
        ),
        (
            "emudeck/rpcs3/config.yml",
            Some("Core"),
            "PPU Decoder",
            text("Recompiler (LLVM)"),
        ),
        (
            "emudeck/shadps4/config.toml",
            Some("General"),
            "userName",
            text("shadPS4"),
        ),
        (
            "emudeck/emulationstation/es_settings.xml",
            None,
            "ThemeSet",
            text("es-epicnoir"),
        ),
    ];
    for (fixture, section, key, value) in cases {
        let (original, mut codec) = load(fixture);
        codec
            .set(&NativeKey::new(fixture, section, key), &value)
            .unwrap();
        assert!(codec.render() == original, "{fixture}: {key} changed bytes");
    }
}

#[test]
fn json_keeps_the_version_it_was_not_asked_to_change() {
    let (_, mut codec) = load("emudeck/ryujinx/Config.json");
    codec
        .set(
            &NativeKey::new("Config.json", None, "res_scale"),
            &Value::Integer(3),
        )
        .unwrap();
    assert!(
        codec
            .render()
            .starts_with("{\n  \"version\": 73,\n  \"enable_file_log\": true,")
    );
}

#[test]
fn a_missing_key_is_added_at_the_end_of_its_section_styled_like_its_neighbours() {
    let cases = [
        set(
            "emudeck/dolphin/GFX.ini",
            Some("Enhancements"),
            "MaxAnisotropy",
            Value::Integer(4),
            "PostProcessingShader = (off)\n",
            "PostProcessingShader = (off)\nMaxAnisotropy = 4\n",
        ),
        set(
            "emudeck/retroarch/retroarch.cfg",
            None,
            "zz_new_option",
            Value::Integer(5),
            "youtube_stream_key = \"\"\n",
            "youtube_stream_key = \"\"\nzz_new_option = \"5\"\n",
        ),
        set(
            "emudeck/shadps4/config.toml",
            Some("General"),
            "newKey",
            Value::Boolean(true),
            "BGMvolume = 50\n",
            "BGMvolume = 50\nnewKey = true\n",
        ),
        set(
            "emudeck/ryujinx/Config.json",
            None,
            "zz_new",
            Value::Boolean(true),
            "amiibo\": false\n}",
            "amiibo\": false,\n  \"zz_new\": true\n}",
        ),
        set(
            "emudeck/rpcs3/config.yml",
            Some("Video"),
            "Zz New",
            Value::Integer(1),
            "    Blur effect strength: 0\nAudio:\n",
            "    Blur effect strength: 0\n  Zz New: 1\nAudio:\n",
        ),
        set(
            "emudeck/cemu/settings.xml",
            Some("content"),
            "zz_new",
            Value::Integer(1),
            "    </Input>\r\n</content>",
            "    </Input>\r\n    <zz_new>1</zz_new>\r\n</content>",
        ),
        set(
            "emudeck/emulationstation/es_settings.xml",
            None,
            "ZzNew",
            Value::Boolean(true),
            "value=\"es-epicnoir\" />",
            "value=\"es-epicnoir\" />\n<bool name=\"ZzNew\" value=\"true\"/>",
        ),
        set(
            "emudeck/eden/qt-config.ini",
            Some("Renderer"),
            "zz_new",
            Value::Integer(1),
            "vulkan_device\\default=true\n\n[Services]",
            "vulkan_device\\default=true\nzz_new=1\nzz_new\\default=false\n\n[Services]",
        ),
    ];
    for case in &cases {
        run(case);
        let (_, mut codec) = load(case.fixture);
        let key = NativeKey::new(case.fixture, case.section, case.key);
        let Edit::Set(value) = &case.edit else {
            unreachable!()
        };
        codec.set(&key, value).unwrap();
        assert_eq!(
            codec.get(&key).unwrap().as_ref(),
            Some(value),
            "{} reads back",
            case.fixture
        );
    }
}

#[test]
fn a_missing_section_is_added_at_the_end_of_the_file() {
    let (original, mut codec) = load("emudeck/duckstation/settings.ini");
    codec
        .set(
            &NativeKey::new("settings.ini", Some("ZzNew"), "Key"),
            &Value::Integer(1),
        )
        .unwrap();
    assert!(codec.render().starts_with(&original));
    let added = &codec.render()[original.len()..];
    assert_eq!(added.trim_start_matches('\n'), "[ZzNew]\nKey = 1\n");
}

#[test]
fn unsetting_removes_only_the_keys_own_lines() {
    let cases = [
        unset(
            "emudeck/dolphin/GFX.ini",
            Some("Enhancements"),
            "ForceTrueColor",
            "ForceTrueColor = True\n",
            "",
        ),
        unset(
            "emudeck/retroarch/retroarch.cfg",
            None,
            "video_vsync",
            "video_vsync = \"true\"\n",
            "",
        ),
        unset(
            "emudeck/duckstation/settings.ini",
            Some("GPU"),
            "ResolutionScale",
            "ResolutionScale = 3\n",
            "",
        ),
        unset(
            "emudeck/eden/qt-config.ini",
            Some("Renderer"),
            "anti_aliasing",
            "anti_aliasing=0\nanti_aliasing\\default=true\n",
            "",
        ),
        unset(
            "emudeck/ryujinx/Config.json",
            None,
            "res_scale",
            "  \"res_scale\": 1,\n",
            "",
        ),
        unset(
            "emudeck/rpcs3/config.yml",
            Some("Core"),
            "PPU Threads",
            "  PPU Threads: 2\n",
            "",
        ),
        unset(
            "emudeck/shadps4/config.toml",
            Some("General"),
            "Fullscreen",
            "Fullscreen = true\n",
            "",
        ),
        unset(
            "emudeck/cemu/settings.xml",
            Some("content"),
            "logflag",
            "    <logflag>0</logflag>\r\n",
            "",
        ),
        unset(
            "machine/es-de/es_settings.xml",
            None,
            "MaxVRAM",
            "<int name=\"MaxVRAM\" value=\"2048\" />\n",
            "",
        ),
    ];
    for case in &cases {
        run(case);
    }
}

#[test]
fn unsetting_an_absent_key_changes_nothing() {
    for (fixture, section) in [
        ("emudeck/dolphin/GFX.ini", Some("Enhancements")),
        ("emudeck/eden/qt-config.ini", Some("Renderer")),
        ("emudeck/ryujinx/Config.json", None),
        ("emudeck/rpcs3/config.yml", Some("Core")),
        ("emudeck/shadps4/config.toml", Some("General")),
        ("emudeck/cemu/settings.xml", Some("content")),
        ("emudeck/retroarch/retroarch.cfg", None),
        ("emudeck/emulationstation/es_settings.xml", None),
    ] {
        let (original, mut codec) = load(fixture);
        codec
            .unset(&NativeKey::new(fixture, section, "zz_not_there"))
            .unwrap();
        assert!(codec.render() == original, "{fixture}");
    }
}
