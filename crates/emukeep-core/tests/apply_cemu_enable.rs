//! `apply` turning Cemu's graphic packs on in `settings.xml`: the entry added or edited in place,
//! the presets named and no others, and what is refused before anything is written.

mod support;

use emukeep_core::apply::{Change, Status};
use support::apply::{Flags, machine, registry, run};
use support::doctor::{Fixture, snapshot};

const CONFIG: &str = ".config/Cemu/settings.xml";
const PACKS: &str = ".local/share/Cemu/graphicPacks";

fn cemu(toml: &str) -> Fixture {
    machine("cemu-native", "cemu", toml)
}

fn applied(fixture: &Fixture) -> emukeep_core::apply::Report {
    run(fixture, &registry(fixture), &[], Flags::default())
}

fn refused(toml: &str) -> String {
    let fixture = cemu(toml);
    let before = snapshot(fixture.home.path());

    let report = applied(&fixture);

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    assert_eq!(
        snapshot(fixture.home.path()),
        before,
        "nothing is written when it is refused"
    );
    report.targets[0].reason.clone().expect("a reason")
}

#[test]
fn a_pack_with_no_entry_gets_one_and_the_second_run_changes_nothing() {
    let fixture = cemu("enable = [\"Own\"]\n");
    let before = fixture.home.read(CONFIG);

    let report = applied(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        fixture.home.read(CONFIG),
        before.replace(
            "        <Entry filename=\"graphicPacks/downloadedGraphicPacks/Gamma/rules.txt\"/>\n",
            "        <Entry filename=\"graphicPacks/downloadedGraphicPacks/Gamma/rules.txt\"/>\n        <Entry filename=\"graphicPacks/Own/rules.txt\"/>\n"
        )
    );
    assert!(
        report.targets[0]
            .changes
            .contains(&Change::EnabledGlobally {
                name: "Own".to_owned()
            })
    );
    let again = applied(&fixture);
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn a_named_preset_is_edited_in_place_and_the_others_and_the_other_packs_are_left() {
    let fixture = cemu(
        "enable = [{ name = \"Alpha\", presets = { Resolution = \"1920x1080 (Full HD)\" } }]\n",
    );
    let before = fixture.home.read(CONFIG);

    let report = applied(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        fixture.home.read(CONFIG),
        before.replace(
            "<preset>1280x720</preset>",
            "<preset>1920x1080 (Full HD)</preset>"
        )
    );
}

#[test]
fn a_category_the_entry_lacks_is_added_and_the_uncategorised_presets_have_no_category_element() {
    let fixture = cemu(
        "enable = [{ name = \"Alpha\", presets = { \"Aspect Ratio\" = \"21:9\" } }, { name = \"Beta\", presets = { \"\" = \"Fancy\" } }]\n",
    );
    let before = fixture.home.read(CONFIG);

    applied(&fixture);

    let text = fixture.home.read(CONFIG);
    assert_eq!(
        text,
        before
            .replace("<preset>16:9 (Default)</preset>", "<preset>21:9</preset>")
            .replace(
                "<Entry filename=\"graphicPacks/downloadedGraphicPacks/Beta/rules.txt\" disabled=\"true\"/>",
                "<Entry filename=\"graphicPacks/downloadedGraphicPacks/Beta/rules.txt\">\n            <Preset>\n                <preset>Fancy</preset>\n            </Preset>\n        </Entry>"
            ),
        "{text}"
    );
}

#[test]
fn a_disabled_entry_is_enabled_again_and_nothing_else_changes() {
    let fixture = cemu("enable = [\"Beta\"]\n");
    let before = fixture.home.read(CONFIG);

    applied(&fixture);

    assert_eq!(
        fixture.home.read(CONFIG),
        before.replace(" disabled=\"true\"", "")
    );
}

#[test]
fn enabling_what_is_already_so_leaves_the_file_byte_identical() {
    let fixture = cemu(
        "enable = [\"Gamma\", { name = \"Alpha\", presets = { \"Aspect Ratio\" = \"16:9 (Default)\" } }]\n",
    );
    let before = fixture.home.read(CONFIG);

    let report = applied(&fixture);

    assert_eq!(report.targets[0].status, Status::Unchanged, "{report:?}");
    assert_eq!(fixture.home.read(CONFIG), before);
}

#[test]
fn a_preset_with_a_condition_is_written_and_apply_warns_it_was_not_checked() {
    let fixture = cemu(
        "enable = [{ name = \"Alpha\", presets = { Resolution = \"1920x1080 (Full HD)\" } }]\n",
    );

    let report = applied(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        report.targets[0].warnings,
        [
            "the preset `1920x1080 (Full HD)` of `Alpha` depends on other presets and was not checked"
        ]
    );
    assert!(
        fixture
            .home
            .read(CONFIG)
            .contains("<preset>1920x1080 (Full HD)</preset>")
    );
}

#[test]
fn a_pack_found_nowhere_is_refused_naming_it() {
    let reason = refused("enable = [\"Nowhere\"]\n");
    assert!(reason.contains("Nowhere"), "{reason}");
}

#[test]
fn a_category_the_pack_lacks_and_a_preset_not_in_its_category_are_each_refused_naming_the_pack() {
    let category = refused("enable = [{ name = \"Alpha\", presets = { Shadows = \"High\" } }]\n");
    assert!(
        category.contains("Alpha") && category.contains("Shadows"),
        "{category}"
    );
    let preset =
        refused("enable = [{ name = \"Alpha\", presets = { Resolution = \"7680x4320\" } }]\n");
    assert!(
        preset.contains("Alpha") && preset.contains("7680x4320"),
        "{preset}"
    );
    // A preset of another category is not one of this one.
    let other = refused("enable = [{ name = \"Alpha\", presets = { Resolution = \"21:9\" } }]\n");
    assert!(other.contains("Alpha") && other.contains("21:9"), "{other}");
}

#[test]
fn a_name_found_in_both_folders_is_refused_naming_both() {
    let fixture = cemu("enable = [\"Alpha\"]\n");
    fixture
        .home
        .path()
        .join(PACKS)
        .join("Alpha")
        .pipe_create("[Definition]\nversion = 7\n");
    let before = snapshot(fixture.home.path());

    let report = applied(&fixture);

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    let reason = report.targets[0].reason.as_deref().unwrap();
    assert!(
        reason.contains("graphicPacks/Alpha")
            && reason.contains("graphicPacks/downloadedGraphicPacks/Alpha"),
        "{reason}"
    );
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn the_same_pack_enabled_twice_with_different_presets_is_refused() {
    let reason = refused(
        "enable = [{ name = \"Alpha\", presets = { \"Aspect Ratio\" = \"21:9\" } }, { name = \"Alpha\", presets = { \"Aspect Ratio\" = \"16:9 (Default)\" } }]\n",
    );
    assert!(
        reason.contains("Alpha") && reason.contains("Aspect Ratio"),
        "{reason}"
    );
}

#[test]
fn a_third_enable_is_judged_against_every_earlier_one_of_the_pack() {
    let reason = refused(
        "enable = [{ name = \"Alpha\", presets = { \"Aspect Ratio\" = \"21:9\" } }, { name = \"Alpha\", presets = { Resolution = \"1280x720 (HD)\" } }, { name = \"Alpha\", presets = { Resolution = \"1920x1080 (Full HD)\" } }]\n",
    );
    assert!(
        reason.contains("Alpha") && reason.contains("enabled twice"),
        "{reason}"
    );
}

#[test]
fn another_spelling_of_the_name_is_the_same_pack() {
    for other in ["downloadedGraphicPacks/Alpha", "./Alpha", "Alpha/"] {
        let reason = refused(&format!(
            "enable = [{{ name = \"Alpha\", presets = {{ \"Aspect Ratio\" = \"21:9\" }} }}, {{ name = \"{other}\", presets = {{ \"Aspect Ratio\" = \"16:9 (Default)\" }} }}]\n",
        ));
        assert!(reason.contains("enabled twice"), "{other}: {reason}");
    }
}

#[test]
fn the_same_pack_enabled_twice_with_other_categories_gets_both() {
    let fixture = cemu(
        "enable = [{ name = \"Alpha\", presets = { \"Aspect Ratio\" = \"21:9\" } }, { name = \"Alpha\", presets = { Resolution = \"1280x720 (HD)\" } }]\n",
    );

    applied(&fixture);

    let text = fixture.home.read(CONFIG);
    assert!(text.contains("<preset>21:9</preset>"), "{text}");
    assert!(text.contains("<preset>1280x720 (HD)</preset>"), "{text}");
}

#[test]
fn a_pack_placed_by_the_same_run_can_be_enabled_with_its_presets() {
    let fixture = cemu(
        "place = [\"Fresh\"]\nenable = [{ name = \"Fresh\", presets = { Mode = \"Fast\" } }]\n",
    );
    fixture.intent_file(
        "files/Fresh/rules.txt",
        "[Definition]\nversion = 7\n\n[Preset]\nname = Fast\ncategory = Mode\n",
    );

    let report = applied(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(
        fixture
            .home
            .path()
            .join(PACKS)
            .join("Fresh/rules.txt")
            .is_file()
    );
    assert!(
        fixture
            .home
            .read(CONFIG)
            .contains("<Entry filename=\"graphicPacks/Fresh/rules.txt\">")
    );
    let again = applied(&fixture);
    assert_eq!(again.targets[0].status, Status::Unchanged, "{again:?}");
}

#[test]
fn a_settings_file_that_is_not_there_refuses_enabling_and_creates_nothing() {
    let fixture = machine("cemu-never-run", "cemu", "enable = [\"Own\"]\n");
    fixture
        .home
        .path()
        .join(PACKS)
        .join("Own")
        .pipe_create("[Definition]\nversion = 7\n");
    let before = snapshot(fixture.home.path());

    let report = run(
        &fixture,
        &emukeep_core::adapters::AdapterRegistry::new(fixture.home.path()),
        &[],
        Flags::default(),
    );

    assert_ne!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(
        report.targets[0]
            .reason
            .as_deref()
            .unwrap_or_default()
            .contains("settings.xml"),
        "{report:?}"
    );
    assert_eq!(snapshot(fixture.home.path()), before);
}

#[test]
fn a_preset_without_a_condition_has_no_warning() {
    let fixture =
        cemu("enable = [{ name = \"Alpha\", presets = { \"Aspect Ratio\" = \"21:9\" } }]\n");

    let report = applied(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert!(report.targets[0].warnings.is_empty(), "{report:?}");
}

#[test]
fn a_config_with_no_pack_list_gets_one() {
    let fixture = cemu("enable = [\"Own\"]\n");
    let config = fixture.home.path().join(CONFIG);
    std::fs::write(&config, "<content>\n    <logflag>0</logflag>\n</content>\n").unwrap();

    let report = applied(&fixture);

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        fixture.home.read(CONFIG),
        "<content>\n    <logflag>0</logflag>\n    <GraphicPack>\n        <Entry filename=\"graphicPacks/Own/rules.txt\"/>\n    </GraphicPack>\n</content>\n"
    );
    assert_eq!(applied(&fixture).targets[0].status, Status::Unchanged);
}

#[test]
fn a_name_that_leaves_the_packs_folder_is_refused() {
    for name in ["../Own", "/Own", "Own/../Own", "."] {
        let reason = refused(&format!("enable = [\"{name}\"]\n"));
        assert!(
            reason.contains("not the name of a graphic pack"),
            "{reason}"
        );
    }
}

#[test]
fn an_entry_in_the_form_older_builds_wrote_is_refused_and_not_doubled() {
    let fixture = cemu("enable = [\"Own\"]\n");
    let config = fixture.home.path().join(CONFIG);
    let text = "<content>\n    <GraphicPack>\n        <Entry>\n            <filename>graphicPacks/Own/rules.txt</filename>\n        </Entry>\n    </GraphicPack>\n</content>\n";
    std::fs::write(&config, text).unwrap();

    let report = applied(&fixture);

    assert_eq!(report.targets[0].status, Status::Refused, "{report:?}");
    assert_eq!(fixture.home.read(CONFIG), text);
}

trait CreateRules {
    fn pipe_create(&self, text: &str);
}

impl CreateRules for std::path::PathBuf {
    fn pipe_create(&self, text: &str) {
        std::fs::create_dir_all(self).expect("create the pack");
        std::fs::write(self.join("rules.txt"), text).expect("write rules.txt");
    }
}
