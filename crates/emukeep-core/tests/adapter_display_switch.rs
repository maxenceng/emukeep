//! What Eden and Ryubing write for a display profile: the multiplier from the Switch's base
//! height, which follows the docked flag (1080 docked, 720 handheld), the aspect, and the docked
//! flag itself.

mod support;

use std::fs;

use emukeep_core::adapters::display::ProfileEntries;
use emukeep_core::adapters::{Adapter, EdenAdapter, Install};
use emukeep_core::display::Reading;
use emukeep_core::intent::{Aspect, Device, Value};
use support::display::{Wanted, install_of, int, native_host, text, written};
use support::homes::Home;
use support::ryubing::{build, plain};

const QT: &str = "qt-config.ini";

/// Eden 0.2.1's fixture home, or the version given.
fn eden(wanted: &Wanted, version: Option<&str>) -> ProfileEntries {
    let home = Home::from_fixture("eden-native");
    if let Some(version) = version {
        fs::write(
            home.path()
                .join("usr/share/metainfo/dev.eden_emu.eden.metainfo.xml"),
            format!("<releases><release version=\"{version}\"/></releases>"),
        )
        .expect("write the metainfo");
    }
    let adapter = EdenAdapter::new("eden", native_host(home.path()));
    adapter
        .display_entries(&install_of(&adapter), &wanted.matched())
        .expect("Eden stages the profile")
}

fn ryubing(wanted: &Wanted, version: &str) -> ProfileEntries {
    let home = Home::from_fixture("ryubing-tarball");
    build(&home, version);
    let adapter = plain(&home);
    let install: Install = install_of(&adapter);
    adapter
        .display_entries(&install, &wanted.matched())
        .expect("Ryubing stages the profile")
}

fn docked_flag(value: i64) -> (String, String, String, Value) {
    int(QT, "System", "use_docked_mode", value)
}

#[test]
fn docked_at_1440p_is_twice_the_1080_lines_named_for_the_installs_version() {
    let found = eden(
        &Wanted::nothing()
            .height(1440)
            .docked(true)
            .aspect(Aspect::Native),
        None,
    );

    assert_eq!(
        written(&found),
        [
            text(QT, "Renderer", "resolution_setup", "2x"),
            text(QT, "Renderer", "aspect_ratio", "16_9"),
            docked_flag(1),
        ]
    );
}

#[test]
fn handheld_counts_from_720_lines_and_the_boundary_is_exact() {
    let handheld = |height| {
        written(&eden(&Wanted::nothing().height(height).docked(false), None))
            .into_iter()
            .next()
            .expect("a resolution")
    };

    // 2 x 720 reaches 1440 exactly; one line more takes 3x.
    assert_eq!(
        handheld(1440),
        text(QT, "Renderer", "resolution_setup", "2x")
    );
    assert_eq!(
        handheld(1441),
        text(QT, "Renderer", "resolution_setup", "3x")
    );
}

#[test]
fn docked_unset_is_on_unless_the_device_is_the_deck_in_handheld_mode() {
    let flag = |wanted: &Wanted| written(&eden(wanted, None)).pop().expect("the docked flag");
    let deck = |device| Wanted::nothing().device(device);

    assert_eq!(flag(&deck(Device::Desktop)), docked_flag(1));
    assert_eq!(flag(&deck(Device::DeckDocked)), docked_flag(1));
    assert_eq!(flag(&deck(Device::DeckHandheld)), docked_flag(0));
    // What the profile says wins over the device.
    assert_eq!(
        flag(&deck(Device::DeckHandheld).docked(true)),
        docked_flag(1)
    );
}

#[test]
fn an_unknown_device_leaves_the_docked_flag_alone_warns_and_counts_from_1080() {
    let unknown = Wanted {
        device: Reading::Unknown("no gamescope".to_owned()),
        ..Wanted::nothing()
    };

    let found = eden(&unknown.clone().height(1440), None);

    assert_eq!(
        written(&found),
        [text(QT, "Renderer", "resolution_setup", "2x")],
        "the resolution only, no docked flag"
    );
    let warning = found.warnings.join("\n");
    assert!(
        warning.contains("use_docked_mode") && warning.contains("no gamescope"),
        "{warning}"
    );
    let tall = eden(&unknown.clone().height(2160), None);
    assert_eq!(
        written(&tall)[0],
        text(QT, "Renderer", "resolution_setup", "2x"),
        "2160 from 1080 lines is 2x, from 720 it would be 3x"
    );
    // A profile that says still writes it.
    assert_eq!(
        written(&eden(&unknown.docked(false), None)).pop(),
        Some(docked_flag(0))
    );
}

#[test]
fn eden_caps_the_multiplier_at_the_8x_its_version_names() {
    let found = eden(&Wanted::nothing().height(720 * 9).docked(false), None);

    assert_eq!(
        written(&found)[0],
        text(QT, "Renderer", "resolution_setup", "8x")
    );
    assert!(found.warnings[0].contains("9x") && found.warnings[0].contains("8x"));
}

#[test]
fn a_version_past_the_enums_checked_has_no_resolution_written_and_says_so() {
    let found = eden(
        &Wanted::nothing().height(1440).docked(true),
        Some("0.2.2-rc0"),
    );

    // The flag is a number, so it still is.
    assert_eq!(written(&found), [docked_flag(1)]);
    assert!(found.warnings[0].contains("eden") && found.warnings[0].contains("0.2.2-rc0"));
}

#[test]
fn ryubing_writes_its_own_keys_and_follows_the_docked_flag_for_the_base() {
    let found = ryubing(
        &Wanted::nothing()
            .height(1440)
            .docked(false)
            .aspect(Aspect::Display),
        "1.4.0+a2b8127",
    );

    assert_eq!(
        written(&found),
        [
            int("Config.json", "", "res_scale", 2),
            text("Config.json", "", "aspect_ratio", "Stretched"),
            (
                "Config.json".to_owned(),
                String::new(),
                "docked_mode".to_owned(),
                Value::Boolean(false)
            ),
        ]
    );

    let native = ryubing(
        &Wanted::nothing().height(1440).aspect(Aspect::Native),
        "1.4.0+a2b8127",
    );
    assert_eq!(
        written(&native)[1],
        text("Config.json", "", "aspect_ratio", "Fixed16x9")
    );
}

#[test]
fn ryubing_offers_four_times_at_most() {
    let found = ryubing(
        &Wanted::nothing().height(720 * 5).docked(false),
        "1.4.0+a2b8127",
    );

    assert_eq!(written(&found)[0], int("Config.json", "", "res_scale", 4));
    assert!(found.warnings[0].contains("5x") && found.warnings[0].contains("4x"));
}
