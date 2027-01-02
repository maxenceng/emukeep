mod support;

use emukeep_core::apply::prune::Report;
use support::apply::{machine, registry};
use support::doctor::Fixture;
use support::prune::{Kept, run, write};

const EDEN: &str = ".config/eden/custom/01007300020FA000.ini";
const AZAHAR_GLOBAL: &str = ".config/azahar-emu/qt-config.ini";

fn dry(fixture: &Fixture, target: &str) -> Report {
    let backups = Kept::in_dir(&fixture.home.path().join("backups"));
    run(fixture, &registry(fixture), &[target], false, &backups)
}

fn redundant(report: &Report) -> Vec<String> {
    report.targets[0]
        .files
        .iter()
        .flat_map(|file| &file.redundant)
        .map(|r| r.key.key.clone())
        .collect()
}

#[test]
fn an_override_equal_to_the_global_value_is_redundant_and_its_removal_follows_the_global_value() {
    let fixture = machine("eden-native", "eden", "");

    let report = dry(&fixture, "eden");
    assert_eq!(redundant(&report), ["resolution_setup"]);

    let backups = Kept::in_dir(&fixture.home.path().join("backups"));
    run(&fixture, &registry(&fixture), &["eden"], true, &backups);
    assert!(!fixture.home.path().join(EDEN).exists());
}

#[test]
fn an_override_is_kept_when_the_global_value_differs_or_stands_for_the_emulators_default() {
    let fixture = machine("eden-native", "eden", "");
    write(
        &fixture,
        EDEN,
        "[Renderer]\nresolution_setup\\use_global=false\nresolution_setup\\default=false\nresolution_setup=3\n\
         gpu_accuracy\\use_global=false\ngpu_accuracy\\default=false\ngpu_accuracy=1\n",
    );
    assert_eq!(redundant(&dry(&fixture, "eden")), Vec::<String>::new());
}

#[test]
fn a_setting_that_follows_the_global_one_is_no_override() {
    let fixture = machine("eden-native", "eden", "");
    write(
        &fixture,
        EDEN,
        "[Renderer]\nuse_vsync\\use_global=true\nuse_vsync\\default=false\nuse_vsync=2\n",
    );

    let report = dry(&fixture, "eden");

    assert!(redundant(&report).is_empty());
    assert!(report.targets[0].files.is_empty());
}

#[test]
fn removing_one_override_keeps_the_others_and_every_other_byte() {
    let fixture = machine("eden-native", "eden", "");
    let text = "[Renderer]\r\nresolution_setup\\use_global=false\r\nresolution_setup\\default=false\r\nresolution_setup=6\r\n\
                use_vsync\\use_global=false\r\nuse_vsync\\default=false\r\nuse_vsync=0\r\n";
    write(&fixture, EDEN, text);
    let backups = Kept::in_dir(&fixture.home.path().join("backups"));

    run(&fixture, &registry(&fixture), &["eden"], true, &backups);

    assert_eq!(
        fixture.home.read(EDEN),
        "[Renderer]\r\nresolution_setup\\use_global=true\r\n\
         use_vsync\\use_global=false\r\nuse_vsync\\default=false\r\nuse_vsync=0\r\n"
    );
}

#[test]
fn a_key_the_intent_sets_for_the_game_is_pinned() {
    let fixture = machine(
        "eden-native",
        "eden",
        "[game.01007300020FA000.\"custom.ini\".Renderer]\nresolution_setup = 6\n",
    );

    assert!(redundant(&dry(&fixture, "eden")).is_empty());
}

#[test]
fn azahar_compares_each_override_with_the_global_config() {
    let fixture = machine("azahar-native", "azahar", "");
    assert!(redundant(&dry(&fixture, "azahar")).is_empty());

    write(
        &fixture,
        AZAHAR_GLOBAL,
        &fixture.home.read(AZAHAR_GLOBAL).replace(
            "\\0\\0\\0\\x84\\0\\0\\0\\0\\0\\0\\0\\x6)",
            "\\0\\0\\0\\x84\\0\\0\\0\\0\\0\\0\\0\\x4)",
        ),
    );
    assert_eq!(redundant(&dry(&fixture, "azahar")), ["resolution_factor"]);
}

const PLAYERS: &str = "[Controls]\n\
player_0_profile_name\\use_global=false\n\
player_0_profile_name\\default=false\n\
player_0_profile_name=emukeep-switch-01007300020FA000\n\
player_0_button_a\\use_global=false\n\
player_0_button_a\\default=false\n\
player_0_button_a=1\n\
player_1_connected\\use_global=false\n\
player_1_connected\\default=false\n\
player_1_connected=true\n\
player_10_type\\use_global=false\n\
player_10_type\\default=false\n\
player_10_type=0\n";

#[test]
fn a_player_key_of_an_eden_game_is_never_listed_or_removed_even_with_a_use_global_line() {
    let fixture = machine("eden-native", "eden", "");
    write(
        &fixture,
        ".config/eden/qt-config.ini",
        "[Controls]\nplayer_0_profile_name=emukeep-switch-01007300020FA000\n\
         player_0_button_a=1\nplayer_1_connected=true\nplayer_10_type=0\n\
         [Renderer]\nresolution_setup=3\n",
    );
    write(
        &fixture,
        EDEN,
        &format!(
            "{PLAYERS}[Renderer]\nresolution_setup\\use_global=false\n\
             resolution_setup\\default=false\nresolution_setup=3\n"
        ),
    );

    assert_eq!(redundant(&dry(&fixture, "eden")), ["resolution_setup"]);

    let backups = Kept::in_dir(&fixture.home.path().join("backups"));
    run(&fixture, &registry(&fixture), &["eden"], true, &backups);
    assert!(fixture.home.read(EDEN).starts_with(PLAYERS));
}
