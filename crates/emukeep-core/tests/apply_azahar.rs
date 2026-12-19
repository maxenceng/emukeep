//! `apply` on Azahar's fixture homes: enums by the install's version, the renamed vsync key, a
//! game's own file, cheats, mods and textures, and what is put back when it fails.

mod support;

use std::fs;

use emukeep_core::apply::Status;
use support::apply::{Flags, machine, registry, run, run_admitted};
use support::doctor::Fixture;

const CONFIG: &str = ".config/azahar-emu/qt-config.ini";
const CUSTOM: &str = ".config/azahar-emu/custom/0004000000033500.ini";
const GAME: &str = "0004000000033500";

fn azahar(toml: &str) -> Fixture {
    machine("azahar-native", "azahar", toml)
}

/// The fixture machine's Azahar, as the build `version` (the text its binary holds).
fn at_version(toml: &str, version: &str) -> Fixture {
    let fixture = azahar(toml);
    fs::write(
        fixture.home.path().join("usr/bin/azahar"),
        format!("\0HEAD\0{version}\0{version}\0\0"),
    )
    .expect("write the binary");
    fixture
}

#[test]
fn a_named_layout_is_written_as_the_installs_index_and_a_variant_already_holding_it_keeps_its_bytes()
 {
    let held = azahar("[\"qt-config.ini\".Layout]\nlayout_option = \"hybrid\"\n");
    let report = run(&held, &registry(&held), &[], Flags::default());
    assert_eq!(report.targets[0].status, Status::Unchanged, "{report:?}");

    let fixture = azahar(
        "[\"qt-config.ini\".Layout]\nlayout_option = \"large\"\n\
         [\"qt-config.ini\".Renderer]\ngraphics_api = \"vulkan\"\ntexture_filter = \"xbrz\"\nantialiasing = \"msaa_4x\"\n",
    );
    let before = fixture.home.read(CONFIG);

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let text = fixture.home.read(CONFIG);
    // `large` is 2, `xbrz` 4 and `msaa_4x` 2; Qt reads a plain number as it reads an `@Variant`.
    assert!(
        text.contains("layout_option=2\nlayout_option\\default=false\n"),
        "{text}"
    );
    assert!(
        text.contains("antialiasing=2\nantialiasing\\default=false\n"),
        "{text}"
    );
    assert!(
        text.contains("texture_filter=4\ntexture_filter\\default=false\n"),
        "{text}"
    );
    assert!(
        text.contains("graphics_api=@Variant(\\0\\0\\0\\x81\\0\\0\\0\\0\\0\\0\\0\\x2)"),
        "vulkan was held already: {text}"
    );
    assert_ne!(text, before);
}

#[test]
fn setting_resolution_factor_never_touches_screenshot_resolution_factor_or_the_other_section() {
    let fixture = azahar("[\"qt-config.ini\".Renderer]\nresolution_factor = 2\n");
    let before = fixture.home.read(CONFIG);

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let text = fixture.home.read(CONFIG);
    assert!(text.contains("screenshot_resolution_factor=@Variant(\\0\\0\\0\\x84\\0\\0\\0\\0\\0\\0\\0\\0)\nscreenshot_resolution_factor\\default=true\n"), "{text}");
    assert!(text.contains("[UI]\nPaths\\screenshotPath=/path/to/screenshots/\nPaths\\screenshotPath\\default=false\nresolution_factor=6\n"), "{text}");
    let changed: Vec<&str> = before
        .lines()
        .zip(text.lines())
        .filter(|(a, b)| a != b)
        .map(|(a, _)| a)
        .collect();
    assert_eq!(changed.len(), 1, "{changed:?}");
    assert!(
        changed[0].starts_with("resolution_factor=@Variant"),
        "{changed:?}"
    );
}

#[test]
fn a_name_past_the_tables_is_refused_and_a_native_integer_is_written_with_a_warning() {
    let toml = "[\"qt-config.ini\".Layout]\nlayout_option = \"hybrid\"\n";
    let past = at_version(toml, "2127.1.2");
    let before = past.home.read(CONFIG);

    let report = run_admitted(&past, &registry(&past), Flags::default());

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    assert!(
        report.targets[0]
            .reason
            .as_deref()
            .unwrap()
            .contains("version 2127.1.2"),
        "{report:?}"
    );
    assert_eq!(past.home.read(CONFIG), before);

    let integer = at_version(
        "[\"qt-config.ini\".Layout]\nlayout_option = 3\n",
        "2127.1.2",
    );
    let written = run_admitted(&integer, &registry(&integer), Flags::default());
    assert_eq!(written.targets[0].status, Status::Written, "{written:?}");
    assert_eq!(
        written.targets[0].warnings,
        [
            "`qt-config.ini › Layout › layout_option` = 3 is written as it is: another version can give the number another meaning"
        ]
    );
}

#[test]
fn a_native_integer_the_version_has_a_name_for_warns_with_the_name_globally_and_for_a_game() {
    let fixture = azahar(&format!(
        "[\"qt-config.ini\".Layout]\nlayout_option = 3\n\
         [\"qt-config.ini\".Renderer]\nframe_limit = 50\nuse_vsync = false\n\
         [game.{GAME}.\"custom.ini\".Renderer]\ntexture_filter = 4\n"
    ));

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let warnings = &report.targets[0].warnings;
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(
        warnings[0].contains("layout_option` = 3") && warnings[0].ends_with("write `side_by_side`"),
        "{warnings:?}"
    );
    assert!(
        warnings[1].contains("texture_filter` = 4") && warnings[1].ends_with("write `xbrz`"),
        "{warnings:?}"
    );
}

#[test]
fn antialiasing_names_are_refused_before_2127_0_and_written_from_it() {
    let toml = "[\"qt-config.ini\".Renderer]\nantialiasing = \"msaa_8x\"\n";
    for (version, status) in [("2126.2", Status::Refused), ("2127.0", Status::Written)] {
        let fixture = at_version(toml, version);
        let report = run_admitted(&fixture, &registry(&fixture), Flags::default());
        assert_eq!(report.targets[0].status, status, "{version}: {report:?}");
    }
}

#[test]
fn vsync_is_written_under_the_name_the_installs_release_reads() {
    let toml = "[\"qt-config.ini\".Renderer]\nuse_vsync = false\n";
    for (version, written) in [
        (
            "2123.4.1",
            "use_vsync_new=false\nuse_vsync_new\\default=false",
        ),
        ("2124", "use_vsync=false\nuse_vsync\\default=false"),
    ] {
        let fixture = at_version(toml, version);
        fixture.home.path();
        let config = fixture.home.path().join(CONFIG);
        let text = fs::read_to_string(&config).unwrap();
        fs::write(
            &config,
            text.replace(
                "use_vsync=true\nuse_vsync\\default=true\n",
                "use_vsync=true\nuse_vsync\\default=true\nuse_vsync_new=true\nuse_vsync_new\\default=true\n",
            ),
        )
        .unwrap();

        let report = run(&fixture, &registry(&fixture), &[], Flags::default());

        assert_eq!(
            report.targets[0].status,
            Status::Written,
            "{version}: {report:?}"
        );
        let text = fixture.home.read(CONFIG);
        assert!(text.contains(written), "{version}: {text}");
    }
}

#[test]
fn a_value_on_the_old_vsync_name_is_refused_from_2124_and_unset_passes() {
    let set = at_version(
        "[\"qt-config.ini\".Renderer]\nuse_vsync_new = false\n",
        "2124",
    );
    let report = run_admitted(&set, &registry(&set), Flags::default());
    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    assert!(
        report.targets[0]
            .reason
            .as_deref()
            .unwrap()
            .contains("was dropped in 2124")
    );

    let unset = at_version(
        "[\"qt-config.ini\".Renderer]\nuse_vsync_new = { unset = true }\n",
        "2124",
    );
    let report = run_admitted(&unset, &registry(&unset), Flags::default());
    assert_ne!(report.targets[0].status, Status::Refused, "{report:?}");
}

#[test]
fn an_unknown_version_refuses_a_name_and_still_writes_every_other_entry() {
    let tabled = "[\"qt-config.ini\".Layout]\nlayout_option = \"hybrid\"\n";
    let other = "[\"qt-config.ini\".Renderer]\nframe_limit = 50\n";
    for (toml, status) in [(tabled, Status::Refused), (other, Status::Written)] {
        let fixture = azahar(toml);
        fs::write(fixture.home.path().join("usr/bin/azahar"), "no build name").unwrap();
        let report = run_admitted(&fixture, &registry(&fixture), Flags::default());
        assert_eq!(report.targets[0].status, status, "{report:?}");
        if status == Status::Refused {
            let reason = report.targets[0].reason.as_deref().unwrap();
            assert!(
                reason.contains("version of azahar could not be read"),
                "{reason}"
            );
        }
    }
}

#[test]
fn an_unknown_version_writes_a_number_with_a_warning_and_unsets_globally_and_for_a_game() {
    let fixture = azahar(&format!(
        "[\"qt-config.ini\".Layout]\nlayout_option = 2\n\
         [\"qt-config.ini\".Renderer]\ngraphics_api = {{ unset = true }}\n\
         [game.{GAME}.\"custom.ini\".Renderer]\ntexture_filter = 4\n"
    ));
    fs::write(fixture.home.path().join("usr/bin/azahar"), "no build name").unwrap();

    let report = run_admitted(&fixture, &registry(&fixture), Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let config = fixture.home.read(CONFIG);
    assert!(config.contains("\nlayout_option=2"), "{config}");
    assert!(!config.contains("\ngraphics_api="), "{config}");
    assert!(fixture.home.read(CUSTOM).contains("\ntexture_filter=4"));
    let warnings = &report.targets[0].warnings;
    for key in ["layout_option` = 2", "texture_filter` = 4"] {
        assert!(
            warnings
                .iter()
                .any(|w| w.contains(key) && w.contains("is written as it is")),
            "{warnings:?}"
        );
    }
}

#[test]
fn an_unknown_version_refuses_a_key_whose_name_or_presence_depends_on_it() {
    for entry in [
        "use_vsync = true",
        "use_vsync = { unset = true }",
        "use_vsync_new = true",
    ] {
        let fixture = azahar(&format!("[\"qt-config.ini\".Renderer]\n{entry}\n"));
        fs::write(fixture.home.path().join("usr/bin/azahar"), "no build name").unwrap();
        let before = fixture.home.read(CONFIG);

        let report = run_admitted(&fixture, &registry(&fixture), Flags::default());

        assert_eq!(report.targets[0].status, Status::Refused, "{entry}");
        assert_eq!(fixture.home.read(CONFIG), before, "{entry}");
    }
}

#[test]
fn a_per_game_entry_is_written_to_the_games_file_and_unset_goes_back_to_global() {
    let fixture = azahar(&format!(
        "[game.{GAME}.\"custom.ini\".Layout]\nlayout_option = \"hybrid\"\n\
         [game.{GAME}.\"custom.ini\".Renderer]\nresolution_factor = {{ unset = true }}\n"
    ));
    let before = fixture.home.read(CUSTOM);

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        fixture.home.read(CUSTOM),
        before
            .replace(
                "layout_option\\use_global=true\n",
                "layout_option\\use_global=false\nlayout_option\\default=false\nlayout_option=5\n"
            )
            .replace(
                "resolution_factor\\use_global=false\nresolution_factor=@Variant(\\0\\0\\0\\x84\\0\\0\\0\\0\\0\\0\\0\\x4)\n",
                "resolution_factor\\use_global=true\n"
            )
    );
    let again = run(&fixture, &registry(&fixture), &[], Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn a_game_without_a_file_gets_one_holding_only_what_the_entries_write() {
    let fixture =
        azahar("[game.00040000001B5000.\"custom.ini\".Renderer]\nresolution_factor = 3\n");

    run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(
        fixture
            .home
            .read(".config/azahar-emu/custom/00040000001B5000.ini"),
        "[Renderer]\nresolution_factor\\use_global=false\nresolution_factor\\default=false\nresolution_factor=3\n"
    );
}
