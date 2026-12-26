//! What an apply would write, told without writing it: the settings files that change, the content
//! files placed, and the folders placed whole, which `update` backs up before a promotion.

mod support;

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::apply::{self, Writes};
use emukeep_core::doctor::{Feature, Gate, Targets};
use support::apply::{NoLayouts, machine, registry, rpcs3_with};
use support::doctor::{Fixture, snapshot};

fn writes(fixture: &Fixture, source: &AdapterRegistry, name: &str) -> Writes {
    let report = fixture.examine_with(source);
    let Gate::Go { intent, .. } = report.gate(Feature::Apply, Targets::Each) else {
        panic!("the intent does not load: {:?}", report.intent());
    };
    apply::writes(intent, source, &NoLayouts, None, name).expect("staged")
}

#[test]
fn the_settings_file_and_the_content_placed_are_told_and_nothing_is_written() {
    let fixture = Fixture::new();
    fixture.intent_file(
        "emulators/rpcs3.toml",
        &format!(
            "content_dir = \"~/patches\"\nplace = [\"NPUA80706_patch.yml\"]\n{}",
            rpcs3_with("[\"config.yml\".Core]\n\"PPU Threads\" = 4\n")
        ),
    );
    fixture.intent_file("files/NPUA80706_patch.yml", "Version: 1.2\n");
    let source = AdapterRegistry::new(fixture.home.path());
    let before = snapshot(fixture.home.path());

    let writes = writes(&fixture, &source, "rpcs3");

    let home = fixture.home.path();
    assert_eq!(
        writes.files,
        [
            home.join(".config/rpcs3/config.yml"),
            home.join("patches/NPUA80706_patch.yml"),
        ],
        "{writes:?}"
    );
    assert!(writes.folders.is_empty());
    assert_eq!(snapshot(home), before, "telling writes nothing");
}

#[test]
fn a_folder_placed_whole_is_told_as_a_folder() {
    let fixture = machine("cemu-native", "cemu", "place = [\"Fresh\"]\n");
    fixture.intent_file("files/Fresh/rules.txt", "[Definition]\nversion = 7\n");
    let source = registry(&fixture);

    let writes = writes(&fixture, &source, "cemu");

    assert_eq!(
        writes.folders,
        [fixture
            .home
            .path()
            .join(".local/share/Cemu/graphicPacks/Fresh")],
        "{writes:?}"
    );
}
