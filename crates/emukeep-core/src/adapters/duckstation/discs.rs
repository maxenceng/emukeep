use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::{discsets, ini};
use crate::adapters::AdapterError;
use crate::adapters::content::Unreadable;

pub(super) type DiscSets<'a> = &'a dyn Fn() -> Result<Arc<Vec<u8>>, Unreadable>;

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
