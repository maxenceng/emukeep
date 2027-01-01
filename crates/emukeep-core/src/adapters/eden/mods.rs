use std::path::{Component, Path, PathBuf};

use super::{CONFIG, addons, game};
use crate::adapters::adapter::read_file;
use crate::adapters::codec::{self, Format};
use crate::adapters::content::{source_folder, stage_folder};
use crate::adapters::{AdapterError, GameFiles, OpenFile, Run, Unsupported};
use crate::intent::{Content, Enabling};

pub(super) struct Game<'a> {
    pub target: &'a str,
    pub id: &'a str,
    pub load: PathBuf,
    pub config: PathBuf,
}

impl Game<'_> {
    fn folder(&self) -> PathBuf {
        self.load.join(self.id)
    }
}

pub(super) fn stage(
    game: &Game<'_>,
    files: &mut GameFiles,
    source: &Path,
    content: &Content,
    run: &Run<'_>,
) -> Result<(), AdapterError> {
    match content {
        Content::Place(relative) => place(game, files, source, relative),
        Content::Enable(Enabling { name, .. }) => enable(game, files, name, run),
    }
}

fn place(
    game: &Game<'_>,
    files: &mut GameFiles,
    source: &Path,
    relative: &Path,
) -> Result<(), AdapterError> {
    let (from, relative) = source_folder(
        source,
        relative,
        "a mod is a folder inside files/",
        "a mod that is not a folder",
    )?;
    let name = relative.file_name().unwrap_or_default();
    let destination = game.folder().join(name);
    stage_folder(game.target, game.id, files, from, destination, &game.load)
}

fn has(game: &Game<'_>, files: &GameFiles, name: &str) -> bool {
    let plain = Path::new(name)
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
        && Path::new(name).components().count() == 1;
    plain
        && (files
            .folders
            .iter()
            .any(|folder| folder.destination.file_name().is_some_and(|n| n == name))
            || game.folder().join(name).is_dir())
}

fn enable(
    game: &Game<'_>,
    files: &mut GameFiles,
    name: &str,
    run: &Run<'_>,
) -> Result<(), AdapterError> {
    if !has(game, files, name) {
        return Err(AdapterError::ContentNotFound {
            target: game.target.to_owned(),
            game: game.id.to_owned(),
            name: name.to_owned(),
        });
    }
    let Some(title) = game::decimal(game.id) else {
        return Err(Unsupported {
            what: "a game id other than a base title id",
        }
        .into());
    };
    let on_disk = match read_file(game.target, CONFIG, &game.config) {
        Ok(text) => Some(text),
        Err(AdapterError::NotFound { .. }) => None,
        Err(err) => return Err(err),
    };
    let staged = files
        .beside
        .iter()
        .find(|file| file.path == game.config)
        .map(|file| file.codec.render().to_owned())
        .or_else(|| run.staged(&game.config).map(str::to_owned));
    let Some(base) = staged.or_else(|| on_disk.clone()) else {
        return Ok(());
    };
    let text = addons::enable(&base, title, name)?;
    if text == base {
        return Ok(());
    }
    let codec = codec::open(Format::QtIni, CONFIG, &text)?;
    match files
        .beside
        .iter_mut()
        .find(|file| file.path == game.config)
    {
        Some(file) => file.codec = codec,
        None => files.beside.push(OpenFile {
            path: game.config.clone(),
            original: on_disk.unwrap_or_default(),
            codec,
        }),
    }
    Ok(())
}
