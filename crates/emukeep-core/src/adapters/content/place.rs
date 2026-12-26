use std::fs;
use std::path::{Component, Path, PathBuf};

use super::TextFile;
use crate::adapters::{AdapterError, Earlier, GameFiles, OpenFile, Unsupported};

/// Where a game's content file goes, and what an adapter accepts as one.
pub(in crate::adapters) struct Placement<'a> {
    pub target: &'a str,
    pub game: &'a str,
    /// The extension a content file has, without the dot, in any case.
    pub extension: &'a str,
    /// What is refused when a file has another extension.
    pub other_extension: &'static str,
    pub patches: &'a Path,
    pub cheats: &'a Path,
    /// What the file is called in either folder.
    pub file_name: &'a str,
}

fn io_error(path: &Path, message: impl ToString) -> AdapterError {
    AdapterError::Io {
        path: path.to_owned(),
        message: message.to_string(),
    }
}

/// Stages the file `relative` of `source` (the intent's `files/`) as the game's content file, in
/// the cheats folder when its parent folder is called `cheats` and in the patches folder
/// otherwise. The file the game has there is replaced, so a file corrected in `files/` reaches
/// the emulator: merging by name would keep the old one, and a second file beside it would be
/// applied as well. For the same reason two different files placed at one destination are
/// refused: only one of them could be kept.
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

/// Stages `text`, read from `source` in the intent's `files/`, as the file at `destination`. A
/// file the run already stages there with other text is a conflict: only one could be kept.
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

/// [`stage_text`] among the files `staged`, which a placement that no game owns has no `GameFiles`
/// for: `sources` says where each was read from when it is kept, and `game` is empty then.
pub(in crate::adapters) fn stage_text_in(
    target: &str,
    game: &str,
    staged: &mut Vec<OpenFile>,
    sources: Option<&mut Vec<(PathBuf, PathBuf)>>,
    source: PathBuf,
    text: &str,
    destination: PathBuf,
) -> Result<(), AdapterError> {
    // Only compared with what replaces it, so a file that is not UTF-8 is still replaced.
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
