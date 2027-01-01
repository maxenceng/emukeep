use std::fs;
use std::path::{Component, Path, PathBuf};

use super::TextFile;
use crate::adapters::{AdapterError, Earlier, GameFiles, OpenFile, Unsupported};

pub(in crate::adapters) struct Placement<'a> {
    pub target: &'a str,
    pub game: &'a str,
    pub extension: &'a str,
    pub other_extension: &'static str,
    pub patches: &'a Path,
    pub cheats: &'a Path,
    pub file_name: &'a str,
}

fn io_error(path: &Path, message: impl ToString) -> AdapterError {
    AdapterError::Io {
        path: path.to_owned(),
        message: message.to_string(),
    }
}

pub(in crate::adapters) fn place(
    placement: &Placement<'_>,
    files: &mut GameFiles,
    source: &Path,
    relative: &Path,
) -> Result<(), AdapterError> {
    let path = source.join(relative);
    let inside = relative
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    if !inside {
        return Err(io_error(&path, "a content file is a path inside files/"));
    }
    let wanted = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(placement.extension));
    if !wanted {
        return Err(Unsupported {
            what: placement.other_extension,
        }
        .into());
    }
    let text = fs::read_to_string(&path).map_err(|err| io_error(&path, err))?;
    let in_cheats = relative
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|parent| parent == "cheats");
    let folder = if in_cheats {
        placement.cheats
    } else {
        placement.patches
    };
    stage_text(
        placement.target,
        placement.game,
        files,
        path,
        &text,
        folder.join(placement.file_name),
    )
}

pub(in crate::adapters) fn stage_text(
    target: &str,
    game: &str,
    files: &mut GameFiles,
    source: PathBuf,
    text: &str,
    destination: PathBuf,
) -> Result<(), AdapterError> {
    stage_text_in(
        target,
        game,
        &mut files.beside,
        Some(&mut files.sources),
        source,
        text,
        destination,
    )
}

pub(in crate::adapters) fn stage_text_in(
    target: &str,
    game: &str,
    staged: &mut Vec<OpenFile>,
    sources: Option<&mut Vec<(PathBuf, PathBuf)>>,
    source: PathBuf,
    text: &str,
    destination: PathBuf,
) -> Result<(), AdapterError> {
    let original = match fs::read(&destination) {
        Ok(existing) => String::from_utf8_lossy(&existing).into_owned(),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(io_error(&destination, err)),
    };
    match staged.iter().find(|file| file.path == destination) {
        Some(known) if known.codec.render() == text => Ok(()),
        Some(_) => Err(AdapterError::ContentConflict {
            target: target.to_owned(),
            game: game.to_owned(),
            with: Box::new(Earlier::File(sources.and_then(|kept| {
                kept.iter()
                    .find(|(placed, _)| *placed == destination)
                    .map(|(_, first)| first.clone().into())
            }))),
            source,
            destination,
        }),
        None => {
            if let Some(kept) = sources {
                kept.push((destination.clone(), source));
            }
            staged.push(OpenFile {
                original,
                codec: Box::new(TextFile::new(&destination.display().to_string(), text)),
                path: destination,
            });
            Ok(())
        }
    }
}
