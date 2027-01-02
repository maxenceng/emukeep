use super::layout::{SYSTEM, profile_name};
use super::{EdenAdapter, GAME_FILE, game, plain};
use crate::adapters::adapter::{
    AdapterError, GameFiles, Install, OpenFile, Pins, RemovedLayout, read_file,
};
use crate::adapters::codec::{self, Codec, Format};
use crate::adapters::prune::files_named;
use crate::intent::Value;

const PLAYERS: usize = 4;

impl EdenAdapter {
    pub(super) fn games_that_may_hold_a_layout(
        &self,
        install: &Install,
    ) -> Result<Vec<String>, AdapterError> {
        let Some(location) = self.location(install) else {
            return Ok(Vec::new());
        };
        let Some(folder) = location
            .game_file("x")
            .parent()
            .map(std::path::Path::to_owned)
        else {
            return Ok(Vec::new());
        };
        Ok(files_named(&folder, "ini")?
            .iter()
            .filter_map(|path| Some((path, path.file_stem()?.to_str()?)))
            .filter(|(_, id)| game::check(id).is_ok())
            .filter(|(path, id)| {
                read_file(&self.name, GAME_FILE, path)
                    .map_or(true, |text| text.contains(&profile_name(id, 0)))
            })
            .map(|(_, id)| id.to_owned())
            .collect())
    }

    pub(super) fn stage_removal(
        &self,
        install: &Install,
        id: &str,
        files: &mut GameFiles,
    ) -> Result<Vec<RemovedLayout>, AdapterError> {
        let pins = files.own_pins.clone();
        let settings = self.game_settings_of(install, id, files)?;
        let found = codec::open(Format::QtIni, GAME_FILE, &settings.original)?;
        let mut removed = Vec::new();
        let mut warnings = Vec::new();
        for slot in 0..PLAYERS {
            let undone = carries_the_name(found.as_ref(), id, slot).and_then(|named| {
                if named {
                    remove_player(settings, slot, &pins)
                } else {
                    Ok(false)
                }
            });
            match undone {
                Ok(true) => removed.push(RemovedLayout::new(slot, SYSTEM)),
                Ok(false) => {}
                Err(err) => warnings.push(format!(
                    "the removed layout of player {} in game {id} is not undone for {}: {err}",
                    slot + 1,
                    self.name
                )),
            }
        }
        files.warnings.extend(warnings);
        Ok(removed)
    }
}

fn carries_the_name(file: &dyn Codec, id: &str, slot: usize) -> Result<bool, AdapterError> {
    let (held, _) = file.get_saved(&plain::key(&format!("player_{slot}_profile_name")))?;
    Ok(held == Some(Value::String(profile_name(id, slot))))
}

fn remove_player(file: &mut OpenFile, slot: usize, own: &Pins) -> Result<bool, AdapterError> {
    let prefix = format!("player_{slot}_");
    let doomed: Vec<String> = file
        .codec
        .keys()
        .into_iter()
        .filter(|key| key.section.as_deref() == Some(plain::SECTION))
        .map(|key| key.key)
        .filter(|key| key.starts_with(&prefix))
        .filter(|key| !own.has(GAME_FILE, plain::SECTION, setting_of(key)))
        .collect();
    let before = file.codec.render().to_owned();
    plain::edit(file, |file| {
        for key in &doomed {
            file.unset(&plain::key(key))?;
        }
        Ok(())
    })?;
    Ok(file.codec.render() != before)
}

fn setting_of(key: &str) -> &str {
    key.strip_suffix("\\default")
        .or_else(|| key.strip_suffix("\\use_global"))
        .unwrap_or(key)
}
