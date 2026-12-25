//! Game folders and disc images: a game laid out as on the drive goes into `dev_hdd0`, a disc folder
//! and an image into ES-DE's `ps3` folder, and an encrypted image is placed with its key or
//! decrypted, by what the installed RPCS3 boots.

mod support;

use emukeep_core::import::pass::{Found, Importer};
use emukeep_testkit::ps3::{disc_iso, eboot, game_sfo};
use support::ps3::{Ps3Home, fake_7z, fake_ps3dec, options};

fn imported(found: &[Found]) -> &str {
    match found {
        [Found::Imported(what)] => what,
        other => panic!("not one import: {other:?}"),
    }
}

fn failed(found: &[Found]) -> Vec<(String, String)> {
    found
        .iter()
        .map(|one| match one {
            Found::Failed { path, reason } => (
                path.file_name()
                    .expect("a name")
                    .to_string_lossy()
                    .into_owned(),
                reason.clone(),
            ),
            other => panic!("not a failure: {other:?}"),
        })
        .collect()
}

/// A disc folder of `BLUS30001` in the watch folder, its `EBOOT.BIN` decrypted or not.
fn disc_folder(home: &Ps3Home, name: &str, decrypted: bool) -> std::path::PathBuf {
    home.write_bytes(
        &format!("Downloads/ps3/{name}/PS3_GAME/PARAM.SFO"),
        &game_sfo("BLUS30001", "Disc Game", "DG", "01.00"),
    );
    home.write_bytes(
        &format!("Downloads/ps3/{name}/PS3_GAME/USRDIR/EBOOT.BIN"),
        &eboot(decrypted),
    );
    home.write_bytes(&format!("Downloads/ps3/{name}/PS3_DISC.SFB"), b".SFB");
    home.path(&format!("Downloads/ps3/{name}"))
}

#[test]
fn a_game_laid_out_as_on_the_drive_is_moved_into_dev_hdd0_and_gets_a_serial_file() {
    let home = Ps3Home::new();
    home.write_bytes(
        "Downloads/ps3/Game/PARAM.SFO",
        &game_sfo("NPUB30133", "Game", "HG", "01.00"),
    );
    home.write("Downloads/ps3/Game/USRDIR/EBOOT.BIN", "SCE\0");
    let folder = home.path("Downloads/ps3/Game");

    let found = home.import(options(), &folder, "Game");

    imported(&found);
    assert!(home.path("hdd0/game/NPUB30133/USRDIR/EBOOT.BIN").is_file());
    assert!(!folder.exists());
    assert_eq!(home.read("roms/ps3/Game.ps3"), "NPUB30133");
    assert!(home.gamelist().contains("RPCS3 Game Serial (Standalone)"));
}

#[test]
fn game_data_laid_out_as_on_the_drive_is_moved_and_gets_no_entry() {
    let home = Ps3Home::new();
    home.write_bytes(
        "Downloads/ps3/Patch/PARAM.SFO",
        &game_sfo("BLUS30001", "Patch", "GD", "01.03"),
    );
    home.write("Downloads/ps3/Patch/USRDIR/EBOOT.BIN", "SCE\0");

    let found = home.import(options(), &home.path("Downloads/ps3/Patch"), "Patch");

    imported(&found);
    assert!(home.path("hdd0/game/BLUS30001/PARAM.SFO").is_file());
    assert!(home.names("roms/ps3").is_empty());
}

#[test]
fn a_different_folder_already_in_dev_hdd0_fails_with_its_path() {
    let home = Ps3Home::new();
    home.write("hdd0/game/BLUS30001/USRDIR/OTHER", "x");
    home.write_bytes(
        "Downloads/ps3/Patch/PARAM.SFO",
        &game_sfo("BLUS30001", "Patch", "GD", "01.03"),
    );
    home.write("Downloads/ps3/Patch/USRDIR/EBOOT.BIN", "SCE\0");

    let found = home.import(options(), &home.path("Downloads/ps3/Patch"), "Patch");

    let reasons = failed(&found);
    assert!(
        reasons[0]
            .1
            .contains(&home.path("hdd0/game/BLUS30001").display().to_string()),
        "{reasons:?}"
    );
    assert!(home.path("Downloads/ps3/Patch/PARAM.SFO").is_file());
}

#[test]
fn a_disc_folder_is_moved_into_es_de_s_folder_and_started_as_a_folder() {
    let home = Ps3Home::new();
    let folder = disc_folder(&home, "Disc Game (USA)", true);

    let found = home.import(options(), &folder, "Disc Game (USA)");

    imported(&found);
    assert!(
        home.path("roms/ps3/Disc Game (USA).ps3/PS3_GAME/PARAM.SFO")
            .is_file()
    );
    assert!(!folder.exists());
    let list = home.gamelist();
    assert!(
        list.contains("<path>./Disc Game (USA).ps3</path>"),
        "{list}"
    );
    assert!(
        list.contains("<altemulator>RPCS3 Directory (Standalone)</altemulator>"),
        "{list}"
    );
}

#[test]
fn a_ps3_system_with_no_command_for_folders_fails_the_folder_and_moves_it_back() {
    let home = Ps3Home::new();
    home.write(
        "ES-DE/custom_systems/es_systems.xml",
        "<systemList>\n<system>\n<name>ps3</name>\n<path>%ROMPATH%/ps3</path>\n<extension>.ps3 .iso</extension>\n<command label=\"Mine\">/bin/echo %ROM%</command>\n</system>\n</systemList>\n",
    );
    let folder = disc_folder(&home, "Disc", true);

    let found = home.import(options(), &folder, "Disc");

    let reason = &failed(&found)[0].1;
    assert!(
        reason.contains("no command \"RPCS3 Directory (Standalone)\""),
        "{reason}"
    );
    assert!(folder.exists());
    assert!(home.names("roms/ps3").is_empty());
}

#[test]
fn a_disc_folder_whose_eboot_is_encrypted_fails() {
    let home = Ps3Home::new();
    let folder = disc_folder(&home, "Disc", false);

    let found = home.import(options(), &folder, "Disc");

    assert!(failed(&found)[0].1.contains("encrypted"), "{found:?}");
    assert!(folder.exists());
    assert!(home.names("roms/ps3").is_empty());
}

#[test]
fn a_disc_game_whose_title_id_an_entry_has_is_already_in_the_library() {
    let home = Ps3Home::new();
    home.write_bytes(
        "roms/ps3/Held.ps3/PS3_GAME/PARAM.SFO",
        &game_sfo("BLUS30001", "Held", "DG", "01.00"),
    );
    let folder = disc_folder(&home, "Disc", true);
    let image = home.download("Image.iso", &disc_iso("BLUS30001", "Disc Game", true));

    let from_folder = home.import(options(), &folder, "Disc");
    let from_image = home.import(options(), &image, "Image");

    assert!(
        matches!(from_folder.as_slice(), [Found::AlreadyInLibrary(_)]),
        "{from_folder:?}"
    );
    assert!(
        matches!(from_image.as_slice(), [Found::AlreadyInLibrary(_)]),
        "{from_image:?}"
    );
}

#[test]
fn a_decrypted_image_is_placed_as_it_is_when_rpcs3_boots_images() {
    let home = Ps3Home::new();
    let image = home.download(
        "Disc Game (USA).iso",
        &disc_iso("BLUS30001", "Disc Game", true),
    );

    let found = home.import(options(), &image, "Disc Game (USA)");

    imported(&found);
    assert!(home.path("roms/ps3/Disc Game (USA).iso").is_file());
    assert!(!image.exists());
    let list = home.gamelist();
    assert!(
        list.contains("<altemulator>RPCS3 ISO (Standalone)</altemulator>"),
        "{list}"
    );
}

#[test]
fn a_decrypted_image_is_extracted_into_a_disc_folder_when_rpcs3_does_not_boot_images() {
    let home = Ps3Home::new();
    home.rpcs3_version("RPCS3 0.0.38-18000-abcdef12 Alpha");
    disc_folder(&home, "fixture-disc", true);
    std::fs::rename(
        home.path("Downloads/ps3/fixture-disc"),
        home.path("fixture-disc"),
    )
    .expect("move the fixture out");
    let seven = fake_7z(&home, "fixture-disc");
    let image = home.download("Disc.iso", &disc_iso("BLUS30001", "Disc Game", true));
    let mut options = options();
    options.seven_zip = Some(seven.program.clone());

    let found = home.import(options, &image, "Disc");

    let what = imported(&found);
    assert!(what.contains("does not boot disc images"), "{what}");
    assert!(home.path("roms/ps3/Disc.ps3/PS3_GAME/PARAM.SFO").is_file());
    assert_eq!(seven.calls().len(), 1);
    assert!(home.gamelist().contains("RPCS3 Directory (Standalone)"));
    assert!(
        home.names("Downloads/ps3")
            .iter()
            .all(|name| !name.starts_with('.')),
        "no scratch is left"
    );
}

#[test]
fn an_image_rpcs3_cannot_boot_fails_without_7z_naming_it() {
    let home = Ps3Home::new();
    home.rpcs3_version("RPCS3 0.0.38-18000-abcdef12 Alpha");
    let image = home.download("Disc.iso", &disc_iso("BLUS30001", "Disc Game", true));

    let found = home.import(options(), &image, "Disc");

    assert!(
        failed(&found)[0].1.starts_with("7z is not on PATH"),
        "{found:?}"
    );
}

#[test]
fn an_rpcs3_whose_version_cannot_be_read_counts_as_booting_no_image_and_says_why() {
    let home = Ps3Home::new();
    home.rpcs3_version("something else entirely");
    let image = home.download("Disc.iso", &disc_iso("BLUS30001", "Disc Game", true));

    let found = home.import(options(), &image, "Disc");

    let reason = &failed(&found)[0].1;
    assert!(
        reason.contains("RPCS3's version cannot be read"),
        "{reason}"
    );
    assert!(reason.contains("taken not to boot disc images"), "{reason}");
    assert!(reason.contains("it has no log yet"), "{reason}");
}

#[test]
fn a_version_that_cannot_be_read_says_what_rpcs3_complained_and_what_its_log_holds() {
    let home = Ps3Home::new();
    home.rpcs3_version("");
    home.rpcs3_complains("qt.qpa.xcb: could not connect to display");
    home.write(
        ".cache/rpcs3/RPCS3.log",
        "·! 0:00:00.0 SYS: no version here\n",
    );
    let image = home.download("Disc.iso", &disc_iso("BLUS30001", "Disc Game", true));

    let found = home.import(options(), &image, "Disc");

    let reason = &failed(&found)[0].1;
    assert!(reason.contains("could not connect to display"), "{reason}");
    assert!(reason.contains("its log names no build"), "{reason}");
}

#[test]
fn an_encrypted_image_is_placed_with_its_key_renamed_after_it_when_rpcs3_boots_them() {
    let home = Ps3Home::new();
    let ps3dec = fake_ps3dec(&home, None, Some("never run"));
    let folder = home.path("Downloads/ps3/Pack");
    home.write_bytes(
        "Downloads/ps3/Pack/Disc Game (USA).iso",
        &disc_iso("BLUS30001", "Disc Game", false),
    );
    home.write_bytes("Downloads/ps3/Pack/redump.dkey", &[1u8; 16]);
    let mut options = options();
    options.ps3dec = Ok(ps3dec.program.clone());

    let found = home.import(options, &folder, "Pack");

    imported(&found);
    assert_eq!(home.names("roms/ps3"), ["Pack.dkey", "Pack.iso"]);
    assert!(ps3dec.calls().is_empty(), "PS3Dec was not run");
}

#[test]
fn the_key_of_the_image_s_own_name_is_taken_over_another() {
    let home = Ps3Home::new();
    let image = home.download("Disc.iso", &disc_iso("BLUS30001", "Disc Game", false));
    home.download("Disc.dkey", &[1u8; 16]);
    home.download("Other.dkey", &[2u8; 16]);

    let found = home.import(options(), &image, "Disc");

    imported(&found);
    assert_eq!(
        std::fs::read(home.path("roms/ps3/Disc.dkey")).expect("placed"),
        [1u8; 16]
    );
    assert!(home.path("Downloads/ps3/Other.dkey").exists());
}

#[test]
fn an_encrypted_image_is_decrypted_with_ps3dec_when_rpcs3_does_not_boot_them() {
    let home = Ps3Home::new();
    home.rpcs3_version("RPCS3 0.0.40-19000-abcdef12 Alpha");
    let decrypted = disc_iso("BLUS30001", "Disc Game", true);
    let ps3dec = fake_ps3dec(&home, Some(&decrypted), None);
    let image = home.download("Disc.iso", &disc_iso("BLUS30001", "Disc Game", false));
    home.download("Disc.dkey", b"00112233445566778899aabbccddeeff\n");
    let mut options = options();
    options.ps3dec = Ok(ps3dec.program.clone());

    let found = home.import(options, &image, "Disc");

    let what = imported(&found);
    assert!(what.contains("decrypted with PS3Dec"), "{what}");
    let calls = ps3dec.calls();
    assert_eq!(calls.len(), 1);
    assert!(
        calls[0].starts_with("d key 00112233445566778899AABBCCDDEEFF "),
        "{calls:?}"
    );
    assert_eq!(
        std::fs::read(home.path("roms/ps3/Disc.iso")).expect("placed"),
        decrypted
    );
    assert!(image.exists(), "the pass trashes the source");
    assert!(
        home.names("Downloads/ps3")
            .iter()
            .all(|name| !name.starts_with('.')),
        "no scratch is left"
    );
}

#[test]
fn an_encrypted_image_with_no_key_or_a_key_that_is_none_fails() {
    let home = Ps3Home::new();
    let alone = home.download("Alone.iso", &disc_iso("BLUS30001", "Disc Game", false));
    let bad = home.download("Bad.iso", &disc_iso("BLUS30002", "Disc Game", false));
    home.download("Bad.dkey", b"not a key");

    let no_key = home.import(options(), &alone, "Alone");
    let bad_key = home.import(options(), &bad, "Bad");

    assert!(
        failed(&no_key)[0].1.contains("no .dkey was found"),
        "{no_key:?}"
    );
    let reasons = failed(&bad_key);
    assert!(
        reasons
            .iter()
            .any(|(name, why)| name == "Bad.dkey" && why.contains("16 bytes nor 32 hex digits")),
        "{reasons:?}"
    );
}

#[test]
fn without_ps3dec_an_image_rpcs3_cannot_boot_fails_naming_it() {
    let home = Ps3Home::new();
    home.rpcs3_version("RPCS3 0.0.40-19000-abcdef12 Alpha");
    let image = home.download("Disc.iso", &disc_iso("BLUS30001", "Disc Game", false));
    home.download("Disc.dkey", &[1u8; 16]);

    let found = home.import(options(), &image, "Disc");

    let reason = &failed(&found)[0].1;
    assert!(reason.starts_with("PS3Dec is not on PATH"), "{reason}");
    assert!(!reason.contains("http"), "no link: {reason}");
}

#[test]
fn ps3dec_failing_or_leaving_an_encrypted_image_fails_the_image_and_its_key() {
    for (makes, fails) in [
        (None, Some("ERROR: bad key")),
        (Some(disc_iso("BLUS30001", "Disc Game", false)), None),
    ] {
        let home = Ps3Home::new();
        home.rpcs3_version("RPCS3 0.0.40-19000-abcdef12 Alpha");
        let ps3dec = fake_ps3dec(&home, makes.as_deref(), fails);
        let image = home.download("Disc.iso", &disc_iso("BLUS30001", "Disc Game", false));
        home.download("Disc.dkey", &[1u8; 16]);
        let mut options = options();
        options.ps3dec = Ok(ps3dec.program.clone());

        let found = home.import(options, &image, "Disc");

        let reasons = failed(&found);
        assert_eq!(reasons.len(), 2, "{reasons:?}");
        assert_eq!(reasons[0].0, "Disc.iso");
        assert_eq!(reasons[1].0, "Disc.dkey");
        assert!(
            reasons[0].1.starts_with("decryption with Disc.dkey failed"),
            "{reasons:?}"
        );
        assert!(home.names("roms/ps3").is_empty());
    }
}

#[test]
fn an_interrupted_decryption_leaves_the_image_and_its_key_where_they_were() {
    let home = Ps3Home::new();
    home.rpcs3_version("RPCS3 0.0.40-19000-abcdef12 Alpha");
    let ps3dec = fake_ps3dec(&home, None, None);
    let image = home.download("Disc.iso", &disc_iso("BLUS30001", "Disc Game", false));
    let key = home.download("Disc.dkey", &[1u8; 16]);
    let mut options = options();
    options.ps3dec = Ok(ps3dec.program.clone());
    let asked = std::cell::Cell::new(0);
    let interrupted = || {
        asked.set(asked.get() + 1);
        asked.get() > 5
    };

    let found = home.importer(options).import(&image, "Disc", &interrupted);

    assert_eq!(found, [Found::Interrupted]);
    assert!(image.exists() && key.exists());
    assert!(home.names("roms/ps3").is_empty());
    assert!(
        home.names("Downloads/ps3")
            .iter()
            .all(|name| !name.starts_with('.')),
        "no scratch is left"
    );
}

#[test]
fn a_disc_key_with_no_image_fails() {
    let home = Ps3Home::new();
    let key = home.download("Lone.dkey", &[1u8; 16]);

    let found = home.import(options(), &key, "Lone");

    assert!(failed(&found)[0].1.contains("no disc image"), "{found:?}");
}

#[test]
fn a_loose_image_s_companion_is_its_key() {
    let home = Ps3Home::new();
    let image = home.download("Disc.iso", &disc_iso("BLUS30001", "Disc Game", false));
    home.download("Disc.dkey", &[1u8; 16]);
    home.download("Other.dkey", &[1u8; 16]);

    let companions = home.importer(options()).companions(&image);

    assert_eq!(companions, [home.path("Downloads/ps3/Disc.dkey")]);
}

#[test]
fn with_no_display_the_build_is_read_from_rpcs3_s_log() {
    let home = Ps3Home::new();
    home.rpcs3_version("qt.qpa.xcb: could not connect to display :0");
    home.write(
        ".cache/rpcs3/RPCS3.log",
        "\u{feff}RPCS3 v0.0.42-19759-ffc50905 Alpha | master\nArchitecture: x64\n",
    );
    let image = home.download("Disc.iso", &disc_iso("BLUS30001", "Disc Game", true));

    let found = home.import(options(), &image, "Disc");

    imported(&found);
    assert!(home.path("roms/ps3/Disc.iso").is_file());
}
