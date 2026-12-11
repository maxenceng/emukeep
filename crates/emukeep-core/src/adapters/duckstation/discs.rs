//! Whether a game's own settings file is the one DuckStation reads for it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::{discsets, ini};
use crate::adapters::AdapterError;
use crate::adapters::content::Unreadable;

/// The file of `game` in `folder`, when DuckStation reads it for the game: the game's own, but
/// for a later disc of a set, whose settings are the first disc's. A later disc has its own file
/// when the first disc's holds `[Main] UseSeparateConfigForDiscSet = true`. `discsets` reads what
/// the install says of the sets; a refusal names the first disc.
///
/// An install without a readable list is refused, as a later disc's settings would be written where
/// DuckStation does not look. That is every build before 9572 (August 2025), the first to ship
/// `discsets.yaml`: those had the sets in the game database, which is not read here.
pub(super) fn settings_file(
    target: &str,
    game: &str,
    folder: &Path,
    discsets: &dyn Fn() -> Result<Arc<Vec<u8>>, Unreadable>,
) -> Result<PathBuf, AdapterError> {
    let own = folder.join(format!("{game}.ini"));
    let yaml = discsets().map_err(|why| AdapterError::DiscSetsUnreadable {
        target: target.to_owned(),
        game: game.to_owned(),
        path: why.path,
        message: why.message,
    })?;
    let Some(first) = discsets::first_disc_of(&String::from_utf8_lossy(&yaml), game) else {
        return Ok(own);
    };
    let first_file = folder.join(format!("{first}.ini"));
    // A first disc's file that is not there, or not readable, asks for nothing.
    let text = std::fs::read(&first_file)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default();
    if ini::first(&text, "Main", "UseSeparateConfigForDiscSet").is_some_and(|v| ini::is_true(&v)) {
        Ok(own)
    } else {
        Err(AdapterError::LaterDisc {
            target: target.to_owned(),
            game: game.to_owned(),
            first,
        })
    }
}
