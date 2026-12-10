//! Placing and enabling Gecko and Action Replay codes in a game's file.

use std::fs;
use std::path::{Component, Path};

use super::codes;
use super::installs::Found;
use crate::adapters::codec::{self, Format};
use crate::adapters::{AdapterError, OpenFile};
use crate::intent::Content;

/// Applies `content` to the game's open `file`. `game` has been checked to be a Game ID.
pub(super) fn stage(
    target: &str,
    found: &Found,
    game: &str,
    file: &mut OpenFile,
    files: &Path,
    content: &Content,
) -> Result<(), AdapterError> {
    let text = match content {
        Content::Place(relative) => codes::place(file.codec.render(), &fragment(files, relative)?),
        Content::Enable(name) => {
            let own = file.codec.render().to_owned();
            let defined_in = codes::code_section(&own, name)
                .or_else(|| shipped_section(found, game, name))
                .ok_or_else(|| AdapterError::ContentNotFound {
                    target: target.to_owned(),
                    game: game.to_owned(),
                    name: name.clone(),
                })?;
            let enabled = codes::SECTIONS
                .iter()
                .find(|(defined, _)| *defined == defined_in)
                .map_or(defined_in, |(_, enabled)| enabled);
            codes::enable(&own, enabled, name)
        }
    };
    file.codec = codec::open(Format::Ini, &file.path.display().to_string(), &text)?;
    Ok(())
}

/// The fragment `relative` names under `files/`.
fn fragment(files: &Path, relative: &Path) -> Result<String, AdapterError> {
    let path = files.join(relative);
    let inside = relative
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    let io = |message: String| AdapterError::Io {
        path: path.clone(),
        message,
    };
    if !inside {
        return Err(io("a content file is a path inside files/".to_owned()));
    }
    fs::read_to_string(&path).map_err(|err| io(err.to_string()))
}

/// The section that defines `name` among the `GameSettings` Dolphin ships for `game`: its own
/// file, its 3-character prefix and its revisions.
fn shipped_section(found: &Found, game: &str, name: &str) -> Option<&'static str> {
    let dir = found.sys_game_settings.as_ref()?;
    let prefix = game.get(..3)?;
    let mut candidates: Vec<_> = fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|file| {
            let stem = file.strip_suffix(".ini").unwrap_or("");
            stem == game
                || stem == prefix
                || stem
                    .strip_prefix(game)
                    .and_then(|rest| rest.strip_prefix('r'))
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
        .collect();
    candidates.sort();
    candidates
        .iter()
        .find_map(|file| codes::code_section(&fs::read_to_string(dir.join(file)).ok()?, name))
}
