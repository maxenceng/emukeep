use super::layout::{SYSTEM, profile_name, scalar};
use super::{EdenAdapter, GAME_FILE, plain, unplug};
use crate::adapters::adapter::{Adapter, AdapterError, GameFiles, Install, OpenFile, Pins};
use crate::adapters::codec::Format;
use crate::adapters::player_slot;
use crate::intent::Value;
use crate::layout::LayoutPlan;

struct Selected {
    slot: usize,
    profile: String,
    bindings: Vec<(String, Option<Value>)>,
}

impl EdenAdapter {
    pub(super) fn stage_layout_game(
        &self,
        install: &Install,
        id: &str,
        plan: &LayoutPlan,
        files: &mut GameFiles,
    ) -> Result<(), AdapterError> {
        let name = profile_name(id);
        let location = self.location(install).ok_or(crate::adapters::Unsupported {
            what: "per-game files of an install that is gone",
        })?;
        let profile_path = location
            .config()
            .parent()
            .map(|dir| dir.join("input").join(format!("{name}.ini")))
            .ok_or(crate::adapters::Unsupported {
                what: "an input profile of an install with no config folder",
            })?;
        let players = player_slot::players(plan);
        let mut selected = Vec::new();
        for player in &players {
            let Some(layout) = player.game_layout(SYSTEM, id) else {
                continue;
            };
            let Some((device, mapping)) = self.device_of(install, plan, player)? else {
                continue;
            };
            let path = if player.slot == 0 {
                profile_path.clone()
            } else {
                profile_path.with_file_name(format!("{name}-{}.ini", player.slot + 1))
            };
            let bindings: Vec<(String, Option<Value>)> = self
                .bindings(player, &device, &mapping, layout)
                .into_iter()
                .map(|(key, value)| (key, value.as_deref().map(scalar)))
                .collect();
            let profile =
                player_slot::beside(files, &self.name, "input profile", &path, Format::QtIni)?;
            for (key, value) in &bindings {
                if key == "connected" || key == "vibration_enabled" {
                    continue;
                }
                player_slot::put_or_remove(profile, "Controls", key, value.clone())?;
            }
            selected.push(Selected {
                slot: player.slot,
                profile: path
                    .file_stem()
                    .map_or_else(String::new, |s| s.to_string_lossy().into_owned()),
                bindings,
            });
        }
        let absent = player_slot::absent_in_game(plan, SYSTEM, id);
        let (unplugged, not) = player_slot::unplug_each(absent, &self.name, SYSTEM, |slot| {
            if unplug::is_pinned_in_game(&files.own_pins, slot) {
                return Ok(false);
            }
            let settings = self.game_settings_of(install, id, files)?;
            let Some(name) = unplug::game_profile(settings, slot)? else {
                return Ok(false);
            };
            let path = profile_path.with_file_name(format!("{name}.ini"));
            if !unplug::binds_a_pad_in(&self.name, files, &path)? {
                return Ok(false);
            }
            unplug::unplug_in_game(self.game_settings_of(install, id, files)?, slot)?;
            Ok(true)
        });
        files.unplugged.extend(unplugged);
        files.warnings.extend(not);
        if selected.is_empty() {
            return Ok(());
        }
        let pins = files.own_pins.clone();
        let settings = self.game_settings_of(install, id, files)?;
        let mut not_written = Vec::new();
        for player in &selected {
            if let Err(err) = write_player(settings, player, &pins) {
                not_written.push(format!(
                    "the layout of player {} in game {id} is not written for {}: {err}",
                    player.slot + 1,
                    self.name
                ));
            }
        }
        files.warnings.extend(not_written);
        Ok(())
    }

    pub(super) fn game_settings_of<'a>(
        &self,
        install: &Install,
        id: &str,
        files: &'a mut GameFiles,
    ) -> Result<&'a mut OpenFile, AdapterError> {
        let path = self.game_file(install, id, GAME_FILE)?;
        player_slot::settings_with(files, &path, || self.open_game(install, id, GAME_FILE))
    }
}

fn write_player(
    settings: &mut OpenFile,
    player: &Selected,
    own: &Pins,
) -> Result<(), AdapterError> {
    plain::edit(settings, |file| {
        let prefix = format!("player_{}_", player.slot);
        let profile = Value::String(player.profile.clone());
        let named = format!("{prefix}profile_name");
        if own.has(GAME_FILE, plain::SECTION, &named) {
            file.set(&plain::key(&named), &profile)?;
        } else {
            plain::write(file, &named, Some(&profile))?;
        }
        for (key, value) in &player.bindings {
            let key = format!("{prefix}{key}");
            if !own.has(GAME_FILE, plain::SECTION, &key) {
                plain::write(file, &key, value.as_ref())?;
            }
        }
        Ok(())
    })
}
