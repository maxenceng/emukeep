//! Loading the per-game entries of RPCS3 and shadPS4: a game is named by its serial (RPCS3: nine
//! capital letters or digits, homebrew included; shadPS4: four capital letters and five digits),
//! and has patches only.

use std::path::Path;

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::intent::load;

fn load_one(target: &str, text: &str) -> Result<(), Vec<String>> {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join(format!("emulators/{target}.toml"));
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("dirs");
    std::fs::write(path, text).expect("write");
    load(
        dir.path(),
        &AdapterRegistry::new(Path::new("/path/to/home")),
    )
    .map(|_| ())
    .map_err(|problems| problems.iter().map(ToString::to_string).collect())
}

#[test]
fn a_serial_is_nine_capitals_or_digits_for_rpcs3_and_four_letters_and_five_digits_for_shadps4() {
    for (target, serial) in [
        ("rpcs3", "BLES00001"),
        ("rpcs3", "NPUA80706"),
        ("rpcs3", "NP0APOLLO"),
        ("shadps4", "CUSA00207"),
    ] {
        load_one(target, &format!("[game.{serial}]\nenable = [\"x\"]\n")).expect(serial);
    }
}

#[test]
fn any_other_id_is_refused_naming_the_id_and_the_form_expected() {
    let common = [
        "BLES0001",
        "BLES000001",
        "BLE00001",
        "bles00001",
        "BLES-00001",
    ];
    let cases = [
        (
            "rpcs3",
            "BLES00001",
            "nine capital letters or digits",
            &[][..],
        ),
        (
            "shadps4",
            "CUSA00207",
            "four capital letters and five digits",
            &["BLESS0001", "BLES0000A", "NP0APOLLO"][..],
        ),
    ];
    for (target, example, form, own) in cases {
        for id in common.iter().chain(own) {
            let found =
                load_one(target, &format!("[game.\"{id}\"]\nenable = [\"x\"]\n")).expect_err(id);
            assert_eq!(found.len(), 1, "{target} {id}: {found:?}");
            assert!(found[0].contains(&format!("`{id}`")), "{found:?}");
            assert!(
                found[0].contains(form) && found[0].contains(example),
                "{found:?}"
            );
        }
    }
}

#[test]
fn a_per_game_native_key_is_refused_for_both_targets() {
    for target in ["rpcs3", "shadps4"] {
        let found = load_one(
            target,
            "[paths]\n\"config.yml\" = { path = \"~/config.yml\", format = \"yaml\" }\n[game.BLES00001.\"config.yml\".Core]\nx = 1\n",
        )
        .expect_err(target);
        assert!(
            found.iter().any(|line| line.contains("patches")),
            "{target}: {found:?}"
        );
    }
}

#[test]
fn an_intent_that_declares_the_files_and_the_process_as_before_still_loads() {
    load_one(
        "rpcs3",
        "[paths]\n\"config.yml\" = { path = \"~/.config/rpcs3/config.yml\", format = \"yaml\" }\n[process]\nname = \"rpcs3\"\n[\"config.yml\".Core]\n\"PPU Threads\" = 4\n",
    )
    .expect("rpcs3");
    load_one(
        "shadps4",
        "content_dir = \"~/patches\"\n[paths]\n\"config.toml\" = { path = \"~/.local/share/shadPS4/config.toml\", format = \"toml\" }\n",
    )
    .expect("shadps4");
}

#[test]
fn an_update_channel_is_refused_for_both_targets_since_neither_is_probed() {
    for target in ["rpcs3", "shadps4"] {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::create_dir_all(dir.path().join("emulators")).expect("dirs");
        std::fs::write(dir.path().join(format!("emulators/{target}.toml")), "").expect("write");
        std::fs::write(
            dir.path().join("emukeep.toml"),
            format!("[update.{target}]\nchannel = \"stable\"\n"),
        )
        .expect("write");

        let problems: Vec<String> = load(
            dir.path(),
            &AdapterRegistry::new(Path::new("/path/to/home")),
        )
        .map(|_| ())
        .expect_err("refused")
        .iter()
        .map(ToString::to_string)
        .collect();

        assert!(
            problems
                .iter()
                .any(|problem| problem.contains(&format!("`{target}` has no update channel"))),
            "{problems:?}"
        );
    }
}
