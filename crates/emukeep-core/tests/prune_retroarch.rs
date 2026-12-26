//! `prune` on RetroArch: the `.cfg` overrides stack and are pruned key by key; the `.opt` and
//! `.rmp` files are read one at a time, so they go whole and only when equal to the next one.

mod support;

use emukeep_core::apply::Status;
use emukeep_core::apply::prune::{Report, Whole};
use support::apply::{machine, registry};
use support::doctor::Fixture;
use support::prune::{Kept, run, write};

const ROOT: &str = ".config/retroarch";

fn at(rel: &str) -> String {
    format!("{ROOT}/{rel}")
}

fn go(fixture: &Fixture, apply: bool) -> Report {
    let backups = Kept::in_dir(&fixture.home.path().join("backups"));
    run(fixture, &registry(fixture), &["retroarch"], apply, &backups)
}

fn redundant(report: &Report, game: &str) -> Vec<String> {
    report.targets[0]
        .files
        .iter()
        .filter(|file| file.game == game)
        .flat_map(|file| &file.redundant)
        .map(|r| r.key.key.clone())
        .collect()
}

fn whole_of<'a>(report: &'a Report, path: &str) -> Option<&'a Whole> {
    report.targets[0]
        .files
        .iter()
        .find(|file| file.path.ends_with(path))
        .and_then(|file| file.whole.as_ref())
}

fn set_main(fixture: &Fixture, extra: &str) {
    let main = fixture.home.read(&at("retroarch.cfg"));
    write(fixture, &at("retroarch.cfg"), &format!("{main}\n{extra}\n"));
}

#[test]
fn a_cfg_key_equal_to_the_value_below_it_is_redundant_and_one_that_differs_is_kept() {
    let fixture = machine("retroarch-native", "retroarch", "");
    set_main(
        &fixture,
        "video_smooth = \"true\"\nvideo_scale_integer = \"false\"",
    );
    // Flycast.cfg holds video_vsync = "false": the core's override of retroarch.cfg.
    write(
        &fixture,
        &at("config/Flycast/Game.cfg"),
        "video_vsync = \"false\"\nvideo_smooth = \"true\"\nvideo_scale_integer = \"true\"\nno_such = \"1\"\n",
    );

    let report = go(&fixture, false);

    assert_eq!(redundant(&report, "Game"), ["video_vsync", "video_smooth"]);
}

#[test]
fn a_cfg_key_is_kept_when_another_file_of_the_cores_folder_holds_it_with_another_value() {
    let fixture = machine("retroarch-native", "retroarch", "");
    set_main(&fixture, "video_smooth = \"true\"");
    // One of the two may be the content folder's file, which sits between the game's and main.
    write(
        &fixture,
        &at("config/Flycast/Game.cfg"),
        "video_smooth = \"true\"\n",
    );
    write(
        &fixture,
        &at("config/Flycast/Folder.cfg"),
        "video_smooth = \"false\"\n",
    );

    let report = go(&fixture, false);

    assert!(redundant(&report, "Game").is_empty());
}

#[test]
fn an_override_emptied_by_prune_is_deleted_and_the_rest_of_the_tree_is_untouched() {
    let fixture = machine("retroarch-native", "retroarch", "");
    set_main(&fixture, "video_smooth = \"true\"");
    write(
        &fixture,
        &at("config/Flycast/Game.cfg"),
        "video_smooth = \"true\"\r\n",
    );
    let core = fixture.home.read(&at("config/Flycast/Flycast.cfg"));

    go(&fixture, true);

    assert!(
        !fixture
            .home
            .path()
            .join(at("config/Flycast/Game.cfg"))
            .exists()
    );
    assert_eq!(fixture.home.read(&at("config/Flycast/Flycast.cfg")), core);
}

#[test]
fn a_cfg_keeps_its_untouched_lines_byte_for_byte() {
    let fixture = machine("retroarch-native", "retroarch", "");
    set_main(&fixture, "video_smooth = \"true\"");
    let text = "# mine\r\naspect_ratio_index = \"3\"\r\nvideo_smooth = \"true\"\r\nvideo_threaded = \"true\"\r\n";
    write(&fixture, &at("config/Flycast/Game.cfg"), text);

    go(&fixture, true);

    assert_eq!(
        fixture.home.read(&at("config/Flycast/Game.cfg")),
        "# mine\r\naspect_ratio_index = \"3\"\r\nvideo_threaded = \"true\"\r\n"
    );
}

#[test]
fn an_opt_that_differs_from_the_cores_in_one_key_is_left_whole() {
    let fixture = machine("retroarch-native", "retroarch", "");
    let before = fixture.home.read(&at("config/Flycast/Crazy Taxi.opt"));

    let report = go(&fixture, true);

    assert!(matches!(
        whole_of(&report, "Flycast/Crazy Taxi.opt"),
        Some(Whole::Kept(_))
    ));
    assert_eq!(
        fixture.home.read(&at("config/Flycast/Crazy Taxi.opt")),
        before
    );
    assert!(redundant(&report, "Crazy Taxi").is_empty());
}

#[test]
fn an_opt_equal_to_the_cores_goes_only_when_every_other_file_of_the_folder_equals_it_too() {
    let fixture = machine("retroarch-native", "retroarch", "");
    let core = fixture.home.read(&at("config/Flycast/Flycast.opt"));
    write(&fixture, &at("config/Flycast/Same.opt"), &core);
    // `Dreamcast Racing.opt` and `Crazy Taxi.opt` differ: one of them may be read first.
    go(&fixture, true);
    assert!(
        fixture
            .home
            .path()
            .join(at("config/Flycast/Same.opt"))
            .exists()
    );

    for other in ["Dreamcast Racing", "Crazy Taxi"] {
        std::fs::remove_file(
            fixture
                .home
                .path()
                .join(at(&format!("config/Flycast/{other}.opt"))),
        )
        .unwrap();
    }
    go(&fixture, true);
    assert!(
        !fixture
            .home
            .path()
            .join(at("config/Flycast/Same.opt"))
            .exists()
    );
    assert_eq!(fixture.home.read(&at("config/Flycast/Flycast.opt")), core);
}

#[test]
fn a_remap_equal_to_the_cores_goes_and_one_that_differs_by_a_key_stays() {
    let fixture = machine("retroarch-native", "retroarch", "");
    let core = fixture.home.read(&at("config/remaps/Flycast/Flycast.rmp"));
    write(&fixture, &at("config/remaps/Flycast/Same.rmp"), &core);
    write(
        &fixture,
        &at("config/remaps/Flycast/Other.rmp"),
        &core.replace("btn_b = \"0\"", "btn_b = \"2\""),
    );

    let report = go(&fixture, true);

    assert!(matches!(
        whole_of(&report, "Flycast/Other.rmp"),
        Some(Whole::Kept(_))
    ));
    assert!(
        fixture
            .home
            .path()
            .join(at("config/remaps/Flycast/Other.rmp"))
            .exists()
    );
    // Other differs, which may be the one read first, so Same stays too.
    assert!(
        fixture
            .home
            .path()
            .join(at("config/remaps/Flycast/Same.rmp"))
            .exists()
    );
}

#[test]
fn a_remap_equal_to_the_cores_is_deleted_when_it_is_alone() {
    let fixture = machine("retroarch-native", "retroarch", "");
    let core = fixture.home.read(&at("config/remaps/Flycast/Flycast.rmp"));
    write(&fixture, &at("config/remaps/Flycast/Same.rmp"), &core);

    go(&fixture, true);

    assert!(
        !fixture
            .home
            .path()
            .join(at("config/remaps/Flycast/Same.rmp"))
            .exists()
    );
}

#[test]
fn per_game_options_are_not_judged_when_retroarch_does_not_read_them() {
    let fixture = machine("retroarch-native", "retroarch", "");
    let main = fixture.home.read(&at("retroarch.cfg"));
    write(
        &fixture,
        &at("retroarch.cfg"),
        &main.replace(
            "game_specific_options = \"true\"",
            "game_specific_options = \"false\"",
        ),
    );
    let core = fixture.home.read(&at("config/Flycast/Flycast.opt"));
    for other in ["Dreamcast Racing", "Crazy Taxi"] {
        std::fs::remove_file(
            fixture
                .home
                .path()
                .join(at(&format!("config/Flycast/{other}.opt"))),
        )
        .unwrap();
    }
    write(&fixture, &at("config/Flycast/Same.opt"), &core);

    go(&fixture, true);

    assert!(
        fixture
            .home
            .path()
            .join(at("config/Flycast/Same.opt"))
            .exists()
    );
}

#[test]
fn a_file_the_intent_sets_a_key_in_is_pinned() {
    let fixture = machine(
        "retroarch-native",
        "retroarch",
        "[game.Game.\"Flycast.cfg\"]\nvideo_smooth = true\n",
    );
    set_main(&fixture, "video_smooth = \"true\"");
    write(
        &fixture,
        &at("config/Flycast/Game.cfg"),
        "video_smooth = \"true\"\n",
    );

    assert!(redundant(&go(&fixture, false), "Game").is_empty());
}

#[test]
fn a_remap_of_a_core_with_no_folder_in_the_config_folder_is_judged_too() {
    let fixture = machine("retroarch-native", "retroarch", "");
    let rmp = "input_player1_btn_a = \"1\"\n";
    write(
        &fixture,
        &at("config/remaps/OnlyRemaps/OnlyRemaps.rmp"),
        rmp,
    );
    write(&fixture, &at("config/remaps/OnlyRemaps/Same.rmp"), rmp);
    assert!(!fixture.home.path().join(at("config/OnlyRemaps")).exists());

    go(&fixture, true);

    assert!(
        !fixture
            .home
            .path()
            .join(at("config/remaps/OnlyRemaps/Same.rmp"))
            .exists()
    );
    assert!(
        fixture
            .home
            .path()
            .join(at("config/remaps/OnlyRemaps/OnlyRemaps.rmp"))
            .exists()
    );
}

#[test]
fn a_retroarch_cfg_that_cannot_be_read_refuses_the_target_rather_than_skipping_it() {
    let fixture = machine("retroarch-native", "retroarch", "");
    let cfg = fixture.home.path().join(at("retroarch.cfg"));
    std::fs::remove_file(&cfg).unwrap();
    // A folder in its place cannot be read as a file, unlike one that is not there.
    std::fs::create_dir(&cfg).unwrap();

    let report = go(&fixture, false);
    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
}
