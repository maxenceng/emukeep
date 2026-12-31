//! Cemu's controller layout: player 1 as the Wii U GamePad in `controllerProfiles/controller0.xml`
//! and players 2 to 4 as Wii U Pro Controllers in `controller1.xml` to `controller3.xml`, each
//! whole, with the pad's own mapping, and the profiles a game with a layout of its own selects.

use std::path::PathBuf;

use super::{CemuAdapter, GAME_FILE, installs, unplug};
use crate::adapters::adapter::{
    Adapter, AdapterError, GameFiles, GlobalFiles, Install, OpenFile, Unplugged,
};
use crate::adapters::codec::{self, Format};
use crate::adapters::player_slot::{self, Axis, PlayerSlot, Source};
use crate::intent::Value;
use crate::layout::{Element, LayoutPlan, Motion, ResolvedLayout};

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
            crate::adapters::player_slot::Stick::Left => 7,
            crate::adapters::player_slot::Stick::Right => 8,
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

/// The `<controller>` blocks of `text`, each in emukeep's own line ends: the whole text is given
/// the file's at the end, and a block kept with them would gain a carriage return on each run.
fn blocks(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("\t<controller>") {
        let Some(end) = rest[start..].find("</controller>") else {
            break;
        };
        let end = start + end + "</controller>".len();
        found.push(format!("{}\n", rest[start..end].replace("\r\n", "\n")));
        rest = rest[end..].trim_start_matches(['\r', '\n']);
    }
    found
}

fn is_api(block: &str, api: &str) -> bool {
    block.contains(&format!("<api>{api}</api>"))
}

/// The DSU server a profile reads motion from: slot 0 at 127.0.0.1:26760, where EmuDeck's
/// `GyroDSU` serves the Deck's gyro, as EmuDeck's own gyro profile has it.
const DSU_BLOCK: &str = "\t<controller>\n\t\t<api>DSUController</api>\n\t\t<uuid>0</uuid>\n\t\t<display_name>Controller 1</display_name>\n\t\t<motion>true</motion>\n\t\t<ip>127.0.0.1</ip>\n\t\t<port>26760</port>\n\t\t<mappings />\n\t</controller>\n";

/// What the profile's motion is: whether the SDL pad reads its own sensors, and the DSU block
/// beside it, if any. `None` keeps what `existing` has, for a pad SDL reads no sensor on.
fn motion_of(motion: Option<Motion>, existing: &[String]) -> (bool, Option<String>) {
    match motion {
        Some(Motion::Pad) => (true, None),
        Some(Motion::Dsu) => (false, Some(DSU_BLOCK.to_owned())),
        Some(Motion::Off) => (false, None),
        None => (
            existing.iter().any(|block| {
                is_api(block, "SDLController") && block.contains("<motion>true</motion>")
            }),
            existing
                .iter()
                .find(|block| is_api(block, "DSUController"))
                .cloned(),
        ),
    }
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
    let existing = blocks(existing);
    let (sdl_motion, dsu) = motion_of(layout.motion, &existing);
    let mut text = String::new();
    text.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<emulated_controller>\n");
    text.push_str(&format!("\t<type>{}</type>\n", kind.name()));
    if matches!(kind, Kind::GamePad) {
        text.push_str("\t<toggle_display>0</toggle_display>\n");
    }
    if let Some(dsu) = dsu {
        text.push_str(&dsu);
    }
    text.push_str("\t<controller>\n\t\t<api>SDLController</api>\n");
    text.push_str(&format!("\t\t<uuid>{uuid}</uuid>\n"));
    text.push_str(&format!(
        "\t\t<display_name>{}</display_name>\n",
        escape(name)
    ));
    // The motion as the layout's source says, and the rumble off.
    text.push_str(&format!(
        "\t\t<motion>{sdl_motion}</motion>\n\t\t<rumble>0</rumble>\n"
    ));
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
        // The keyboard and other devices; the SDL pad is written above, and a DSU server is the
        // motion's.
        for block in &existing {
            if !is_api(block, "SDLController") && !is_api(block, "DSUController") {
                text.push_str(block);
            }
        }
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

    /// Stages `player`'s profile `name` for `layout`, when the pad has an id.
    fn stage_profile(
        &self,
        install: &Install,
        plan: &LayoutPlan,
        player: &PlayerSlot<'_>,
        layout: &ResolvedLayout,
        file: &mut OpenFile,
    ) -> Result<bool, AdapterError> {
        let _ = install;
        let Some(uuid) = player_slot::pad_id(self, install, plan, player) else {
            return Ok(false);
        };
        let name = player.pad.map_or("", |pad| pad.name.as_str());
        let eol = if file.original.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let existing = file.codec.render().to_owned();
        replace(
            file,
            &render(Kind::of(player.slot), &uuid, name, layout, &existing, eol),
        )?;
        Ok(true)
    }

    pub(super) fn stage_layouts(
        &self,
        install: &Install,
        plan: &LayoutPlan,
        files: &mut GlobalFiles,
    ) -> Result<(), AdapterError> {
        for player in player_slot::players(plan) {
            let Some(layout) = player.layout(SYSTEM) else {
                continue;
            };
            let path = self.profile_path(install, &format!("controller{}", player.slot))?;
            let file =
                player_slot::own(files, &self.name, "controllerProfiles", &path, Format::Xml)?;
            if !self.stage_profile(install, plan, &player, layout, file)? {
                files.warnings.push(format!(
                    "the Wii U layout of {} is skipped for player {}: no id for the pad",
                    self.name,
                    player.slot + 1
                ));
            }
        }
        for &slot in player_slot::absent(plan, SYSTEM) {
            let path = self.profile_path(install, &format!("controller{slot}"))?;
            // A profile that cannot be read stays as it is: only its own player is concerned.
            match player_slot::own(files, &self.name, "controllerProfiles", &path, Format::Xml)
                .and_then(unplug::profile)
            {
                Ok(true) => files.unplugged.push(Unplugged::new(slot, SYSTEM)),
                Ok(false) => {}
                Err(err) => files.warnings.push(format!(
                    "player {} of {} is not unplugged: {err}",
                    slot + 1,
                    self.name
                )),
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
        let players = player_slot::players(plan);
        let mut selected = Vec::new();
        for player in &players {
            let Some(layout) = player.game_layout(SYSTEM, id) else {
                continue;
            };
            let path = self.profile_path(install, &profile_name(id, player.slot))?;
            let file =
                player_slot::beside(files, &self.name, "controllerProfiles", &path, Format::Xml)?;
            if self.stage_profile(install, plan, player, layout, file)? {
                selected.push(player.slot);
            }
        }
        let game = self.game_file(install, id, GAME_FILE)?;
        for &slot in player_slot::absent_in_game(plan, SYSTEM, id) {
            let settings = player_slot::settings_with(files, &game, || {
                self.open_game(install, id, GAME_FILE)
            })?;
            let key = format!("controller{}", slot + 1);
            let at = player_slot::key_of(settings, Some("Controller"), &key);
            // Only emukeep's own profile for the slot, which would plug the player back in.
            if settings.codec.get(&at)? == Some(Value::String(profile_name(id, slot))) {
                settings.codec.unset(&at)?;
                files.unplugged.push(Unplugged::new(slot, SYSTEM));
            }
        }
        if selected.is_empty() {
            return Ok(());
        }
        let settings =
            player_slot::settings_with(files, &game, || self.open_game(install, id, GAME_FILE))?;
        for slot in selected {
            player_slot::put(
                settings,
                "Controller",
                &format!("controller{}", slot + 1),
                Value::String(profile_name(id, slot)),
            )?;
        }
        Ok(())
    }
}
