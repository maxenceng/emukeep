mod support;

use emukeep_core::apply::{self, Status};
use emukeep_core::doctor::{Feature, Gate, Targets};
use support::apply::{Flags, registry};
use support::doctor::Fixture;
use support::eden::{GAME, GAME_LAYOUT, eden, pads_of, write};
use support::hooks::{Drifting, Hooking};
use support::layouts::{Pads, run, run_with};

const SECOND: &str = ".config/eden/custom/01008000000AB000.ini";

fn told(fixture: &Fixture, pads: &Pads) -> apply::Writes {
    let source = registry(fixture);
    let report = fixture.examine_with(&source);
    let Gate::Go { intent, .. } = report.gate(Feature::Apply, Targets::Each) else {
        panic!("the intent does not load: {:?}", report.intent());
    };
    apply::writes(intent, &source, pads, None, "eden").expect("staged")
}

#[test]
fn the_games_file_is_told_to_be_written_for_the_layout_and_for_its_removal() {
    let fixture = eden(GAME_LAYOUT);
    let game = fixture.home.path().join(GAME);

    assert!(told(&fixture, &pads_of(2)).files.contains(&game));

    run(&fixture, &pads_of(2), Flags::default());
    fixture.intent_file("emukeep.toml", "");

    assert_eq!(told(&fixture, &pads_of(2)).files, [game]);
}

#[test]
fn a_removal_that_does_not_read_back_as_staged_puts_the_game_back() {
    let fixture = eden(GAME_LAYOUT);
    run(&fixture, &pads_of(1), Flags::default());
    let before = fixture.home.read(GAME);
    fixture.intent_file("emukeep.toml", "");
    let source = Hooking::new(registry(&fixture), |name, open| {
        if name == "01007300020FA000.ini" {
            Drifting::of(open)
        } else {
            open
        }
    });

    let report = run_with(&fixture, &source, &pads_of(1), Flags::default());

    assert_eq!(report.targets[0].status, Status::Failed, "{report:?}");
    assert_eq!(fixture.home.read(GAME), before);
}

#[test]
fn a_removal_that_cannot_be_saved_puts_the_games_saved_before_it_back() {
    let fixture = eden(GAME_LAYOUT);
    run(&fixture, &pads_of(1), Flags::default());
    let first = fixture.home.read(GAME);
    let locked = fixture.home.path().join("locked");
    write(
        &fixture,
        "locked/game.ini",
        "[Controls]\nplayer_0_profile_name=emukeep-switch-01008000000AB000\n",
    );
    std::os::unix::fs::symlink(locked.join("game.ini"), fixture.home.path().join(SECOND))
        .expect("link");
    emukeep_testkit::close_folder(&locked);
    fixture.intent_file("emukeep.toml", "");

    let report = run(&fixture, &pads_of(1), Flags::default());

    emukeep_testkit::reopen_folder(&locked);
    assert_eq!(report.targets[0].status, Status::Failed, "{report:?}");
    assert_eq!(fixture.home.read(GAME), first);
}
