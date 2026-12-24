//! What `doctor` says `check-update` and `update` need: gamescope's headless backend for an
//! emulator that opens a window, a new enough Flatpak for a Flatpak install, GitHub's API with its
//! rate limit, and the room a candidate takes. Each is ready, a warning or missing, with a fix.

mod support;

use emukeep_core::adapters::{AdapterRegistry, Host};
use emukeep_core::doctor::{Check, Feature, Gate, Report, RuntimeNeed, Status, Targets, Usage};
use emukeep_core::update::{Budget, PolkitAnswer};
use support::contract::FakeProcesses;
use support::doctor::{Fixture, Tools};
use support::homes::Home;

const EDEN: &str = "[\"qt-config.ini\".Renderer]\nresolution_setup = \"2x\"\n";

fn examine(home: &str, tools: &Tools) -> (Fixture, Report) {
    let fixture = Fixture {
        home: Home::from_fixture(home),
        processes: Box::new(FakeProcesses::default()),
    };
    fixture.intent_file("emulators/eden.toml", EDEN);
    let host = Host {
        path: vec![fixture.home.path().join("usr/bin")],
        flatpak_system: None,
        ..Host::at(fixture.home.path())
    };
    let report = fixture.examine_update(&AdapterRegistry::on(host), tools);
    (fixture, report)
}

fn checks(report: &Report) -> Vec<Check> {
    let Usage::Used(checks) = report.usage(Feature::Update) else {
        panic!(
            "check-update is not used: {:?}",
            report.usage(Feature::Update)
        );
    };
    checks.clone()
}

fn named(report: &Report, name: &str) -> Check {
    checks(report)
        .into_iter()
        .find(|check| check.name == name)
        .unwrap_or_else(|| panic!("no check `{name}` in {:#?}", checks(report)))
}

#[test]
fn a_machine_with_everything_is_ready_for_an_emulator_that_opens_a_window() {
    let (_home, report) = examine("eden-native", &Tools::default());

    assert_eq!(named(&report, "gamescope for eden").status, Status::Ready);
    assert_eq!(
        named(&report, "GitHub API for --candidate").status,
        Status::Ready
    );
    assert_eq!(
        named(&report, "disk space for candidates").status,
        Status::Ready
    );
    assert!(matches!(
        report.gate(Feature::Update, Targets::One("eden")),
        Gate::Go { .. }
    ));
}

#[test]
fn a_gamescope_without_a_headless_backend_is_missing_with_a_fix_and_stops_the_command() {
    let tools = Tools {
        gamescope: Err("this gamescope has no headless backend (--backend headless)".to_owned()),
        ..Tools::default()
    };
    let (_home, report) = examine("eden-native", &tools);

    let check = named(&report, "gamescope for eden");
    assert_eq!(check.status, Status::Missing);
    assert!(check.fix.is_some());
    assert!(matches!(
        report.gate(Feature::Update, Targets::One("eden")),
        Gate::Stop { .. }
    ));
}

#[test]
fn a_flatpak_install_needs_flatpak_1_14_10_and_an_older_one_is_missing() {
    let old = Tools {
        flatpak: Ok(vec![1, 14, 8]),
        ..Tools::default()
    };
    let (_home, report) = examine("eden-flatpak", &old);
    assert_eq!(named(&report, "flatpak for eden").status, Status::Missing);

    let exact = Tools {
        flatpak: Ok(vec![1, 14, 10]),
        ..Tools::default()
    };
    let (_home, report) = examine("eden-flatpak", &exact);
    assert_eq!(named(&report, "flatpak for eden").status, Status::Ready);
}

#[test]
fn flatpak_is_not_asked_about_for_an_install_that_is_not_one() {
    let (_home, report) = examine("eden-native", &Tools::default());

    assert!(
        !checks(&report)
            .iter()
            .any(|check| check.name.starts_with("flatpak"))
    );
}

#[test]
fn a_low_rate_limit_or_an_unreachable_github_or_little_room_only_warn() {
    let tools = Tools {
        github: Ok(Budget {
            remaining: 2,
            limit: 60,
            resets: "2026-12-23 14:00:00 UTC".to_owned(),
        }),
        space: Ok(10_000_000),
        ..Tools::default()
    };
    let (_home, report) = examine("eden-native", &tools);
    let github = named(&report, "GitHub API for --candidate");
    assert_eq!(github.status, Status::Warning);
    assert!(
        github.detail.contains("2026-12-23 14:00:00 UTC"),
        "{}",
        github.detail
    );
    assert_eq!(
        named(&report, "disk space for candidates").status,
        Status::Warning
    );

    let offline = Tools {
        github: Err("no route".to_owned()),
        ..Tools::default()
    };
    let (_home, report) = examine("eden-native", &offline);
    assert_eq!(
        named(&report, "GitHub API for --candidate").status,
        Status::Warning
    );
    assert!(matches!(
        report.gate(Feature::Update, Targets::One("eden")),
        Gate::Go { .. }
    ));
}

#[test]
fn a_channel_the_emulators_releases_do_not_have_is_missing_naming_the_ones_there_are() {
    let fixture = Fixture {
        home: Home::from_fixture("cemu-native"),
        processes: Box::new(FakeProcesses::default()),
    };
    fixture.intent_file(
        "emulators/cemu.toml",
        "[\"settings.xml\".content]\ncheck_update = false\n",
    );
    fixture.intent_file("emukeep.toml", "[update.cemu]\nchannel = \"preveiw\"\n");
    let host = Host {
        path: vec![fixture.home.path().join("usr/bin")],
        flatpak_system: None,
        ..Host::at(fixture.home.path())
    };

    let report = fixture.examine_update(&AdapterRegistry::on(host), &Tools::default());

    let channel = named(&report, "update channel for cemu");
    assert_eq!(channel.status, Status::Missing);
    assert!(
        channel.detail.contains("stable, preview"),
        "{}",
        channel.detail
    );
    assert!(matches!(
        report.gate(Feature::Update, Targets::One("cemu")),
        Gate::Stop { .. }
    ));
}

const EDEN_APP: &str = "dev.eden_emu.eden";
const COMMIT: &str = "d9d4e0994cd845e911622f1d5de8ecfda4658cfb9e3d49b166b1a74c169142a7";

/// Eden installed as a Flatpak in the shape Flatpak leaves it, on `branch`, with `intent`.
fn examine_deployed(branch: &str, shared: &str, tools: &Tools) -> Report {
    let fixture = Fixture {
        home: Home::from_fixture("eden-flatpak"),
        processes: Box::new(FakeProcesses::default()),
    };
    fixture.home.deploy_flatpak(
        EDEN_APP,
        branch,
        COMMIT,
        &format!(
            "[Application]\nname={EDEN_APP}\nruntime=org.kde.Platform/x86_64/6.9\ncommand=eden\n"
        ),
    );
    fixture.intent_file("emulators/eden.toml", EDEN);
    fixture.intent_file("emukeep.toml", shared);
    let host = Host {
        path: vec![fixture.home.path().join("usr/bin")],
        flatpak_system: None,
        ..Host::at(fixture.home.path())
    };
    fixture.examine_update(&AdapterRegistry::on(host), tools)
}

#[test]
fn a_flatpak_target_needs_ostree_and_without_it_the_check_is_missing_with_the_fix() {
    let without = Tools {
        ostree: Err("ostree cannot be run: not found".to_owned()),
        ..Tools::default()
    };
    let (_home, report) = examine("eden-flatpak", &without);

    let check = named(&report, "ostree for eden");
    assert_eq!(check.status, Status::Missing);
    assert!(
        check
            .fix
            .as_deref()
            .is_some_and(|fix| fix.contains("install ostree"))
    );
    assert!(matches!(
        report.gate(Feature::Update, Targets::One("eden")),
        Gate::Stop { .. }
    ));
    let (_home, report) = examine("eden-flatpak", &Tools::default());
    assert_eq!(named(&report, "ostree for eden").status, Status::Ready);
}

#[test]
fn ostree_is_not_asked_about_for_a_target_that_is_no_flatpak() {
    let without = Tools {
        ostree: Err("not found".to_owned()),
        ..Tools::default()
    };
    let (_home, report) = examine("eden-native", &without);

    assert!(
        !checks(&report)
            .iter()
            .any(|check| check.name.starts_with("ostree"))
    );
}

#[test]
fn a_runtime_the_tip_needs_and_the_machine_lacks_is_ready_with_room_and_a_warning_without_it() {
    let need = Some(RuntimeNeed {
        runtime: "org.kde.Platform/x86_64/6.11".to_owned(),
        download: 413_300_000,
    });
    let room = Tools {
        runtime: Ok(need.clone()),
        installation_space: Ok(5_000_000_000),
        ..Tools::default()
    };
    let short = Tools {
        runtime: Ok(need),
        installation_space: Ok(900_000_000),
        ..Tools::default()
    };

    let with_room = named(
        &examine_deployed("stable", "", &room),
        "runtime space for eden",
    );
    let without = named(
        &examine_deployed("stable", "", &short),
        "runtime space for eden",
    );

    assert_eq!(with_room.status, Status::Ready);
    assert_eq!(without.status, Status::Warning);
    for check in [&with_room, &without] {
        assert!(
            check.detail.contains("org.kde.Platform//6.11") && check.detail.contains("413.3 MB"),
            "{}",
            check.detail
        );
    }
    assert!(
        without
            .fix
            .as_deref()
            .is_some_and(|fix| fix.contains("--no-runtime-install"))
    );
}

#[test]
fn a_tip_on_an_installed_runtime_has_no_runtime_check_and_one_that_cannot_be_told_only_warns() {
    let report = examine_deployed("stable", "", &Tools::default());
    assert!(
        !checks(&report)
            .iter()
            .any(|check| check.name.starts_with("runtime space"))
    );

    let unknown = Tools {
        runtime: Err("Flathub cannot be reached".to_owned()),
        ..Tools::default()
    };
    let report = examine_deployed("stable", "", &unknown);
    assert_eq!(
        named(&report, "runtime space for eden").status,
        Status::Warning
    );
    assert!(matches!(
        report.gate(Feature::Update, Targets::One("eden")),
        Gate::Go { .. }
    ));
}

#[test]
fn a_flatpaks_channel_is_the_branch_it_is_installed_on_and_any_other_is_missing() {
    let beta = examine_deployed(
        "stable",
        "[update.eden]\nchannel = \"beta\"\n",
        &Tools::default(),
    );
    let same = examine_deployed(
        "stable",
        "[update.eden]\nchannel = \"stable\"\n",
        &Tools::default(),
    );
    let unnamed = examine_deployed("beta", "", &Tools::default());

    let check = named(&beta, "update channel for eden");
    assert_eq!(check.status, Status::Missing);
    assert!(
        check.detail.contains("stable") && check.detail.contains("beta"),
        "{}",
        check.detail
    );
    assert!(matches!(
        beta.gate(Feature::Update, Targets::One("eden")),
        Gate::Stop { .. }
    ));
    assert!(
        !checks(&same)
            .iter()
            .any(|check| check.name == "update channel for eden")
    );
    assert!(
        !checks(&unnamed)
            .iter()
            .any(|check| check.name == "update channel for eden")
    );
}

#[test]
fn the_tips_runtime_is_needed_only_when_no_installation_has_it_and_says_its_download() {
    use emukeep_core::adapters::Installation;
    use support::flatpak::FakeFlatpak;
    let app_ref = "app/org.DolphinEmu.dolphin-emu/x86_64/stable";
    let missing = FakeFlatpak::default();
    let installed = FakeFlatpak::default();
    installed
        .installed
        .borrow_mut()
        .push("org.kde.Platform/x86_64/6.11".to_owned());
    let offline = FakeFlatpak::default().failing("remote_info", "Could not resolve hostname");

    let need = emukeep_core::doctor::tip_runtime(&missing, Installation::System, app_ref);
    let none = emukeep_core::doctor::tip_runtime(&installed, Installation::User, app_ref);
    let failed = emukeep_core::doctor::tip_runtime(&offline, Installation::User, app_ref);

    assert_eq!(
        need,
        Ok(Some(RuntimeNeed {
            runtime: "org.kde.Platform/x86_64/6.11".to_owned(),
            download: 413_300_000,
        }))
    );
    assert!(missing.calls_of("remote_info")[0].starts_with("remote_info --system "));
    assert_eq!(none, Ok(None));
    assert!(failed.is_err_and(|why| why.contains("resolve")));
}

/// Eden deployed in the system installation, as Flatpak leaves it, examined with `tools`.
fn examine_system_flatpak(tools: &Tools) -> Report {
    let fixture = Fixture {
        home: Home::from_fixture("eden-flatpak"),
        processes: Box::new(FakeProcesses::default()),
    };
    fixture.home.deploy_flatpak(
        EDEN_APP,
        "stable",
        COMMIT,
        &format!(
            "[Application]\nname={EDEN_APP}\nruntime=org.kde.Platform/x86_64/6.9\ncommand=eden\n"
        ),
    );
    let system = fixture.home.path().join("var-lib-flatpak");
    std::fs::rename(fixture.home.path().join(".local/share/flatpak"), &system)
        .expect("move the installation");
    fixture.intent_file("emulators/eden.toml", EDEN);
    let host = Host {
        path: vec![fixture.home.path().join("usr/bin")],
        flatpak_system: Some(system),
        ..Host::at(fixture.home.path())
    };
    fixture.examine_update(&AdapterRegistry::on(host), tools)
}

#[test]
fn a_system_flatpak_target_is_ready_when_polkit_needs_no_prompt_here() {
    let report = examine_system_flatpak(&Tools::default());

    let polkit = named(&report, "polkit for system Flatpak updates");
    assert_eq!(polkit.status, Status::Ready);
    assert!(polkit.detail.contains("eden"), "{}", polkit.detail);
}

#[test]
fn a_system_flatpak_target_warns_when_this_context_would_need_a_password() {
    let tools = Tools {
        polkit: Ok(PolkitAnswer::NeedsPassword),
        ..Tools::default()
    };

    let report = examine_system_flatpak(&tools);

    let polkit = named(&report, "polkit for system Flatpak updates");
    assert_eq!(polkit.status, Status::Warning);
    assert!(polkit.detail.contains("password"), "{}", polkit.detail);
    assert!(polkit.fix.is_some());
}

#[test]
fn with_no_system_flatpak_target_the_polkit_check_is_not_reported() {
    let (_home, report) = examine("eden-native", &Tools::default());

    assert!(
        !checks(&report)
            .iter()
            .any(|check| check.name.starts_with("polkit")),
        "{:#?}",
        checks(&report)
    );
}

#[test]
fn a_missing_notify_send_is_a_warning_and_never_stops_an_update() {
    let tools = Tools {
        notify_send: Err("notify-send is not on PATH".to_owned()),
        ..Tools::default()
    };

    let (_home, report) = examine("eden-native", &tools);

    let notify = named(&report, "notify-send for update notifications");
    assert_eq!(notify.status, Status::Warning);
    assert!(notify.fix.is_some());
    let (_home, ready) = examine("eden-native", &Tools::default());
    assert_eq!(
        named(&ready, "notify-send for update notifications").status,
        Status::Ready
    );
}
