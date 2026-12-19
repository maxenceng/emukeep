//! `apply` on Eden's fixture homes: enums by the install's version, a game's own file, mods
//! placed and enabled, and what is put back when it fails.

mod support;

use std::fs;
use std::sync::Arc;

use emukeep_core::adapters::{AdapterRegistry, Host};
use emukeep_core::apply::{Change, Status};
use support::appimage::StandIn;
use support::apply::{Flags, machine, registry, run, run_admitted};
use support::doctor::{Fixture, snapshot};

const CONFIG: &str = ".config/eden/qt-config.ini";
const CUSTOM: &str = ".config/eden/custom/01007300020FA000.ini";
const GAME: &str = "01007300020FA000";

fn eden(toml: &str) -> Fixture {
    machine("eden-native", "eden", toml)
}

#[test]
fn a_named_resolution_is_written_as_the_installs_index_and_the_default_flag_is_pinned() {
    let fixture =
        eden("[\"qt-config.ini\".Renderer]\nresolution_setup = \"3x\"\ngpu_accuracy = \"high\"\n");
    let before = fixture.home.read(CONFIG);

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    // 0.2.1 has 5/4x, so 3x is 7; `high` is index 2 from 0.0.4 on.
    assert_eq!(
        fixture.home.read(CONFIG),
        before
            .replace("resolution_setup=6", "resolution_setup=7")
            .replace(
                "gpu_accuracy\\default=true\ngpu_accuracy=1",
                "gpu_accuracy\\default=false\ngpu_accuracy=2"
            )
    );
}

fn at_version(version: &str) -> Fixture {
    let fixture = eden("[\"qt-config.ini\".Renderer]\nresolution_setup = \"2x\"\n");
    fs::write(
        fixture
            .home
            .path()
            .join("usr/share/metainfo/dev.eden_emu.eden.metainfo.xml"),
        format!("<releases><release version=\"{version}\"/></releases>"),
    )
    .expect("write the metainfo");
    fixture
}

#[test]
fn two_x_is_five_on_0_0_3_and_six_on_0_2_1() {
    // The fixture config holds 6, which is what 0.2.1 reads for 2x already.
    for (version, status, index) in [
        ("0.0.3", Status::Written, "5"),
        ("0.2.1", Status::Unchanged, "6"),
    ] {
        let fixture = at_version(version);
        let report = run(&fixture, &registry(&fixture), &[], Flags::default());
        assert_eq!(report.targets[0].status, status, "{version}: {report:?}");
        assert!(
            fixture.home.read(CONFIG).contains(&format!(
                "resolution_setup\\default=false\nresolution_setup={index}\n"
            )),
            "{version}"
        );
    }
}

#[test]
fn a_name_past_the_tables_is_refused_and_a_native_integer_is_written() {
    let fixture = at_version("0.2.2-rc0");
    let before = fixture.home.read(CONFIG);

    let report = run_admitted(&fixture, &registry(&fixture), Flags::default());

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    assert!(
        report.targets[0]
            .reason
            .as_deref()
            .unwrap()
            .contains("version 0.2.2-rc0"),
        "{report:?}"
    );
    assert_eq!(fixture.home.read(CONFIG), before);

    let integer = machine(
        "eden-native",
        "eden",
        "[\"qt-config.ini\".Renderer]\nresolution_setup = 9\n",
    );
    fs::write(
        integer
            .home
            .path()
            .join("usr/share/metainfo/dev.eden_emu.eden.metainfo.xml"),
        "<releases><release version=\"0.2.2-rc0\"/></releases>",
    )
    .unwrap();
    let written = run_admitted(&integer, &registry(&integer), Flags::default());
    assert_eq!(written.targets[0].status, Status::Written, "{written:?}");
    let warnings = &written.targets[0].warnings;
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains("resolution_setup` = 9 is written as it is"),
        "{warnings:?}"
    );
}

#[test]
fn an_unknown_version_refuses_the_two_tabled_keys_and_still_writes_every_other_entry() {
    let toml = "[\"qt-config.ini\".Renderer]\nresolution_setup = \"2x\"\n";
    let other = "[\"qt-config.ini\".Renderer]\nvulkan_device = 1\n";
    for (toml, status) in [(toml, Status::Refused), (other, Status::Written)] {
        let fixture = machine("eden-appimage", "eden", toml);
        let source = AdapterRegistry::on(Host::at(fixture.home.path()))
            .with_appimage_runtime(Arc::new(StandIn::unrunnable()));
        let report = run_admitted(&fixture, &source, Flags::default());
        assert_eq!(report.targets[0].status, status, "{report:?}");
        if status == Status::Refused {
            let reason = report.targets[0].reason.as_deref().unwrap();
            assert!(
                reason.contains("version of eden could not be read"),
                "{reason}"
            );
        }
    }
}

#[test]
fn a_value_on_a_dropped_key_is_refused_naming_the_build_and_unset_passes() {
    let set = eden("[\"qt-config.ini\".Cpu]\nuse_fast_cpu_time = true\n");
    let report = run_admitted(&set, &registry(&set), Flags::default());
    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    let reason = report.targets[0].reason.as_deref().unwrap();
    assert!(reason.contains("was dropped in 0.1.0-rc1"), "{reason}");
    assert!(reason.contains("version 0.2.1"), "{reason}");

    let unset = eden("[\"qt-config.ini\".Cpu]\nuse_fast_cpu_time = { unset = true }\n");
    let report = run_admitted(&unset, &registry(&unset), Flags::default());
    assert_ne!(report.targets[0].status, Status::Refused, "{report:?}");
}

#[test]
fn a_per_game_entry_is_written_to_the_games_file_and_unset_goes_back_to_global() {
    let fixture = eden(&format!(
        "[game.{GAME}.\"custom.ini\".Renderer]\naspect_ratio = 2\nresolution_setup = {{ unset = true }}\n"
    ));
    let before = fixture.home.read(CUSTOM);

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        fixture.home.read(CUSTOM),
        before
            .replace(
                "aspect_ratio\\use_global=true\n",
                "aspect_ratio\\use_global=false\naspect_ratio\\default=false\naspect_ratio=2\n"
            )
            .replace(
                "resolution_setup\\use_global=false\nresolution_setup\\default=false\nresolution_setup=6\n",
                "resolution_setup\\use_global=true\n"
            )
    );
    // The same intent again changes nothing.
    let again = run(&fixture, &registry(&fixture), &[], Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn a_game_without_a_file_gets_one_holding_only_what_the_entries_write() {
    let fixture = eden("[game.0100000000010000.\"custom.ini\".System]\nuse_docked_mode = 0\n");

    run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(
        fixture
            .home
            .read(".config/eden/custom/0100000000010000.ini"),
        "[System]\nuse_docked_mode\\use_global=false\nuse_docked_mode\\default=false\nuse_docked_mode=0\n"
    );
}

fn with_mod(toml: &str) -> Fixture {
    let fixture = eden(toml);
    fixture.intent_file("files/mods/Fresh/exefs/main.pchtxt", "patch");
    fixture.intent_file("files/mods/Fresh/README.txt", "hello");
    fixture
}

const MODS: &str = ".local/share/eden/load/01007300020FA000";

#[test]
fn a_mod_is_placed_and_enabled_in_one_run_and_the_second_run_changes_nothing() {
    let fixture = with_mod(&format!(
        "[game.{GAME}]\nplace = [\"mods/Fresh\"]\nenable = [\"Fresh\", \"ModA\"]\n"
    ));
    let before = fixture.home.read(CONFIG);

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    let outcome = &report.targets[0];
    assert_eq!(outcome.status, Status::Written, "{report:?}");
    assert_eq!(
        fixture.home.read(&format!("{MODS}/Fresh/README.txt")),
        "hello"
    );
    assert_eq!(
        fixture.home.read(CONFIG),
        before.replace(
            "1\\disabled\\size=2\n1\\disabled\\1\\d\\default=false\n1\\disabled\\1\\d=ModA\n1\\disabled\\2\\d\\default=false\n1\\disabled\\2\\d=ModB\n",
            "1\\disabled\\size=1\n1\\disabled\\1\\d\\default=false\n1\\disabled\\1\\d=ModB\n"
        )
    );
    assert!(outcome.changes.contains(&Change::Placed {
        path: fixture.home.path().join(MODS).join("Fresh")
    }));
    assert!(outcome.changes.contains(&Change::Enabled {
        game: GAME.to_owned(),
        name: "ModA".to_owned()
    }));
    let again = run(&fixture, &registry(&fixture), &[], Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn a_mod_with_its_game_entries_and_a_global_entry_on_the_same_config_is_one_save() {
    let fixture = with_mod(&format!(
        "[\"qt-config.ini\".System]\nuse_docked_mode = 0\n[game.{GAME}]\nenable = [\"ModA\"]\n"
    ));

    run(&fixture, &registry(&fixture), &[], Flags::default());

    let text = fixture.home.read(CONFIG);
    assert!(
        text.contains("use_docked_mode\\default=false\nuse_docked_mode=0"),
        "{text}"
    );
    assert!(!text.contains("1\\disabled\\1\\d=ModA"), "{text}");
}

#[test]
fn a_dry_run_lists_the_mod_and_writes_nothing() {
    let fixture = with_mod(&format!("[game.{GAME}]\nplace = [\"mods/Fresh\"]\n"));
    let before = snapshot(fixture.home.path());

    let report = run(
        &fixture,
        &registry(&fixture),
        &[],
        Flags {
            dry_run: true,
            ..Flags::default()
        },
    );

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(report.targets[0].changes.contains(&Change::Placed {
        path: fixture.home.path().join(MODS).join("Fresh")
    }));
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn a_mod_found_nowhere_refuses_the_target_and_writes_nothing() {
    let fixture = with_mod(&format!(
        "[game.{GAME}]\nplace = [\"mods/Fresh\"]\nenable = [\"Nowhere\"]\n"
    ));
    let before = snapshot(fixture.home.path());

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    let reason = report.targets[0].reason.as_deref().unwrap();
    assert!(
        reason.contains("Nowhere") && reason.contains(GAME),
        "{reason}"
    );
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn a_global_mod_with_no_game_refuses_the_target() {
    let fixture = with_mod("place = [\"mods/Fresh\"]\n");

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    assert!(
        report.targets[0]
            .reason
            .as_deref()
            .unwrap()
            .contains("a mod without a game")
    );
}

#[test]
fn a_placement_that_fails_after_files_were_saved_puts_the_saved_files_back() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = with_mod(&format!(
        "[\"qt-config.ini\".System]\nuse_docked_mode = 0\n[game.{GAME}]\nplace = [\"mods/Fresh\"]\nenable = [\"ModA\"]\n"
    ));
    let before = snapshot(fixture.home.path());
    // The game's mod folder cannot take a new folder, so the placement fails once the
    // configs are saved.
    let folder = fixture.home.path().join(MODS);
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(report.targets[0].status, Status::Failed, "{report:?}");
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn a_named_resolution_for_a_game_is_written_as_the_installs_index() {
    let fixture = eden(&format!(
        "[game.{GAME}.\"custom.ini\".Renderer]\nresolution_setup = \"3x\"\n"
    ));
    let before = fixture.home.read(CUSTOM);

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        fixture.home.read(CUSTOM),
        before.replace("resolution_setup=6\n", "resolution_setup=7\n")
    );
}

#[test]
fn an_unknown_version_refuses_a_games_tabled_key_too() {
    let toml = format!("[game.{GAME}.\"custom.ini\".Renderer]\ngpu_accuracy = \"high\"\n");
    let fixture = machine("eden-appimage", "eden", &toml);
    let source = AdapterRegistry::on(Host::at(fixture.home.path()))
        .with_appimage_runtime(Arc::new(StandIn::unrunnable()));

    let report = run_admitted(&fixture, &source, Flags::default());

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    let reason = report.targets[0].reason.as_deref().unwrap();
    assert!(
        reason.contains("version of eden could not be read"),
        "{reason}"
    );
}

#[test]
fn two_games_enabling_beside_a_global_entry_keep_both_enablings() {
    let fixture = eden(&format!(
        "[\"qt-config.ini\".System]\nuse_docked_mode = 0\n[game.{GAME}]\nenable = [\"ModA\"]\n[game.0100000000010000]\nenable = [\"ModA\"]\n"
    ));

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let text = fixture.home.read(CONFIG);
    assert!(
        text.contains("use_docked_mode\\default=false\nuse_docked_mode=0"),
        "{text}"
    );
    assert!(!text.contains("=ModA"), "{text}");
    assert!(text.contains("1\\disabled\\1\\d=ModB"), "{text}");
    let again = run(&fixture, &registry(&fixture), &[], Flags::default());
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn a_mod_goes_to_the_load_directory_the_same_run_sets() {
    let moved = tempfile::tempdir().expect("a folder for the moved mods");
    let fixture = with_mod(&format!(
        "[\"qt-config.ini\".\"Data%20Storage\"]\nload_directory = \"{}\"\n[game.{GAME}]\nplace = [\"mods/Fresh\"]\n",
        moved.path().display()
    ));

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        fs::read_to_string(moved.path().join(GAME).join("Fresh/README.txt")).unwrap(),
        "hello"
    );
    assert!(!fixture.home.path().join(MODS).join("Fresh").exists());
}

#[test]
fn a_failed_placement_puts_back_the_same_named_mods_of_two_games() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = eden(&format!(
        "[game.{GAME}]\nplace = [\"mods/ModA\"]\n[game.0100000000010000]\nplace = [\"mods/ModA\"]\n[game.0100000000020000]\nplace = [\"mods/ModA\"]\n"
    ));
    fixture.intent_file("files/mods/ModA/README.txt", "the intent's");
    let last = fixture
        .home
        .path()
        .join(".local/share/eden/load/0100000000020000");
    fs::create_dir_all(&last).unwrap();
    let before = snapshot(fixture.home.path());
    // The third game's mod folder cannot take a new folder, so the third placement fails
    // after the first two replaced their game's ModA.
    fs::set_permissions(&last, fs::Permissions::from_mode(0o555)).unwrap();

    let report = run(&fixture, &registry(&fixture), &[], Flags::default());

    fs::set_permissions(&last, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(report.targets[0].status, Status::Failed, "{report:?}");
    assert_eq!(snapshot(fixture.home.path()), before);
}
