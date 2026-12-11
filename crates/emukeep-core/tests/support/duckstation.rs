//! Shared by the DuckStation content tests: fixture homes, a `files/` dir and staging as `apply`
//! would stage it.

use std::fs;
use std::path::{Path, PathBuf};

use emukeep_core::adapters::{Adapter, AdapterError, DuckstationAdapter, GameFiles, Host};
use emukeep_core::intent::Content;

use super::homes::Home;

pub const FILE: &str = "GameSettings.ini";
/// The game of the fixture homes, whose settings file exists and which has patches and cheats
/// bundled.
pub const GAME: &str = "SLUS-00594";

pub fn native(home: &Home) -> DuckstationAdapter {
    let host = Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    };
    DuckstationAdapter::new("duckstation", host)
}

pub fn root(home: &Home) -> PathBuf {
    home.path().join(".local/share/duckstation")
}

/// A `files/` dir holding the given files.
pub fn files(contents: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("temp dir");
    for (path, text) in contents {
        let path = dir.path().join(path);
        fs::create_dir_all(path.parent().expect("a parent")).expect("create a dir");
        fs::write(path, text).expect("write a content file");
    }
    dir
}

pub fn place(path: &str) -> Content {
    Content::Place(path.into())
}

pub fn enable(name: &str) -> Content {
    Content::Enable(name.to_owned())
}

/// Stages `contents` in order into the game's files, as `apply` would, and returns them.
pub fn stage_all(
    adapter: &dyn Adapter,
    game: &str,
    source: &Path,
    contents: &[Content],
) -> Result<GameFiles, AdapterError> {
    let install = &adapter.installs()[0];
    let mut game_files = GameFiles::new(adapter.open_game(install, game, FILE)?);
    for content in contents {
        adapter.stage_content(install, game, &mut game_files, source, content)?;
    }
    Ok(game_files)
}

/// What staging refused with; the files of a game are not `Debug`.
pub fn refusal(result: Result<GameFiles, AdapterError>) -> AdapterError {
    match result {
        Ok(_) => panic!("staging was not refused"),
        Err(err) => err,
    }
}

pub fn save(files: &GameFiles) {
    for file in files.changed() {
        file.save().expect("saved");
    }
}

pub fn settings(files: &GameFiles) -> &str {
    files.settings.codec.render()
}
