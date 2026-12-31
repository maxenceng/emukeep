//! Shared by the Azahar content tests: fixture homes, a `files/` dir and staging a game's content
//! as `apply` would stage it.

use std::path::{Path, PathBuf};

use emukeep_core::adapters::{Adapter, AdapterError, AzaharAdapter, GameFiles, Host, Run};
use emukeep_core::intent::{Content, NativeKey, Value};

use super::homes::Home;

pub const FILE: &str = "custom.ini";
pub const GAME: &str = "0004000000033500";

pub fn native(home: &Home) -> AzaharAdapter {
    let host = Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    };
    AzaharAdapter::new("azahar", host)
}

pub fn data(home: &Home) -> PathBuf {
    home.path().join(".local/share/azahar-emu")
}

pub fn cheats(home: &Home) -> PathBuf {
    data(home).join("cheats").join(format!("{GAME}.txt"))
}

/// Stages `contents` in order for `game` after its settings are set to `entries`, as `apply`
/// does: placing before enabling.
pub fn stage_with(
    adapter: &dyn Adapter,
    game: &str,
    entries: &[(&str, &str, Value)],
    source: &Path,
    contents: &[Content],
) -> Result<GameFiles, AdapterError> {
    let install = &adapter.installs()[0];
    let mut game_files = GameFiles::new(adapter.open_game(install, game, FILE)?);
    for (section, key, value) in entries {
        game_files
            .settings_file_mut()
            .expect("one settings file")
            .codec
            .set(&NativeKey::new(FILE, Some(section), key), value)?;
    }
    for content in contents {
        adapter.stage_content(
            install,
            game,
            &mut game_files,
            source,
            content,
            &Run::empty(),
        )?;
    }
    Ok(game_files)
}

pub fn stage(
    adapter: &dyn Adapter,
    game: &str,
    source: &Path,
    contents: &[Content],
) -> Result<GameFiles, AdapterError> {
    stage_with(adapter, game, &[], source, contents)
}

pub fn save(files: &GameFiles) {
    for file in files.changed() {
        file.save().expect("saved");
    }
    for folder in &files.folders {
        folder.place().expect("placed").commit();
    }
}
