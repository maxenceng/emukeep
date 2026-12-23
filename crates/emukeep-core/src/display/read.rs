//! Detecting the device, the active output and the GPU class.
//!
//! Under gamescope (`GAMESCOPE_WAYLAND_DISPLAY` is set, which is looked at before
//! `HYPRLAND_INSTANCE_SIGNATURE`, as that leaks into a gamescope nested in Hyprland) the size is
//! the RandR screen size of the emulator's `$DISPLAY`, and a Deck's handheld or docked state is
//! the root atom `GAMESCOPE_DISPLAY_IS_EXTERNAL`. Outside gamescope the output is the focused
//! monitor of Hyprland, else the X11 primary output's current mode, else the first connected
//! output, with a reason saying no primary was set.

use std::ffi::OsString;
use std::path::PathBuf;

use super::{Detection, Output, Reading, Sources, XOutputs, gpu};
use crate::intent::Device;

/// The variable gamescope sets for the clients it runs.
const GAMESCOPE: &str = "GAMESCOPE_WAYLAND_DISPLAY";

/// The variable Hyprland sets for the clients it runs, and the socket it names.
const HYPRLAND: &str = "HYPRLAND_INSTANCE_SIGNATURE";

/// What the machine is: its device, the active output and the GPU class.
pub fn detect(sources: &Sources<'_>) -> Detection {
    let set =
        |name: &str| -> Option<OsString> { (sources.env)(name).filter(|value| !value.is_empty()) };
    let text = |name: &str| set(name).map(|value| value.to_string_lossy().into_owned());
    let deck = sources.deck;
    let display = text("DISPLAY");
    let gpu = gpu::class(sources.sysfs);
    if set(GAMESCOPE).is_some() {
        let (output, device) = match display.as_deref() {
            Some(display) => (
                screen(sources, display),
                gamescope_device(sources, display, deck),
            ),
            None => {
                let reason = "gamescope runs but $DISPLAY is not set".to_owned();
                (
                    Reading::Unknown(format!("{reason}, so its screen size cannot be read")),
                    if deck {
                        Reading::Unknown(format!(
                            "{reason}, so its handheld or docked state cannot be read"
                        ))
                    } else {
                        Reading::Known(Device::Desktop)
                    },
                )
            }
        };
        return Detection {
            device,
            output,
            gpu,
        };
    }
    let device = if deck {
        Reading::Unknown(
            "a Steam Deck outside gamescope: whether it is handheld or docked is only told through gamescope"
                .to_owned(),
        )
    } else {
        Reading::Known(Device::Desktop)
    };
    let output = desktop_output(
        sources,
        text(HYPRLAND).as_deref(),
        display.as_deref(),
        set("XDG_RUNTIME_DIR").map(PathBuf::from),
    );
    Detection {
        device,
        output,
        gpu,
    }
}

/// The RandR screen size of `display`, under gamescope.
fn screen(sources: &Sources<'_>, display: &str) -> Reading<Output> {
    match sources.x11.screen_size(display) {
        Ok(size) => sized(
            size.width,
            size.height,
            format!("the RandR screen size of {display} under gamescope"),
        ),
        Err(err) => Reading::Unknown(format!(
            "the screen size of {display} cannot be read: {err}"
        )),
    }
}

/// An output of `width` by `height` read from `source`; a side of zero is no size at all.
fn sized(width: u32, height: u32, source: String) -> Reading<Output> {
    if width == 0 || height == 0 {
        return Reading::Unknown(format!("{source} reports a size of {width}x{height}"));
    }
    Reading::Known(Output {
        width,
        height,
        source,
    })
}

/// A Deck is handheld or docked by the root atom; another machine under gamescope is a desktop.
fn gamescope_device(sources: &Sources<'_>, display: &str, deck: bool) -> Reading<Device> {
    if !deck {
        return Reading::Known(Device::Desktop);
    }
    match sources.x11.display_is_external(display) {
        Ok(Some(true)) => Reading::Known(Device::DeckDocked),
        Ok(Some(false)) => Reading::Known(Device::DeckHandheld),
        Ok(None) => Reading::Unknown(format!(
            "the atom GAMESCOPE_DISPLAY_IS_EXTERNAL is not set on {display}, so the Deck is not known to be handheld or docked"
        )),
        Err(err) => Reading::Unknown(format!(
            "the atom GAMESCOPE_DISPLAY_IS_EXTERNAL of {display} cannot be read ({err}), so the Deck is not known to be handheld or docked"
        )),
    }
}

/// The output outside gamescope: Hyprland's focused monitor, else the X server's primary output.
fn desktop_output(
    sources: &Sources<'_>,
    hyprland: Option<&str>,
    display: Option<&str>,
    runtime_dir: Option<PathBuf>,
) -> Reading<Output> {
    let mut why: Vec<String> = Vec::new();
    if let Some(signature) = hyprland {
        match sources
            .hyprland
            .focused_monitor(signature, runtime_dir.as_deref())
        {
            Ok((name, size)) => match sized(
                size.width,
                size.height,
                format!("the focused monitor {name} of Hyprland"),
            ) {
                Reading::Unknown(err) => why.push(err),
                known => return known,
            },
            Err(err) => why.push(format!("Hyprland's focused monitor cannot be read: {err}")),
        }
    }
    if let Some(display) = display {
        match sources.x11.outputs(display) {
            Ok(outputs) => match x_output(&outputs, display) {
                Ok(mut output) => {
                    // What failed before the X server answered is said with what it answered.
                    for failed in &why {
                        output.source = format!("{} ({failed})", output.source);
                    }
                    return Reading::Known(output);
                }
                Err(err) => why.push(err),
            },
            Err(err) => why.push(format!("the outputs of {display} cannot be read: {err}")),
        }
    }
    if why.is_empty() {
        why.push(
            "no display: $DISPLAY is not set, and neither gamescope nor Hyprland runs".to_owned(),
        );
    }
    Reading::Unknown(why.join("; "))
}

/// The primary output's current mode, else the first connected output with one.
fn x_output(outputs: &XOutputs, display: &str) -> Result<Output, String> {
    let primary = outputs
        .primary
        .as_ref()
        .and_then(|name| outputs.outputs.iter().find(|output| &output.name == name));
    if let Some(output) = primary
        && let Some(mode) = output.mode
    {
        return Ok(Output {
            width: mode.width,
            height: mode.height,
            source: format!("the primary output {} of {display}", output.name),
        });
    }
    let first = outputs
        .outputs
        .iter()
        .find(|output| output.connected && output.mode.is_some());
    match first.and_then(|output| Some((output, output.mode?))) {
        Some((output, mode)) => Ok(Output {
            width: mode.width,
            height: mode.height,
            source: format!(
                "the first connected output {} of {display}: {}",
                output.name,
                if outputs.primary.is_some() {
                    "the primary output has no mode"
                } else {
                    "no primary output is set"
                }
            ),
        }),
        None => Err(format!("{display} has no connected output with a mode")),
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::fs;
    use std::path::Path;

    use super::*;
    use crate::display::{Hyprland, Size, X11, XOutput};
    use crate::intent::GpuClass;

    struct FakeX11 {
        screen: Result<Size, String>,
        external: Result<Option<bool>, String>,
        outputs: Result<XOutputs, String>,
    }

    impl Default for FakeX11 {
        fn default() -> Self {
            Self {
                screen: Err("no X server".to_owned()),
                external: Ok(None),
                outputs: Err("no X server".to_owned()),
            }
        }
    }

    impl X11 for FakeX11 {
        fn screen_size(&self, _: &str) -> Result<Size, String> {
            self.screen.clone()
        }

        fn display_is_external(&self, _: &str) -> Result<Option<bool>, String> {
            self.external.clone()
        }

        fn outputs(&self, _: &str) -> Result<XOutputs, String> {
            self.outputs.clone()
        }
    }

    struct FakeHyprland(Result<(String, Size), String>);

    impl Hyprland for FakeHyprland {
        fn focused_monitor(&self, _: &str, _: Option<&Path>) -> Result<(String, Size), String> {
            self.0.clone()
        }
    }

    fn size(width: u32, height: u32) -> Size {
        Size { width, height }
    }

    fn mode_of(name: &str, connected: bool, mode: Option<Size>) -> XOutput {
        XOutput {
            name: name.to_owned(),
            connected,
            mode,
        }
    }

    fn detect_with(
        sys: &Path,
        env: &[(&str, &str)],
        x11: &FakeX11,
        hyprland: &FakeHyprland,
    ) -> Detection {
        detect_as(false, sys, env, x11, hyprland)
    }

    /// Detection on a Steam Deck.
    fn detect_on_deck(
        sys: &Path,
        env: &[(&str, &str)],
        x11: &FakeX11,
        hyprland: &FakeHyprland,
    ) -> Detection {
        detect_as(true, sys, env, x11, hyprland)
    }

    fn detect_as(
        deck: bool,
        sys: &Path,
        env: &[(&str, &str)],
        x11: &FakeX11,
        hyprland: &FakeHyprland,
    ) -> Detection {
        let lookup = |name: &str| {
            env.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| OsString::from(value))
        };
        detect(&Sources {
            env: &lookup,
            sysfs: sys,
            deck,
            x11,
            hyprland,
        })
    }

    fn no_hyprland() -> FakeHyprland {
        FakeHyprland(Err("no socket".to_owned()))
    }

    #[test]
    fn under_gamescope_the_screen_size_is_the_randr_one_and_the_atom_says_handheld() {
        let sys = tempfile::tempdir().expect("temp dir");
        let x11 = FakeX11 {
            screen: Ok(size(1280, 800)),
            external: Ok(Some(false)),
            ..FakeX11::default()
        };

        let found = detect_on_deck(
            sys.path(),
            &[
                ("GAMESCOPE_WAYLAND_DISPLAY", "gamescope-0"),
                ("DISPLAY", ":1"),
            ],
            &x11,
            &no_hyprland(),
        );

        assert_eq!(found.device, Reading::Known(Device::DeckHandheld));
        let Reading::Known(output) = found.output else {
            panic!("the size is known: {:?}", found.output);
        };
        assert_eq!((output.width, output.height), (1280, 800));
        assert!(output.source.contains(":1") && output.source.contains("gamescope"));
    }

    #[test]
    fn an_external_display_makes_a_deck_docked() {
        let sys = tempfile::tempdir().expect("temp dir");
        let x11 = FakeX11 {
            screen: Ok(size(1920, 1080)),
            external: Ok(Some(true)),
            ..FakeX11::default()
        };

        let found = detect_on_deck(
            sys.path(),
            &[
                ("GAMESCOPE_WAYLAND_DISPLAY", "gamescope-0"),
                ("DISPLAY", ":1"),
            ],
            &x11,
            &no_hyprland(),
        );

        assert_eq!(found.device, Reading::Known(Device::DeckDocked));
    }

    #[test]
    fn a_deck_whose_atom_cannot_be_read_has_an_unknown_device_and_never_handheld() {
        let sys = tempfile::tempdir().expect("temp dir");
        let env = [
            ("GAMESCOPE_WAYLAND_DISPLAY", "gamescope-0"),
            ("DISPLAY", ":1"),
        ];
        let missing = FakeX11 {
            screen: Ok(size(1280, 800)),
            external: Ok(None),
            ..FakeX11::default()
        };
        let broken = FakeX11 {
            screen: Ok(size(1280, 800)),
            external: Err("connection refused".to_owned()),
            ..FakeX11::default()
        };

        for x11 in [&missing, &broken] {
            let found = detect_on_deck(sys.path(), &env, x11, &no_hyprland());
            let reason = found.device.reason().expect("the device is unknown");
            assert!(reason.contains("GAMESCOPE_DISPLAY_IS_EXTERNAL"), "{reason}");
            // The size is still the screen's.
            assert!(found.output.value().is_some());
        }
    }

    #[test]
    fn gamescope_is_looked_at_before_hyprland_whose_variable_leaks_into_it() {
        let sys = tempfile::tempdir().expect("temp dir");
        let x11 = FakeX11 {
            screen: Ok(size(1280, 800)),
            external: Ok(Some(false)),
            ..FakeX11::default()
        };
        let hyprland = FakeHyprland(Ok(("DP-1".to_owned(), size(3440, 1440))));

        let found = detect_on_deck(
            sys.path(),
            &[
                ("GAMESCOPE_WAYLAND_DISPLAY", "gamescope-0"),
                ("HYPRLAND_INSTANCE_SIGNATURE", "abc"),
                ("DISPLAY", ":1"),
            ],
            &x11,
            &hyprland,
        );

        assert_eq!(found.output.value().map(|o| o.height), Some(800));
    }

    #[test]
    fn outside_gamescope_the_focused_hyprland_monitor_is_the_output() {
        let sys = tempfile::tempdir().expect("temp dir");
        let hyprland = FakeHyprland(Ok(("DP-1".to_owned(), size(3440, 1440))));

        let found = detect_with(
            sys.path(),
            &[("HYPRLAND_INSTANCE_SIGNATURE", "abc"), ("DISPLAY", ":0")],
            &FakeX11::default(),
            &hyprland,
        );

        assert_eq!(found.device, Reading::Known(Device::Desktop));
        let output = found.output.value().expect("known");
        assert_eq!((output.width, output.height), (3440, 1440));
        assert!(output.source.contains("DP-1") && output.source.contains("Hyprland"));
    }

    #[test]
    fn without_hyprland_the_x11_primary_output_is_the_output() {
        let sys = tempfile::tempdir().expect("temp dir");
        let x11 = FakeX11 {
            outputs: Ok(XOutputs {
                primary: Some("DP-2".to_owned()),
                outputs: vec![
                    mode_of("HDMI-1", true, Some(size(1920, 1080))),
                    mode_of("DP-2", true, Some(size(3440, 1440))),
                ],
            }),
            ..FakeX11::default()
        };

        let found = detect_with(sys.path(), &[("DISPLAY", ":0")], &x11, &no_hyprland());

        let output = found.output.value().expect("known");
        assert_eq!((output.width, output.height), (3440, 1440));
        assert!(output.source.contains("primary") && output.source.contains("DP-2"));
    }

    #[test]
    fn with_no_primary_the_first_connected_output_is_used_and_the_reason_says_so() {
        let sys = tempfile::tempdir().expect("temp dir");
        let x11 = FakeX11 {
            outputs: Ok(XOutputs {
                primary: None,
                outputs: vec![
                    mode_of("DP-1", false, None),
                    mode_of("HDMI-1", true, Some(size(1920, 1080))),
                    mode_of("DP-2", true, Some(size(3440, 1440))),
                ],
            }),
            ..FakeX11::default()
        };

        let found = detect_with(sys.path(), &[("DISPLAY", ":0")], &x11, &no_hyprland());

        let output = found.output.value().expect("known");
        assert_eq!((output.width, output.height), (1920, 1080));
        assert!(
            output.source.contains("HDMI-1") && output.source.contains("no primary output is set"),
            "{}",
            output.source
        );
    }

    #[test]
    fn a_failed_hyprland_read_falls_back_to_the_x_server() {
        let sys = tempfile::tempdir().expect("temp dir");
        let x11 = FakeX11 {
            outputs: Ok(XOutputs {
                primary: Some("DP-1".to_owned()),
                outputs: vec![mode_of("DP-1", true, Some(size(2560, 1440)))],
            }),
            ..FakeX11::default()
        };

        let found = detect_with(
            sys.path(),
            &[("HYPRLAND_INSTANCE_SIGNATURE", "abc"), ("DISPLAY", ":0")],
            &x11,
            &no_hyprland(),
        );

        let output = found.output.value().expect("known");
        assert_eq!(output.height, 1440);
        assert!(
            output
                .source
                .contains("Hyprland's focused monitor cannot be read"),
            "the fallback says why: {}",
            output.source
        );
    }

    #[test]
    fn a_size_with_a_side_of_zero_is_unknown_and_hyprland_then_falls_back() {
        let sys = tempfile::tempdir().expect("temp dir");
        let zero = FakeX11 {
            screen: Ok(size(0, 0)),
            ..FakeX11::default()
        };
        let found = detect_with(
            sys.path(),
            &[
                ("GAMESCOPE_WAYLAND_DISPLAY", "gamescope-0"),
                ("DISPLAY", ":1"),
            ],
            &zero,
            &no_hyprland(),
        );
        let reason = found.output.reason().expect("unknown");
        assert!(reason.contains("0x0"), "{reason}");

        let x11 = FakeX11 {
            outputs: Ok(XOutputs {
                primary: Some("DP-1".to_owned()),
                outputs: vec![mode_of("DP-1", true, Some(size(2560, 1440)))],
            }),
            ..FakeX11::default()
        };
        let found = detect_with(
            sys.path(),
            &[("HYPRLAND_INSTANCE_SIGNATURE", "abc"), ("DISPLAY", ":0")],
            &x11,
            &FakeHyprland(Ok(("DP-1".to_owned(), size(2560, 0)))),
        );
        let output = found.output.value().expect("the X server answers");
        assert_eq!(output.height, 1440);
        assert!(output.source.contains("2560x0"), "{}", output.source);
    }

    #[test]
    fn with_no_display_at_all_the_output_is_unknown_and_says_why() {
        let sys = tempfile::tempdir().expect("temp dir");

        let found = detect_with(sys.path(), &[], &FakeX11::default(), &no_hyprland());

        assert_eq!(found.device, Reading::Known(Device::Desktop));
        let reason = found.output.reason().expect("unknown");
        assert!(reason.contains("$DISPLAY is not set"), "{reason}");
    }

    #[test]
    fn a_deck_outside_gamescope_has_an_unknown_device() {
        let sys = tempfile::tempdir().expect("temp dir");

        let found = detect_on_deck(
            sys.path(),
            &[("DISPLAY", ":0")],
            &FakeX11::default(),
            &no_hyprland(),
        );

        assert!(
            found
                .device
                .reason()
                .is_some_and(|why| why.contains("gamescope"))
        );
    }

    #[test]
    fn the_gpu_class_is_read_from_sysfs_whatever_the_display_is() {
        let sys = tempfile::tempdir().expect("temp dir");
        let card = sys.path().join("class/drm/card0");
        fs::create_dir_all(card.join("device")).expect("card dir");
        fs::create_dir_all(sys.path().join("class/drm/card0-eDP-1")).expect("connector dir");
        fs::write(
            sys.path().join("class/drm/card0-eDP-1/status"),
            "connected\n",
        )
        .expect("status");
        fs::write(card.join("device/uevent"), "PCI_ID=1002:1435\n").expect("uevent");

        let found = detect_on_deck(sys.path(), &[], &FakeX11::default(), &no_hyprland());

        assert_eq!(found.gpu, Reading::Known(GpuClass::DeckOled));
    }
}
