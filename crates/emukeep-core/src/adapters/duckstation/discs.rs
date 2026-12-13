//! Whether a game's own settings file is the one DuckStation reads for it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::{discsets, ini};
use crate::adapters::AdapterError;
use crate::adapters::content::Unreadable;

/// What the install says of the sets: its `discsets.yaml`, read on demand.
pub(super) type DiscSets<'a> = &'a dyn Fn() -> Result<Arc<Vec<u8>>, Unreadable>;

/// The first disc of the set `game` is a later disc of; `None` for a first disc or a game in no
/// set.
///
/// An install without a readable list is refused, as a later disc's settings would be written where
/// DuckStation does not look. That is every build before 9572 (August 2025), the first to ship
/// `discsets.yaml`: those had the sets in the game database, which is not read here.
pub(super) fn first_disc(
    target: &str,
    game: &str,
    discsets: DiscSets<'_>,
) -> Result<Option<String>, AdapterError> {
    let yaml = discsets().map_err(|why| AdapterError::DiscSetsUnreadable {
        target: target.to_owned(),
        game: game.to_owned(),
        path: why.path,
        message: why.message,
    })?;
    Ok(discsets::first_disc_of(
        &String::from_utf8_lossy(&yaml),
        game,
    ))
}

/// The file of `game` in `folder`, when DuckStation reads it for the game: the game's own, but
/// for a later disc of a set, whose settings are the first disc's. A later disc has its own file
/// when the first disc's holds `[Main] UseSeparateConfigForDiscSet = true`; `text` reads that
/// file, from disk or as a run leaves it. A refusal names the first disc.
pub(super) fn settings_file(
    target: &str,
    game: &str,
    folder: &Path,
    discsets: DiscSets<'_>,
    text: &dyn Fn(&Path) -> String,
) -> Result<PathBuf, AdapterError> {
    let own = folder.join(format!("{game}.ini"));
    let Some(first) = first_disc(target, game, discsets)? else {
        return Ok(own);
    };
    // A first disc's file that is not there, or not readable, asks for nothing.
    let first_text = text(&folder.join(format!("{first}.ini")));
    if ini::first(&first_text, "Main", "UseSeparateConfigForDiscSet")
        .is_some_and(|v| ini::is_true(&v))
    {
        Ok(own)
    } else {
        Err(AdapterError::LaterDisc {
            target: target.to_owned(),
            game: game.to_owned(),
            first,
        })
    }
}
