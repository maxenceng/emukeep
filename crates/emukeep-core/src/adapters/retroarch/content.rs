//! A game's cheats and shader preset: files RetroArch finds by the game's name.
//!
//! RetroArch loads `<cheat folder>/<Core>/<game>.cht` (`cheat_manager_get_game_specific_filename`)
//! and applies it after the game loads only when `apply_cheats_after_load` is true. A shader
//! preset is found as `<config folder>/<Core>/<game>.slangp` among the auto-presets
//! (`video_shader_parse.c`), which need `video_shader_enable` and `auto_shaders_enable`. The
//! core is the folder a file sits in under `files/`: `files/Flycast/Sonic.cht` is Flycast's. A
//! file is only placed: nothing is enabled by name, and a warning says when RetroArch would not
//! load what was placed.

use std::fs;
use std::path::Path;

use super::Setup;
use super::cores;
use super::kv;
use super::names::CONFIG;
use crate::adapters::content::{inside, stage_text};
use crate::adapters::{AdapterError, GameFiles, Run};
use crate::intent::Content;

pub(super) struct Stage<'a> {
    pub target: &'a str,
    pub game: &'a str,
    pub setup: &'a Setup,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Cheat,
    Preset,
}

impl Stage<'_> {
    fn refused(&self, name: impl ToString, reason: impl ToString) -> AdapterError {
        AdapterError::ContentRefused {
            target: self.target.to_owned(),
            name: name.to_string(),
            reason: reason.to_string(),
        }
    }

    pub fn place(
        &self,
        files: &mut GameFiles,
        source: &Path,
        content: &Content,
        run: &Run<'_>,
    ) -> Result<(), AdapterError> {
        let relative = match content {
            Content::Enable(enabling) => {
                return Err(self.refused(
                    &enabling.name,
                    "RetroArch has nothing to turn on by name: it loads a game's cheat file and \
                     shader preset by the file's name, so placing the file is all there is",
                ));
            }
            Content::Place(relative) => inside(source, relative)?,
        };
        let name = relative.display().to_string();
        let kind = match relative
            .extension()
            .and_then(|ext| ext.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("cht") => Kind::Cheat,
            Some("slangp") => Kind::Preset,
            _ => {
                return Err(self.refused(
                    &name,
                    "RetroArch places a game's cheats (a .cht file) and its shader preset (a \
                     .slangp file); other content is not placed",
                ));
            }
        };
        let core = relative
            .parent()
            .and_then(Path::file_name)
            .and_then(|folder| folder.to_str())
            .ok_or_else(|| {
                self.refused(
                    &name,
                    "the file's folder under files/ names its core: files/<Core>/<name>",
                )
            })?;
        let config = self
            .setup
            .folders
            .config()
            .map_err(|why| self.refused(&name, why))?;
        if !cores::known(core, config, &self.setup.info) {
            return Err(self.refused(
                &name,
                format!(
                    "`{core}`, the folder it is in, is not a core RetroArch knows: it has no \
                     folder in {} and no info file names it; check the spelling",
                    config.display()
                ),
            ));
        }
        let destination = match kind {
            Kind::Cheat => self
                .setup
                .folders
                .cheats()
                .map_err(|why| self.refused(&name, why))?
                .join(core)
                .join(format!("{}.cht", self.game)),
            Kind::Preset => config.join(core).join(format!("{}.slangp", self.game)),
        };
        let path = source.join(&relative);
        let text = fs::read_to_string(&path).map_err(|err| AdapterError::Io {
            path: path.clone(),
            message: err.to_string(),
        })?;
        stage_text(self.target, self.game, files, path, &text, destination)?;
        self.warn(files, run, core, kind, config);
        Ok(())
    }

    /// Says what RetroArch would not do with the file, judged by the game's own `.cfg` of this
    /// run, then the core's, then `retroarch.cfg`'s: the first that sets the key decides. With
    /// `auto_overrides_enable` off RetroArch loads no override, so only `retroarch.cfg` counts.
    fn warn(&self, files: &mut GameFiles, run: &Run<'_>, core: &str, kind: Kind, config: &Path) {
        let game_cfg = config.join(core).join(format!("{}.cfg", self.game));
        let core_cfg = config.join(core).join(format!("{core}.cfg"));
        let config_text = run.text(&self.setup.location.cfg);
        let overrides = kv::flag(&config_text, "auto_overrides_enable").unwrap_or(true);
        let value = |key: &str, default: bool| {
            if !overrides {
                return kv::flag(&config_text, key).unwrap_or(default);
            }
            let game = files
                .settings
                .iter()
                .find(|file| file.path == game_cfg)
                .map_or_else(
                    || run.text(&game_cfg),
                    |file| file.codec.render().to_owned(),
                );
            [game, run.text(&core_cfg), config_text.clone()]
                .iter()
                .find_map(|text| kv::flag(text, key))
                .unwrap_or(default)
        };
        let game = self.game;
        let mut found = Vec::new();
        let mut needs = |key: &str, default: bool, why: &str| {
            if !value(key, default) {
                let add = if overrides {
                    format!(
                        "`[game.\"{game}\".\"{core}.cfg\"] {key} = true` to the intent (or set it \
                         in retroarch.cfg)"
                    )
                } else {
                    format!(
                        "`[\"{CONFIG}\"] {key} = true` to the intent (auto_overrides_enable is \
                         off, so RetroArch loads no override)"
                    )
                };
                found.push(format!(
                    "{why} for game `{game}` only when {key} is true, and it is not: add {add}"
                ));
            }
        };
        match kind {
            Kind::Cheat => needs(
                "apply_cheats_after_load",
                false,
                "RetroArch applies the cheats placed",
            ),
            Kind::Preset => {
                needs(
                    "video_shader_enable",
                    false,
                    "RetroArch loads the shader preset placed",
                );
                needs(
                    "auto_shaders_enable",
                    true,
                    "RetroArch loads the shader preset placed by the game's name",
                );
            }
        }
        files.warnings.extend(found);
    }
}
