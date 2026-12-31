//! Which install `update` follows and how it is promoted, read from the adapters of fixture homes:
//! an AppImage by its path, a Flathub install by its commit, and every other kind left alone with
//! the reason. The files backed up are the logical ones and the per-game ones the intent names.

mod support;

use std::fs;
use std::path::Path;
use std::sync::Arc;

use emukeep_core::adapters::version::VersionScheme;
use emukeep_core::adapters::{AdapterRegistry, AppImageRuntime, Host, Installation};
use emukeep_core::intent::{self, Intent};
use emukeep_core::update::{self, Age, Candidate, Promotable, Refusal};
use support::appimage::StandIn;
use support::homes::Home;

fn cemu(version: &str) -> StandIn {
    StandIn::new().member(
        "usr/bin/Cemu",
        format!("\0Cemu {version}\0Cemu 1.25.0 or above are supported\0").as_bytes(),
    )
}

/// The intent dir `files` makes (path → text), loaded through `registry`.
fn intent(registry: &AdapterRegistry, files: &[(&str, &str)]) -> (tempfile::TempDir, Intent) {
    let dir = tempfile::tempdir().expect("intent dir");
    for (path, text) in files {
        let path = dir.path().join(path);
        fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        fs::write(path, text).expect("write");
    }
    let loaded = intent::load(dir.path(), registry).unwrap_or_else(|problems| {
        let lines: Vec<_> = problems.iter().map(ToString::to_string).collect();
        panic!("the intent is refused: {lines:?}");
    });
    (dir, loaded)
}

fn registry(home: &Path, runtime: StandIn) -> AdapterRegistry {
    AdapterRegistry::on(Host::at(home)).with_appimage_runtime(Arc::new(runtime))
}

fn followed(
    registry: &AdapterRegistry,
    intent: &Intent,
    name: &str,
) -> Result<update::Followed, String> {
    refused(registry, intent, name).map_err(Refusal::into_reason)
}

fn refused(
    registry: &AdapterRegistry,
    intent: &Intent,
    name: &str,
) -> Result<update::Followed, Refusal> {
    let target = &intent.targets()[name];
    let adapter = registry.adapter(name, target);
    update::followed(intent, name, adapter.as_deref())
}

#[test]
fn an_appimage_is_promoted_at_its_path_and_backs_up_its_logical_and_game_files() {
    let home = Home::from_fixture("cemu-appimage");
    let registry = registry(home.path(), cemu("2.6"));
    let (_dir, intent) = intent(
        &registry,
        &[(
            "emulators/cemu.toml",
            "[game.0005000010145d00.\"gameProfile.ini\".CPU]\ncpuMode = 4\n",
        )],
    );

    let followed = followed(&registry, &intent, "cemu").expect("followed");

    assert_eq!(
        followed.promotable,
        Promotable::Program {
            path: home.path().join("Applications/Cemu-2.6.AppImage")
        }
    );
    assert_eq!(followed.version.as_deref(), Some("2.6"));
    assert!(
        followed
            .files
            .contains(&home.path().join(".config/Cemu/settings.xml")),
        "{:?}",
        followed.files
    );
    assert!(
        followed
            .files
            .iter()
            .any(|file| file.ends_with("gameProfiles/0005000010145d00.ini")),
        "{:?}",
        followed.files
    );
}

#[test]
fn a_flathub_install_is_promoted_by_its_commit_in_its_own_installation() {
    let home = Home::from_fixture("eden-flatpak");
    let commit = "ab".repeat(32);
    home.deploy_flatpak(
        "dev.eden_emu.eden",
        "stable",
        &commit,
        "[Application]\nname=dev.eden_emu.eden\nruntime=org.kde.Platform/x86_64/6.9\n",
    );
    let registry = registry(home.path(), StandIn::new());
    let (_dir, intent) = intent(&registry, &[("emulators/eden.toml", "")]);

    let followed = followed(&registry, &intent, "eden").expect("followed");

    assert_eq!(
        followed.promotable,
        Promotable::Flatpak {
            installation: Installation::User,
            app_ref: "app/dev.eden_emu.eden/x86_64/stable".to_owned(),
            installed_commit: commit,
        }
    );
}

#[test]
fn a_flatpak_check_update_cannot_probe_is_not_updated_by_emukeep() {
    let home = Home::from_fixture("ryubing-flatpak");
    home.deploy_flatpak(
        "io.github.ryubing.Ryujinx",
        "stable",
        &"cd".repeat(32),
        "[Application]\nname=io.github.ryubing.Ryujinx\nruntime=org.freedesktop.Platform/x86_64/24.08\n",
    );
    let registry = registry(home.path(), StandIn::new());
    let (_dir, intent) = intent(&registry, &[("emulators/ryubing.toml", "")]);

    let why = followed(&registry, &intent, "ryubing").expect_err("left alone");

    assert!(why.contains("cannot probe"), "{why}");
}

#[test]
fn a_tarball_install_is_not_updated_by_emukeep() {
    let home = Home::from_fixture("ryubing-tarball");
    let registry = registry(home.path(), StandIn::new());
    let (_dir, intent) = intent(&registry, &[("emulators/ryubing.toml", "")]);

    let why = followed(&registry, &intent, "ryubing").expect_err("left alone");

    assert!(why.contains("AppImage"), "{why}");
}

#[test]
fn a_generic_target_and_a_frontend_are_not_updated_by_emukeep() {
    let home = Home::from_fixture("ppsspp");
    let registry = registry(home.path(), StandIn::new());
    let (_dir, intent) = intent(
        &registry,
        &[
            (
                "emulators/ppsspp.toml",
                "[paths]\n\"ppsspp.ini\" = { path = \"~/.config/ppsspp/PSP/SYSTEM/ppsspp.ini\", format = \"ini\" }\n",
            ),
            ("emukeep.toml", "[frontend.esde]\n"),
        ],
    );

    let generic = followed(&registry, &intent, "ppsspp").expect_err("generic");
    let frontend = followed(&registry, &intent, "esde").expect_err("frontend");

    assert!(generic.contains("generic"), "{generic}");
    assert!(frontend.contains("itself"), "{frontend}");
}

#[test]
fn a_candidate_older_than_the_installed_build_is_told_by_its_version() {
    let home = Home::from_fixture("cemu-appimage");
    let older = registry(home.path(), cemu("2.5"));
    let (_dir, intent) = intent(&older, &[("emulators/cemu.toml", "")]);
    let adapter = older
        .adapter("cemu", &intent.targets()["cemu"])
        .expect("adapter");
    let installed = VersionScheme::Dotted.parse("2.6");
    let image = home.path().join("Cemu-candidate.AppImage");
    emukeep_testkit::write_executable(&image, b"#!");
    let candidate = Candidate::local(&image);

    let age = update::age(adapter.as_ref(), installed.as_ref(), &candidate);

    assert_eq!(age, Age::Older("2.5".to_owned()));
    let newer = VersionScheme::Dotted.parse("2.4");
    assert_eq!(
        update::age(adapter.as_ref(), newer.as_ref(), &candidate),
        Age::Newer(Some("2.5".to_owned()))
    );
}

const DOLPHIN: &str = "org.DolphinEmu.dolphin-emu";

fn metadata(app: &str) -> String {
    format!("[Application]\nname={app}\nruntime=org.kde.Platform/x86_64/6.9\n")
}

#[test]
fn what_emukeep_never_promotes_is_told_from_what_it_cannot_tell_now() {
    let home = Home::from_fixture("ryubing-flatpak");
    home.deploy_flatpak(
        "io.github.ryubing.Ryujinx",
        "stable",
        &"cd".repeat(32),
        &metadata("io.github.ryubing.Ryujinx"),
    );
    let registry = registry(home.path(), StandIn::new());
    let (_dir, intent) = intent(
        &registry,
        &[
            ("emulators/ryubing.toml", ""),
            ("emulators/dolphin.toml", ""),
        ],
    );

    let unprobed = refused(&registry, &intent, "ryubing");
    let absent = refused(&registry, &intent, "dolphin");

    assert!(matches!(unprobed, Err(Refusal::Never(_))), "{unprobed:?}");
    assert!(matches!(absent, Err(Refusal::NotNow(_))), "{absent:?}");
}

#[test]
fn a_flatpak_whose_installed_commit_cannot_be_read_is_not_refused_for_good() {
    let home = tempfile::tempdir().expect("home");
    // A deployment that is not under `<arch>/<branch>/<commit>`.
    fs::create_dir_all(
        home.path()
            .join(".local/share/flatpak/app")
            .join(DOLPHIN)
            .join("current/active"),
    )
    .expect("mkdir");
    let registry = registry(home.path(), StandIn::new());
    let (_dir, intent) = intent(&registry, &[("emulators/dolphin.toml", "")]);

    let why = refused(&registry, &intent, "dolphin");

    assert!(
        matches!(&why, Err(Refusal::NotNow(why)) if why.contains("installed commit")),
        "{why:?}"
    );
}

#[test]
fn a_flathub_emulator_with_no_config_yet_is_one_emukeep_promotes() {
    for (name, app) in [
        ("dolphin", DOLPHIN),
        ("eden", "dev.eden_emu.eden"),
        ("retroarch", "org.libretro.RetroArch"),
    ] {
        let home = Home::empty();
        fs::create_dir_all(
            home.path()
                .join(".local/share/flatpak/app")
                .join(app)
                .join("current/active"),
        )
        .expect("mkdir");
        home.deploy_flatpak(app, "stable", &"ab".repeat(32), &metadata(app));
        let registry = registry(home.path(), StandIn::new());
        let (_dir, intent) = intent(&registry, &[(&format!("emulators/{name}.toml"), "")]);

        let followed = followed(&registry, &intent, name);

        assert!(followed.is_ok(), "{name}: {followed:?}");
    }
}

#[test]
fn es_de_and_vita3k_are_said_to_update_themselves() {
    let home = tempfile::tempdir().expect("home");
    let registry = registry(home.path(), StandIn::new());
    let (_dir, intent) = intent(
        &registry,
        &[
            (
                "emulators/vita3k.toml",
                "[paths]\n\"config.yml\" = { path = \"~/.config/Vita3K/config.yml\", format = \"yaml\" }\n",
            ),
            ("emukeep.toml", "[frontend.esde]\n"),
        ],
    );

    for name in ["esde", "vita3k"] {
        assert_eq!(
            refused(&registry, &intent, name),
            Err(Refusal::Never(
                "it updates itself, while the update check in its settings is on".to_owned()
            )),
            "{name}"
        );
    }
}

/// A runtime that removes the image it is asked to read, as an AppImage deleted or replaced while
/// emukeep looks at it.
#[derive(Debug)]
struct Vanishing;

impl AppImageRuntime for Vanishing {
    fn extract(&self, image: &Path, _: &str, _: &Path) -> std::io::Result<()> {
        fs::remove_file(image)
    }
}

#[test]
fn an_install_that_goes_away_while_it_is_read_is_not_refused_for_good() {
    let home = Home::from_fixture("cemu-appimage");
    let loaded = registry(home.path(), StandIn::new());
    let (_dir, intent) = intent(&loaded, &[("emulators/cemu.toml", "")]);
    let registry =
        AdapterRegistry::on(Host::at(home.path())).with_appimage_runtime(Arc::new(Vanishing));

    let why = refused(&registry, &intent, "cemu");

    assert!(
        matches!(&why, Err(Refusal::NotNow(why)) if why.contains("gone")),
        "{why:?}"
    );
}
