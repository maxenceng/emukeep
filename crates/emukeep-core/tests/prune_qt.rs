//! `prune` on Eden and Azahar: a game's `custom/<TITLEID>.ini` follows the global `qt-config.ini`
//! for every setting whose `use_global` is on, and holds its own value for the others.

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
    // The fixture's game holds resolution_setup = 6 over a global 6.
    let fixture = machine("eden-native", "eden", "");

    let report = dry(&fixture, "eden");
    assert_eq!(redundant(&report), ["resolution_setup"]);

    let backups = Kept::in_dir(&fixture.home.path().join("backups"));
    run(&fixture, &registry(&fixture), &["eden"], true, &backups);
    // Nothing is left that the game overrides, so the file goes.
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
    // gpu_accuracy is 1 globally too, but the global line is marked `\default=true`: it stands for
    // Eden's own default, which is not known to be 1.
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

    // The setting follows the global one again; the other override and the line endings stay.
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
    // The fixture's game holds resolution_factor 4 over a global 6.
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
