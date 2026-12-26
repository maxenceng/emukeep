//! `apply` on a machine where an emulator is installed and was never run: it is started once
//! before the intent is written. The emulator is a fake behind the first-run port.

mod support;

use std::fs;

use emukeep_core::adapters::StartCommand;
use emukeep_core::apply::{Change, Status, writes};
use emukeep_core::doctor::{Feature, Gate, Targets};
use emukeep_core::intent::{Target, TargetKind};
use support::apply::Flags;
use support::first_run::{Emulator, Fake, apply, never_run, registry};

/// Each emulator: its never-run home, an intent entry, its main config under the home and what the
/// config must hold once the intent is written.
const EMULATORS: [(&str, &str, &str, &str, &str); 8] = [
    (
        "cemu",
        "cemu-never-run",
        "[\"settings.xml\".content]\nfullscreen = true\n",
        ".config/Cemu/settings.xml",
        "<fullscreen>true</fullscreen>",
    ),
    (
        "dolphin",
        "dolphin-never-run",
        "[\"Dolphin.ini\".Core]\nCPUThread = true\n",
        ".config/dolphin-emu/Dolphin.ini",
        "CPUThread = true",
    ),
    (
        "azahar",
        "azahar-never-run",
        "[\"qt-config.ini\".Renderer]\nresolution_factor = 2\n",
        ".config/azahar-emu/qt-config.ini",
        "resolution_factor = 2",
    ),
    (
        "eden",
        "eden-never-run",
        "[\"qt-config.ini\".Renderer]\nuse_vsync = 2\n",
        ".config/eden/qt-config.ini",
        "use_vsync = 2",
    ),
    (
        "ryubing",
        "ryubing-never-run",
        "[\"Config.json\"]\nshow_console = true\n",
        ".config/Ryujinx/Config.json",
        "\"show_console\": true",
    ),
    (
        "pcsx2",
        "pcsx2-never-run",
        "[\"PCSX2.ini\".EmuCore]\nEnableFastBoot = true\n",
        ".config/PCSX2/inis/PCSX2.ini",
        "EnableFastBoot = true",
    ),
    (
        "duckstation",
        "duckstation-never-run",
        "[\"settings.ini\".GPU]\nResolutionScale = 2\n",
        ".local/share/duckstation/settings.ini",
        "ResolutionScale = 2",
    ),
    (
        "retroarch",
        "retroarch-never-run",
        "[\"retroarch.cfg\"]\nvideo_smooth = \"false\"\n",
        ".config/retroarch/retroarch.cfg",
        "video_smooth = \"false\"",
    ),
];

const EDEN: &str = "[\"qt-config.ini\".Renderer]\nuse_vsync = 2\n";
const EDEN_CONFIG: &str = ".config/eden/qt-config.ini";

#[test]
fn every_emulator_never_run_is_started_once_and_then_written() {
    for (name, home, toml, config, expected) in EMULATORS {
        let fixture = never_run(home, name, toml);
        let fake = Fake::new(Emulator::Writes);

        let report = apply(&fixture, &fake, Flags::default(), &[]);

        assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
        assert_eq!(fake.starts(), 1, "{name}");
        let text = fixture.home.read(config);
        assert!(text.contains(expected), "{name}: {text}");
        assert!(text.contains("own"), "{name} kept what it wrote: {text}");
        assert!(
            report.targets[0]
                .changes
                .iter()
                .any(|c| matches!(c, Change::FirstRun { .. })),
            "{name}: {report:?}"
        );
    }
}

#[test]
fn seeds_are_there_at_the_start_and_gone_afterwards() {
    for (name, home, toml, config, _) in EMULATORS {
        let fixture = never_run(home, name, toml);
        let fake = Fake::new(Emulator::Writes);

        apply(&fixture, &fake, Flags::default(), &[]);

        let text = fixture.home.read(config);
        for seed in [
            "check_update",
            "mlc_path",
            "PermissionAsked",
            "check_for_update_on_start",
            "use_custom_storage",
            "check_for_updates",
            "SettingsVersion",
            "SetupWizardIncomplete",
            "CheckAtStartup",
            "video_driver",
            "audio_driver",
            "NoDesktopFile",
        ] {
            assert!(!text.contains(seed), "{name} left {seed}: {text}");
        }
        let seen = fake.started.borrow()[0].seen[0].clone();
        match name {
            "cemu" => assert!(seen.expect("seeded").contains("check_update")),
            "dolphin" => assert!(seen.expect("seeded").contains("PermissionAsked")),
            "azahar" => assert!(seen.expect("seeded").contains("use_custom_storage")),
            "eden" => assert!(seen.expect("seeded").contains("check_for_updates")),
            _ => assert_eq!(seen, None, "{name} starts with no config"),
        }
    }
}

#[test]
fn an_intent_value_on_a_seeded_key_is_the_one_written() {
    let fixture = never_run(
        "eden-never-run",
        "eden",
        "[\"qt-config.ini\".UI]\ncheck_for_updates = true\n",
    );
    let fake = Fake::new(Emulator::Writes);

    let report = apply(&fixture, &fake, Flags::default(), &[]);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let text = fixture.home.read(EDEN_CONFIG);
    assert!(text.contains("check_for_updates = true"), "{text}");
}

#[test]
fn a_target_with_a_config_or_with_nothing_to_write_is_never_started() {
    let configured = never_run("eden-native", "eden", EDEN);
    let fake = Fake::new(Emulator::Writes);
    apply(&configured, &fake, Flags::default(), &[]);
    assert_eq!(fake.starts(), 0);

    let nothing = never_run("eden-never-run", "eden", "");
    let report = apply(&nothing, &fake, Flags::default(), &[]);
    assert_eq!(fake.starts(), 0, "{report:?}");
    assert_eq!(report.targets[0].status, Status::Unchanged, "{report:?}");
}

#[test]
fn a_dry_run_starts_nothing_writes_nothing_and_says_it_would() {
    let fixture = never_run("eden-never-run", "eden", EDEN);
    let fake = Fake::new(Emulator::Writes);

    let report = apply(
        &fixture,
        &fake,
        Flags {
            dry_run: true,
            force: false,
        },
        &[],
    );

    assert_eq!(fake.starts(), 0);
    assert!(!fixture.home.path().join(".config/eden").exists());
    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let text = emukeep_core::apply::text(&report);
    assert!(text.contains("would start it once to create "), "{text}");
}

#[test]
fn a_first_run_that_fails_refuses_the_target_and_leaves_nothing_behind() {
    for emulator in [
        Emulator::WritesNothing,
        Emulator::NeverEnds,
        Emulator::Interrupted,
    ] {
        let fixture = never_run("eden-never-run", "eden", EDEN);
        let fake = Fake::new(emulator);

        let report = apply(&fixture, &fake, Flags::default(), &[]);

        assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
        let reason = report.targets[0].reason.as_deref().expect("a reason");
        assert!(reason.contains("start it once"), "{reason}");
        assert!(!fixture.home.path().join(EDEN_CONFIG).exists());
        assert!(
            !fixture.home.path().join(".config/eden").exists(),
            "the folders made for the run are removed"
        );
    }
}

#[test]
fn a_failed_first_run_removes_no_file_that_was_there_before_it() {
    let fixture = never_run(
        "dolphin-never-run",
        "dolphin",
        "[\"Dolphin.ini\".Core]\nCPUThread = true\n",
    );
    let folder = fixture.home.path().join(".config/dolphin-emu");
    fs::create_dir_all(&folder).expect("mkdir");
    fs::write(folder.join("GCPadNew.ini"), "[GCPad1]\n").expect("write");
    let mut fake = Fake::new(Emulator::NeverEnds);
    fake.also = vec![folder.join("GFX.ini"), folder.join("GCPadNew.ini")];

    apply(&fixture, &fake, Flags::default(), &[]);

    assert!(!folder.join("GFX.ini").exists(), "the run made it");
    assert!(folder.join("GCPadNew.ini").exists(), "it was there before");
    assert!(!folder.join("Dolphin.ini").exists(), "seeded by emukeep");
}

#[test]
fn a_dangling_link_is_not_a_missing_config_and_nothing_is_started() {
    let fixture = never_run("eden-never-run", "eden", EDEN);
    fs::create_dir_all(fixture.home.path().join(".config/eden")).expect("mkdir");
    let link = fixture.home.path().join(EDEN_CONFIG);
    std::os::unix::fs::symlink("/nonexistent/sd-card/qt-config.ini", &link).expect("link");
    let fake = Fake::new(Emulator::Writes);

    let report = apply(&fixture, &fake, Flags::default(), &[]);

    assert_eq!(fake.starts(), 0, "{report:?}");
    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    assert!(fs::symlink_metadata(&link).expect("the link").is_symlink());
}

#[test]
fn after_an_interruption_no_other_target_is_applied() {
    let fixture = never_run("eden-never-run", "eden", EDEN);
    support::apply::add_demo(&fixture);
    let fake = Fake::new(Emulator::Interrupted);

    let report = apply(&fixture, &fake, Flags::default(), &["eden", "demo"]);

    assert_eq!(report.targets[1].status, Status::Refused, "{report:?}");
    assert!(
        report.targets[1]
            .reason
            .as_deref()
            .expect("a reason")
            .contains("interrupted"),
        "{report:?}"
    );
    assert!(fixture.home.read(".config/demo/config.yml").contains("100"));
}

#[test]
fn two_installs_that_share_one_config_get_one_first_run() {
    let fixture = never_run("eden-never-run", "eden", EDEN);
    let binary = fixture.home.path().join("usr/bin/eden");
    fs::create_dir_all(binary.parent().expect("a parent")).expect("mkdir");
    fs::write(binary, "").expect("a native build beside the AppImage");
    let installs = registry(&fixture)
        .adapter("eden", &Target::bare(TargetKind::Emulator))
        .expect("an adapter")
        .installs();
    assert_eq!(installs.len(), 2, "{installs:?}");
    assert_eq!(installs[0].files, installs[1].files);
    let fake = Fake::new(Emulator::Writes);

    let report = apply(&fixture, &fake, Flags::default(), &[]);

    assert_eq!(fake.starts(), 1, "{report:?}");
    assert!(matches!(
        fake.started.borrow()[0].command,
        StartCommand::Program { .. }
    ));
}

#[test]
fn a_target_with_no_first_run_is_refused_with_the_cause_and_the_others_are_applied() {
    let fixture = never_run("eden-never-run", "eden", EDEN);
    fixture.intent_file(
        "emulators/ppsspp.toml",
        "[paths]\n\"ppsspp.ini\" = { path = \"~/.config/ppsspp/ppsspp.ini\", format = \"ini\" }\n\
         [\"ppsspp.ini\".Graphics]\nVSync = true\n",
    );
    let fake = Fake::new(Emulator::Writes);

    let report = apply(&fixture, &fake, Flags::default(), &[]);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(report.targets[1].status, Status::Refused, "{report:?}");
    let reason = report.targets[1].reason.as_deref().expect("a reason");
    assert!(reason.contains("[first_run]"), "{reason}");
    assert!(reason.contains("start it once"), "{reason}");
}

#[test]
fn a_generic_target_waits_for_every_file_the_intent_writes() {
    let fixture = never_run("eden-never-run", "eden", "");
    fixture.intent_file(
        "emulators/demo.toml",
        "first_run = { command = [\"~/bin/demo\"] }\n\
         [paths]\n\"a.ini\" = { path = \"~/demo/a.ini\", format = \"ini\" }\n\
         \"b.ini\" = { path = \"~/demo/b.ini\", format = \"ini\" }\n\
         \"c.ini\" = { path = \"~/demo/c.ini\", format = \"ini\" }\n\
         [\"a.ini\".S]\nk = 1\n[\"b.ini\".S]\nk = 2\n",
    );
    let fake = Fake::new(Emulator::Writes);

    let report = apply(&fixture, &fake, Flags::default(), &["demo"]);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    let home = fixture.home.path();
    assert_eq!(
        fake.started.borrow()[0].written,
        [home.join("demo/a.ini"), home.join("demo/b.ini")]
    );
    assert!(
        !home.join("demo/c.ini").exists(),
        "nothing is written to it"
    );
}

#[test]
fn what_apply_would_write_of_a_target_never_run_is_the_configs_its_first_run_creates() {
    let fixture = never_run("eden-never-run", "eden", EDEN);
    let registry = registry(&fixture);
    let report = fixture.examine_with(&registry);
    let Gate::Go { intent, .. } = report.gate(Feature::Apply, Targets::Each) else {
        panic!("the intent does not load");
    };

    let writes = writes(intent, &registry, &support::apply::NoLayouts, None, "eden")
        .expect("what it would write can be told");

    assert_eq!(writes.files, [fixture.home.path().join(EDEN_CONFIG)]);
}

#[test]
fn a_stop_is_caught_from_before_the_seeds_until_after_what_the_run_made_is_removed() {
    let fixture = never_run("eden-never-run", "eden", EDEN);
    let mut fake = Fake::new(Emulator::WritesNothing);
    let config = fixture.home.path().join(EDEN_CONFIG);
    fake.watched_around = Some(config);

    apply(&fixture, &fake, Flags::default(), &[]);

    // Whether the config was there as the guard began, and as it ended.
    assert_eq!(*fake.around.borrow(), [false, false]);
    assert!(fake.started.borrow()[0].guarded);
}

/// What `writes` says of `eden`, never run, with `toml` as its intent.
fn eden_writes(toml: &str) -> Result<emukeep_core::apply::Writes, String> {
    let fixture = never_run("eden-never-run", "eden", toml);
    fixture.intent_file("files/mods/Fresh/exefs/main.ips", "x");
    let registry = registry(&fixture);
    let report = fixture.examine_with(&registry);
    let Gate::Go { intent, .. } = report.gate(Feature::Apply, Targets::Each) else {
        panic!("the intent does not load: {:?}", report.intent());
    };
    writes(intent, &registry, &support::apply::NoLayouts, None, "eden")
}

#[test]
fn content_of_a_target_never_run_is_never_left_out_of_what_apply_would_write() {
    let why = eden_writes(&format!(
        "{EDEN}[game.0100000000010000]\nplace = [\"mods/Fresh\"]\n"
    ))
    .expect_err("a backup made from it would miss the mod");

    assert!(why.contains("run `emukeep apply eden` first"), "{why}");
}

#[test]
fn a_games_own_file_is_among_what_apply_would_write_of_a_target_never_run() {
    let writes = eden_writes(&format!(
        "{EDEN}[game.0100000000010000.\"custom.ini\".Renderer]\nuse_vsync = 1\n"
    ))
    .expect("what it would write can be told");

    assert!(
        writes
            .files
            .iter()
            .any(|path| path.ends_with("custom/0100000000010000.ini")),
        "{writes:?}"
    );
}
