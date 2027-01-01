use std::collections::BTreeSet;

use super::name::without_disc_tag;
use crate::adapters::Gamelist;

pub(super) fn merged(
    text: &str,
    folder_game: &str,
    first: &str,
    moved: &BTreeSet<String>,
) -> Result<Option<String>, String> {
    let mut list = Gamelist::parse(text).map_err(|err| err.to_string())?;
    let games = list.games().map_err(|err| err.to_string())?;
    let has_folder_game = games.iter().any(|game| game.file() == Some(folder_game));
    let convert = (!has_folder_game && moved.contains(first))
        .then(|| games.iter().find(|game| game.file() == Some(first)))
        .flatten();
    let mut removed: Vec<usize> = games
        .iter()
        .filter(|game| game.file().is_some_and(|file| moved.contains(file)))
        .filter(|game| convert.is_none_or(|kept| kept.index != game.index))
        .map(|game| game.index)
        .collect();
    if convert.is_none() && removed.is_empty() {
        return Ok(None);
    }
    if let Some(game) = convert {
        let edit = |err: crate::adapters::AdapterError| err.to_string();
        list.set_path(game.index, &format!("./{folder_game}"))
            .map_err(edit)?;
        if let Some(name) = &game.name {
            list.set_name(game.index, &without_disc_tag(name))
                .map_err(edit)?;
        }
    }
    removed.sort_unstable_by(|a, b| b.cmp(a));
    for index in removed {
        list.remove(index).map_err(|err| err.to_string())?;
    }
    Ok(Some(list.text().to_owned()))
}

pub(super) fn split(text: &str, folder_game: &str, first: &str) -> Result<Option<String>, String> {
    let mut list = Gamelist::parse(text).map_err(|err| err.to_string())?;
    let games = list.games().map_err(|err| err.to_string())?;
    let Some(game) = games.iter().find(|game| game.file() == Some(folder_game)) else {
        return Ok(None);
    };
    list.set_path(game.index, &format!("./{first}"))
        .map_err(|err| err.to_string())?;
    Ok(Some(list.text().to_owned()))
}
