//! Cemu's controller layout: player 1 as the Wii U GamePad in `controllerProfiles/controller0.xml`
//! and players 2 to 4 as Wii U Pro Controllers in `controller1.xml` to `controller3.xml`, each
//! whole, with the pad's own mapping, and the profiles a game with a layout of its own selects.

use std::path::PathBuf;

use super::{CemuAdapter, GAME_FILE, installs};
use crate::adapters::adapter::{Adapter, AdapterError, GameFiles, GlobalFiles, Install, OpenFile};
use crate::adapters::codec::{self, Format};
use crate::adapters::seat::{self, Axis, Seat, Source};
use crate::intent::Value;
use crate::layout::{Element, LayoutPlan, ResolvedLayout};

/// The system Cemu renders a layout of.
pub(super) const SYSTEM: &str = "wiiu";

/// The emulated controller a player is.
#[derive(Clone, Copy)]
enum Kind {
    GamePad,
    Pro,
}

impl Kind {
    fn of(slot: usize) -> Self {
        if slot == 0 { Self::GamePad } else { Self::Pro }
    }

    fn name(self) -> &'static str {
        match self {
            Self::GamePad => "Wii U GamePad",
            Self::Pro => "Wii U Pro Controller",
        }
    }

    /// The number Cemu gives `control` in `<mapping>`: the Pro Controller has a Home button at 11,
    /// which moves what follows it up by one.
    fn number(self, number: u8) -> u8 {
        match self {
            Self::GamePad => number,
            Self::Pro if number >= 11 => number + 1,
            Self::Pro => number,
        }
    }
}

/// The GamePad's buttons by the number Cemu gives them in `<mapping>`, and the control of the
/// layout that is each. The sticks are further down.
const BUTTONS: [(u8, &str); 16] = [
    (1, "a"),
    (2, "b"),
    (3, "x"),
    (4, "y"),
    (5, "l"),
    (6, "r"),
    (7, "zl"),
    (8, "zr"),
    (9, "plus"),
    (10, "minus"),
    (11, "dpad_up"),
    (12, "dpad_down"),
    (13, "dpad_left"),
    (14, "dpad_right"),
    (15, "left_stick_click"),
    (16, "right_stick_click"),
];

/// The mappings of a stick: up, down, left and right, by number.
const STICKS: [(&str, [u8; 4]); 2] = [
    ("left_stick", [17, 18, 19, 20]),
    ("right_stick", [21, 22, 23, 24]),
];

/// The deadzone of every axis, as Cemu's own defaults have it.
const DEADZONE: &str = "0.25";

/// The profile a game's layout is written as for the player in `slot`.
fn profile_name(id: &str, slot: usize) -> String {
    if slot == 0 {
        format!("emukeep-{SYSTEM}-{id}")
    } else {
        format!("emukeep-{SYSTEM}-{id}-{}", slot + 1)
    }
}

/// The code Cemu gives the SDL input `source`: the buttons are SDL's own numbers, and each axis
/// has a code for each direction.
fn code(source: Source) -> u8 {
    match source {
        Source::Button(button) => button,
        Source::Half { axis, positive } => {
            let n = axis.number();
            if positive { 38 + n } else { 44 + n }
        }
        Source::Whole(stick) => match stick {
            crate::adapters::seat::Stick::Left => 7,
            crate::adapters::seat::Stick::Right => 8,
        },
    }
}

/// The code of the direction of the stick control mapped to `element`, or of `element` itself.
fn stick_code(element: Element, direction: usize) -> u8 {
    let Source::Whole(stick) = Source::of(element) else {
        return code(Source::of(element));
    };
    let (x, y) = Source::stick_axes(stick);
    let (axis, positive): (Axis, bool) = match direction {
        0 => (y, false),
        1 => (y, true),
        2 => (x, false),
        _ => (x, true),
    };
    code(Source::Half { axis, positive })
}

/// The mappings of `layout` for `kind`, by number.
fn mappings(kind: Kind, layout: &ResolvedLayout) -> Vec<(u8, u8)> {
    let mut found = Vec::new();
    for (number, control) in BUTTONS {
        if let Some(element) = layout.controls.get(control) {
            found.push((kind.number(number), code(Source::of(*element))));
        }
    }
    for (control, numbers) in STICKS {
        if let Some(element) = layout.controls.get(control) {
            for (direction, number) in numbers.into_iter().enumerate() {
                found.push((kind.number(number), stick_code(*element, direction)));
            }
        }
    }
    found.sort_unstable();
    found
}

/// The `<controller>` blocks of `text` that are not an SDL pad's, which `keep_keyboard` keeps.
fn other_devices(text: &str) -> String {
    let mut kept = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("\t<controller>") {
        let Some(end) = rest[start..].find("</controller>") else {
            break;
        };
        let end = start + end + "</controller>".len();
        let block = &rest[start..end];
        if !block.contains("<api>SDLController</api>") {
            kept.push_str(block);
            kept.push('\n');
        }
        rest = rest[end..].trim_start_matches(['\r', '\n']);
    }
    kept
}

/// The profile file as emukeep writes it, for the pad `uuid` named `name`.
fn render(
    kind: Kind,
    uuid: &str,
    name: &str,
    layout: &ResolvedLayout,
    existing: &str,
    eol: &str,
) -> String {
    let mut text = String::new();
    text.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<emulated_controller>\n");
    text.push_str(&format!("\t<type>{}</type>\n", kind.name()));
    if matches!(kind, Kind::GamePad) {
        text.push_str("\t<toggle_display>0</toggle_display>\n");
    }
    text.push_str("\t<controller>\n\t\t<api>SDLController</api>\n");
    text.push_str(&format!("\t\t<uuid>{uuid}</uuid>\n"));
    text.push_str(&format!(
        "\t\t<display_name>{}</display_name>\n",
        escape(name)
    ));
    // The motion is on for the games that aim with it, and the rumble is off.
    text.push_str("\t\t<motion>true</motion>\n\t\t<rumble>0</rumble>\n");
    for axis in ["axis", "rotation", "trigger"] {
        text.push_str(&format!(
            "\t\t<{axis}>\n\t\t\t<deadzone>{DEADZONE}</deadzone>\n\t\t\t<range>1</range>\n\t\t</{axis}>\n"
        ));
    }
    text.push_str("\t\t<mappings>\n");
    for (number, button) in mappings(kind, layout) {
        text.push_str(&format!(
            "\t\t\t<entry>\n\t\t\t\t<mapping>{number}</mapping>\n\t\t\t\t<button>{button}</button>\n\t\t\t</entry>\n"
        ));
    }
    text.push_str("\t\t</mappings>\n\t</controller>\n");
    if layout.keep_keyboard {
        text.push_str(&other_devices(existing));
    }
    text.push_str("</emulated_controller>\n");
    if eol == "\r\n" {
        text.replace('\n', "\r\n")
    } else {
        text
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Puts `text` in the place of what `file` holds.
fn replace(file: &mut OpenFile, text: &str) -> Result<(), AdapterError> {
    if file.codec.render() != text {
        file.codec = codec::open(Format::Xml, "controllerProfiles", text)?;
    }
    Ok(())
}

impl CemuAdapter {
    /// Where the controller profile `name` is in `install`.
    fn profile_path(&self, install: &Install, name: &str) -> Result<PathBuf, AdapterError> {
        let config = install
            .files
            .get(installs::CONFIG)
            .and_then(|path| path.parent())
            .ok_or_else(|| AdapterError::UnknownFile {
                target: self.name.clone(),
                file: installs::CONFIG.to_owned(),
            })?;
        Ok(config.join(installs::PROFILES).join(format!("{name}.xml")))
    }

    /// Stages `seat`'s profile `name` for `layout`, when the pad has an id.
    fn stage_profile(
        &self,
        install: &Install,
        plan: &LayoutPlan,
        seat: &Seat<'_>,
        layout: &ResolvedLayout,
        file: &mut OpenFile,
    ) -> Result<bool, AdapterError> {
        let _ = install;
        let Some(uuid) = seat::pad_id(self, install, plan, seat) else {
            return Ok(false);
        };
        let name = seat.pad.map_or("", |pad| pad.name.as_str());
        let eol = if file.original.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let existing = file.codec.render().to_owned();
        replace(
            file,
            &render(Kind::of(seat.slot), &uuid, name, layout, &existing, eol),
        )?;
        Ok(true)
    }

    pub(super) fn stage_layouts(
        &self,
        install: &Install,
        plan: &LayoutPlan,
        files: &mut GlobalFiles,
    ) -> Result<(), AdapterError> {
        for seat in seat::seats(plan) {
            let Some(layout) = seat.layout(SYSTEM) else {
                continue;
            };
            let path = self.profile_path(install, &format!("controller{}", seat.slot))?;
            let file = seat::own(files, &self.name, "controllerProfiles", &path, Format::Xml)?;
            if !self.stage_profile(install, plan, &seat, layout, file)? {
                files.warnings.push(format!(
                    "the Wii U layout of {} is skipped for player {}: no id for the pad",
                    self.name,
                    seat.slot + 1
                ));
            }
        }
        Ok(())
    }

    pub(super) fn stage_layout_game(
        &self,
        install: &Install,
        id: &str,
        plan: &LayoutPlan,
        files: &mut GameFiles,
    ) -> Result<(), AdapterError> {
        let seats = seat::seats(plan);
        let mut selected = Vec::new();
        for seat in &seats {
            let Some(layout) = seat.game_layout(SYSTEM, id) else {
                continue;
            };
            let path = self.profile_path(install, &profile_name(id, seat.slot))?;
            let file = seat::beside(files, &self.name, "controllerProfiles", &path, Format::Xml)?;
            if self.stage_profile(install, plan, seat, layout, file)? {
                selected.push(seat.slot);
            }
        }
        if selected.is_empty() {
            return Ok(());
        }
        let game = self.game_file(install, id, GAME_FILE)?;
        let settings =
            seat::settings_with(files, &game, || self.open_game(install, id, GAME_FILE))?;
        for slot in selected {
            seat::put(
                settings,
                "Controller",
                &format!("controller{}", slot + 1),
                Value::String(profile_name(id, slot)),
            )?;
        }
        Ok(())
    }
}
