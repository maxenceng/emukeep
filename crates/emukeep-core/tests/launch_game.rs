//! Telling which game a launch starts, and what its entries add to the emulator's own.

use std::collections::BTreeMap;
use std::path::Path;

use emukeep_core::launch::{
    Entries, GameEntries, GameMatch, Invocation, StartCommand, glob_matches, invocation, match_game,
};

const HOME: &str = "/path/to/home";

#[test]
fn a_star_stays_inside_one_folder_and_two_stars_do_not() {
    let home = Path::new(HOME);

    assert!(glob_matches(
        "/roms/gc/Melee*.rvz",
        "/roms/gc/Melee (USA).rvz",
        home
    ));
    assert!(!glob_matches("/roms/*.rvz", "/roms/gc/Melee.rvz", home));
    assert!(glob_matches("/roms/**.rvz", "/roms/gc/Melee.rvz", home));
    assert!(glob_matches(
        "/roms/**/Melee.rvz",
        "/roms/gc/usa/Melee.rvz",
        home
    ));
}

#[test]
fn a_question_mark_is_one_character_and_never_a_slash() {
    let home = Path::new(HOME);

    assert!(glob_matches("/roms/disc?.iso", "/roms/disc1.iso", home));
    assert!(!glob_matches("/roms/disc?.iso", "/roms/disc12.iso", home));
    assert!(!glob_matches("/roms?disc.iso", "/roms/disc.iso", home));
}

#[test]
fn a_tilde_is_the_home_and_the_whole_path_must_match() {
    let home = Path::new(HOME);

    assert!(glob_matches(
        "~/ROMs/*.nsp",
        "/path/to/home/ROMs/a.nsp",
        home
    ));
    assert!(!glob_matches("/roms/*.nsp", "/roms/a.nsp.bak", home));
    assert!(!glob_matches("/roms/*.nsp", "/other/roms/a.nsp", home));
}

#[test]
fn glob_characters_have_no_meaning_beyond_stars_and_question_marks() {
    let home = Path::new(HOME);

    assert!(glob_matches("/roms/a[1].iso", "/roms/a[1].iso", home));
    assert!(!glob_matches("/roms/a[1].iso", "/roms/a1.iso", home));
}

fn game(id: &str, rom: Option<&str>, env: &str) -> GameEntries {
    GameEntries {
        id: id.to_owned(),
        rom: rom.map(str::to_owned),
        entries: Entries {
            env: BTreeMap::from([("WHO".to_owned(), env.to_owned())]),
            ..Entries::default()
        },
    }
}

fn who<'a>(matched: &'a GameMatch<'a>) -> Option<&'a str> {
    match matched {
        GameMatch::One(game) => Some(game.id.as_str()),
        _ => None,
    }
}

#[test]
fn a_native_id_matches_its_game_whatever_a_glob_says() {
    let games = [
        game("GALE01", Some("/roms/**"), "glob"),
        game("RSBE01", None, "native"),
    ];

    let matched = match_game(
        Some("RSBE01"),
        Some(Path::new("/roms/x.iso")),
        &games,
        Path::new(HOME),
    );

    assert_eq!(who(&matched), Some("RSBE01"));
}

#[test]
fn a_rom_path_glob_matches_when_no_id_could_be_read() {
    let games = [
        game("GALE01", Some("/roms/gc/Melee*.rvz"), "a"),
        game("RSBE01", Some("/roms/gc/Brawl*.rvz"), "b"),
    ];

    let matched = match_game(
        None,
        Some(Path::new("/roms/gc/Brawl.rvz")),
        &games,
        Path::new(HOME),
    );

    assert_eq!(who(&matched), Some("RSBE01"));
}

#[test]
fn a_native_id_with_no_entry_falls_back_to_the_globs() {
    let games = [game("GALE01", Some("/roms/gc/*.rvz"), "a")];

    let matched = match_game(
        Some("ZZZZ99"),
        Some(Path::new("/roms/gc/x.rvz")),
        &games,
        Path::new(HOME),
    );

    assert_eq!(who(&matched), Some("GALE01"));
}

#[test]
fn a_game_that_matches_nothing_gets_no_entries() {
    let games = [game("GALE01", Some("/roms/gc/*.rvz"), "a")];

    assert!(matches!(
        match_game(
            None,
            Some(Path::new("/elsewhere/x.rvz")),
            &games,
            Path::new(HOME)
        ),
        GameMatch::Nothing
    ));
    assert!(matches!(
        match_game(None, None, &games, Path::new(HOME)),
        GameMatch::Nothing
    ));
}

#[test]
fn a_rom_two_globs_match_is_ambiguous_and_names_both_games() {
    let games = [
        game("GALE01", Some("/roms/**"), "a"),
        game("RSBE01", Some("/roms/gc/*"), "b"),
    ];

    let matched = match_game(
        None,
        Some(Path::new("/roms/gc/x.rvz")),
        &games,
        Path::new(HOME),
    );

    let GameMatch::Ambiguous(ids) = matched else {
        panic!("{matched:?}");
    };
    assert_eq!(ids, ["GALE01", "RSBE01"]);
}

fn entries(env: &[(&str, &str)], args: &[&str], flatpak: &[(&str, &str)]) -> Entries {
    let map = |pairs: &[(&str, &str)]| {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    };
    Entries {
        env: map(env),
        args: args.iter().map(|a| (*a).to_owned()).collect(),
        flatpak_env: map(flatpak),
        before: None,
    }
}

fn argv(strings: &[&str]) -> Vec<String> {
    strings.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn an_appimage_gets_the_environment_and_its_extra_arguments_before_the_given_ones() {
    let emulator = entries(&[("A", "1"), ("B", "emulator")], &["--fullscreen"], &[]);
    let game = entries(&[("B", "game")], &["--no-gui"], &[]);
    let start = StartCommand::Program {
        program: "/apps/Cemu.AppImage".into(),
        args: Vec::new(),
    };

    let built = invocation(&start, &[&emulator, &game], &argv(&["-g", "/roms/x.wua"]));

    assert_eq!(
        built,
        Invocation {
            program: "/apps/Cemu.AppImage".into(),
            args: argv(&["--fullscreen", "--no-gui", "-g", "/roms/x.wua"]),
            env: vec![
                ("A".to_owned(), "1".to_owned()),
                ("B".to_owned(), "game".to_owned())
            ],
        }
    );
}

#[test]
fn a_program_that_names_its_own_arguments_keeps_them_first() {
    let start = StartCommand::Program {
        program: "rpcs3".into(),
        args: argv(&["--no-gui"]),
    };
    let emulator = entries(&[], &["--extra"], &[]);

    let built = invocation(&start, &[&emulator], &argv(&["game"]));

    assert_eq!(built.args, argv(&["--no-gui", "--extra", "game"]));
}

#[test]
fn a_flatpak_gets_flatpak_run_with_its_env_before_the_app_id() {
    let emulator = entries(&[("HOST", "1")], &["--extra"], &[("MANGOHUD", "1")]);
    let game = entries(
        &[],
        &[],
        &[("MANGOHUD", "2"), ("MANGOHUD_CONFIG", "fps_limit=48")],
    );
    let start = StartCommand::Flatpak {
        app_id: "dev.eden_emu.eden".to_owned(),
    };

    let built = invocation(&start, &[&emulator, &game], &argv(&["-g", "/roms/x.nsp"]));

    assert_eq!(built.program.as_os_str(), "flatpak");
    assert_eq!(
        built.args,
        argv(&[
            "run",
            "--env=MANGOHUD=2",
            "--env=MANGOHUD_CONFIG=fps_limit=48",
            "dev.eden_emu.eden",
            "--extra",
            "-g",
            "/roms/x.nsp",
        ])
    );
    assert_eq!(built.env, [("HOST".to_owned(), "1".to_owned())]);
}

#[test]
fn flatpak_env_is_left_out_of_an_install_that_is_not_a_flatpak() {
    let emulator = entries(&[], &[], &[("MANGOHUD", "1")]);
    let start = StartCommand::program("/apps/eden.AppImage");

    let built = invocation(&start, &[&emulator], &[]);

    assert!(built.env.is_empty());
    assert!(built.args.is_empty());
}
