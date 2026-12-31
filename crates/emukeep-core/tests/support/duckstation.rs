//! Shared by the DuckStation content tests: fixture homes, a `files/` dir and staging as `apply`
//! would stage it.

use std::fs;
use std::path::{Path, PathBuf};

use emukeep_core::adapters::{
    Adapter, AdapterError, DuckstationAdapter, GameFiles, Host, OpenFile, Run,
};
use emukeep_core::intent::{Content, NativeKey, Value};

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
    Content::Enable(name.into())
}

/// Stages `contents` in order into the game's files, as `apply` would, checks the run, and
/// returns them.
pub fn stage_all(
    adapter: &dyn Adapter,
    game: &str,
    source: &Path,
    contents: &[Content],
) -> Result<GameFiles, AdapterError> {
    let games = stage_run(adapter, &[], &[(game, &[], contents)], source)?;
    Ok(games.into_iter().next().expect("one game").1)
}

/// A game of a run: its serial, the per-game native entries on its settings, and its content.
pub type RunGame<'a> = (&'a str, &'a [(&'a str, &'a str, Value)], &'a [Content]);

/// Stages a run as `apply` would: `own` is the target's own files, already staged; then each
/// game, its native entries and then its content, seeing what was staged before it; then the
/// adapter checks the whole run. Returns the games' files.
pub fn stage_run(
    adapter: &dyn Adapter,
    own: &[OpenFile],
    games: &[RunGame<'_>],
    source: &Path,
) -> Result<Vec<(String, GameFiles)>, AdapterError> {
    let install = &adapter.installs()[0];
    let mut staged: Vec<(String, GameFiles)> = Vec::new();
    for (game, entries, contents) in games {
        let mut game_files = GameFiles::new(adapter.open_game(install, game, FILE)?);
        for (section, key, value) in entries.iter() {
            game_files
                .settings_file_mut()
                .expect("one settings file")
                .codec
                .set(&NativeKey::new(FILE, Some(section), key), value)?;
        }
        for content in contents.iter() {
            let run = Run {
                entries: &[],
                own,
                games: &staged,
            };
            adapter.stage_content(install, game, &mut game_files, source, content, &run)?;
        }
        staged.push(((*game).to_owned(), game_files));
    }
    adapter.check_run(
        install,
        &Run {
            entries: &[],
            own,
            games: &staged,
        },
    )?;
    Ok(staged)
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
    files
        .settings_file()
        .expect("one settings file")
        .codec
        .render()
}
