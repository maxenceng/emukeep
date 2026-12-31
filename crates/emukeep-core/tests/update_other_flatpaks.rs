//! Which installed Flatpak apps `update` lists as not its own, from the adapters of fixture homes
//! and a fake `flatpak`: every one but those emukeep promotes, or may promote.

mod support;

use std::fs;
use std::sync::Arc;

use emukeep_core::adapters::{AdapterRegistry, Host, Installation};
use emukeep_core::intent::{self, Intent};
use emukeep_core::update::{self, InstalledApp, OtherFlatpaks};
use support::appimage::StandIn;
use support::flatpak::FakeFlatpak;
use support::homes::Home;

use Installation::{System, User};

const DOLPHIN: &str = "org.DolphinEmu.dolphin-emu";
const PPSSPP: &str = "org.ppsspp.PPSSPP";
const PRIMEHACK: &str = "io.github.shiiion.primehack";
const BROWSER: &str = "com.google.Chrome";

const GENERIC: &str =
    "[paths]\n\"config.ini\" = { path = \"~/.config/x/config.ini\", format = \"ini\" }\n";

fn app_ref(id: &str, branch: &str) -> String {
    format!("app/{id}/x86_64/{branch}")
}

fn app(installation: Installation, id: &str, branch: &str) -> InstalledApp {
    InstalledApp {
        installation,
        app_ref: app_ref(id, branch),
    }
}

/// A `flatpak` that has these apps installed.
fn flatpak(apps: &[InstalledApp]) -> FakeFlatpak {
    FakeFlatpak {
        apps: Some(apps.to_vec()),
        ..FakeFlatpak::default()
    }
}

/// A home with Dolphin deployed in the user installation on `stable`.
fn dolphin_home() -> Home {
    let home = Home::empty();
    deploy(&home, DOLPHIN);
    home
}

fn deploy(home: &Home, id: &str) {
    fs::create_dir_all(
        home.path()
            .join(".local/share/flatpak/app")
            .join(id)
            .join("current/active"),
    )
    .expect("mkdir");
    home.deploy_flatpak(
        id,
        "stable",
        &"ab".repeat(32),
        &format!("[Application]\nname={id}\nruntime=org.kde.Platform/x86_64/6.9\n"),
    );
}

fn others(
    home: &Home,
    targets: &[(&str, &str)],
    flatpak: &FakeFlatpak,
) -> Result<OtherFlatpaks, String> {
    let registry =
        AdapterRegistry::on(Host::at(home.path())).with_appimage_runtime(Arc::new(StandIn::new()));
    let dir = tempfile::tempdir().expect("intent dir");
    fs::create_dir_all(dir.path().join("emulators")).expect("mkdir");
    for (name, text) in targets {
        fs::write(dir.path().join(format!("emulators/{name}.toml")), text).expect("write");
    }
    let intent: Intent = intent::load(dir.path(), &registry).expect("the intent loads");
    let handled = update::handled_flatpaks(&intent, &|name| {
        registry.adapter(name, &intent.targets()[name])
    });
    update::other_flatpaks(flatpak, &handled)
}

fn listed(apps: &[InstalledApp]) -> OtherFlatpaks {
    OtherFlatpaks {
        listed: apps.to_vec(),
        withheld: Vec::new(),
    }
}

#[test]
fn only_the_followed_ref_of_the_followed_installation_is_left_off() {
    let home = dolphin_home();
    let installed = [
        app(User, DOLPHIN, "beta"),
        app(User, DOLPHIN, "stable"),
        app(System, DOLPHIN, "stable"),
    ];

    let others = others(&home, &[("dolphin", "")], &flatpak(&installed));

    assert_eq!(
        others,
        Ok(listed(&[
            app(User, DOLPHIN, "beta"),
            app(System, DOLPHIN, "stable"),
        ]))
    );
}

#[test]
fn what_the_intent_names_but_emukeep_cannot_promote_is_listed_with_what_it_does_not_name() {
    let home = dolphin_home();
    deploy(&home, PPSSPP);
    deploy(&home, PRIMEHACK);
    let installed = [
        app(User, BROWSER, "stable"),
        app(User, DOLPHIN, "stable"),
        app(User, PRIMEHACK, "stable"),
        app(User, PPSSPP, "stable"),
    ];

    let others = others(
        &home,
        &[("ppsspp", GENERIC), ("primehack", GENERIC)],
        &flatpak(&installed),
    );

    assert_eq!(others, Ok(listed(&installed)));
}

#[test]
fn an_emulator_whose_install_cannot_be_read_now_is_withheld_in_every_ref() {
    let home = Home::empty();
    // Deployed where the commit cannot be told from the path.
    fs::create_dir_all(
        home.path()
            .join(".local/share/flatpak/app")
            .join(DOLPHIN)
            .join("current/active"),
    )
    .expect("mkdir");
    let installed = [
        app(User, BROWSER, "stable"),
        app(User, DOLPHIN, "stable"),
        app(System, DOLPHIN, "beta"),
    ];

    let others = others(&home, &[("dolphin", "")], &flatpak(&installed)).expect("listed");

    assert_eq!(others.listed, [app(User, BROWSER, "stable")]);
    let withheld: Vec<_> = others.withheld.iter().map(|one| one.app.clone()).collect();
    assert_eq!(
        withheld,
        [app(User, DOLPHIN, "stable"), app(System, DOLPHIN, "beta")]
    );
    assert!(
        others.withheld[0]
            .why
            .contains("installed commit of dolphin"),
        "{}",
        others.withheld[0].why
    );
}

#[test]
fn every_emulator_emukeep_probes_is_withheld_when_flatpak_has_it_and_emukeep_finds_no_install() {
    for (name, id) in [
        ("azahar", "org.azahar_emu.Azahar"),
        ("cemu", "info.cemu.Cemu"),
        ("dolphin", DOLPHIN),
        ("duckstation", "org.duckstation.DuckStation"),
        ("eden", "dev.eden_emu.eden"),
        ("pcsx2", "net.pcsx2.PCSX2"),
        ("retroarch", "org.libretro.RetroArch"),
        ("ryubing", "io.github.ryubing.Ryujinx"),
    ] {
        let home = Home::empty();
        let installed = [app(System, id, "stable")];

        let others = others(&home, &[(name, "")], &flatpak(&installed)).expect("listed");

        assert_eq!(others.listed, [], "{name}");
        assert_eq!(others.withheld.len(), 1, "{name}");
    }
}

#[test]
fn without_flatpak_nothing_is_listed() {
    let others = others(&Home::empty(), &[], &FakeFlatpak::default());

    assert_eq!(others, Ok(listed(&[])));
}

#[test]
fn a_flatpak_that_fails_lists_nothing() {
    let failing = flatpak(&[app(User, BROWSER, "stable")])
        .failing("installed_apps --system", "flatpak ended with code 1");

    let others = others(&Home::empty(), &[], &failing);

    assert_eq!(others, Err("flatpak ended with code 1".to_owned()));
}
