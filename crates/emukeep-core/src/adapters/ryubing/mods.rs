//! Placing and enabling Ryubing's mods. A mod is a folder under `mods/contents/<title id>/`, and
//! `ModLoader` loads every one of them unless the game's `games/<title id>/mods.json` lists it as
//! not enabled (`enabled = modData?.Enabled ?? true`, the entry told by its `path`, which is the
//! mod's folder as Ryubing spelled it). Placing a folder of `files/` for a game makes
//! `mods/contents/<title id>/<name>` hold exactly what the folder holds, and enabling takes the
//! mod off the disabled ones.

use std::path::{Path, PathBuf};

use super::cheats;
use super::installs::Location;
use crate::adapters::adapter::read_file;
use crate::adapters::codec::{self, CodecError, Format};
use crate::adapters::content::{source_folder, stage_folder};
use crate::adapters::{AdapterError, GameFiles, OpenFile};
use crate::intent::{NativeKey, Value};

/// What staging a game's mods needs of the install.
pub(super) struct Game<'a> {
    pub target: &'a str,
    pub id: &'a str,
    pub location: &'a Location,
}

/// Stages the folder `relative` of `files/` as a mod of the game, named as the folder is. A
/// folder the game has by that name that holds the same files is left alone.
pub(super) fn place(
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
    if is_cheats(name) {
        return Err(AdapterError::ContentRefused {
            target: game.target.to_owned(),
            name: relative.display().to_string(),
            reason: "a mod cannot be called cheats: Ryubing keeps the game's cheat files in the folder of that name, which the mod would replace; place each cheat's .txt file instead".to_owned(),
        });
    }
    let destination = game.location.game_mods(game.id)?.join(name);
    stage_folder(
        game.target,
        game.id,
        files,
        from,
        destination,
        &game.location.mods(),
    )
}

/// Whether a folder called `name` holds a game's cheats and not a mod, whatever its case.
fn is_cheats(name: &std::ffi::OsStr) -> bool {
    name.eq_ignore_ascii_case(cheats::FOLDER)
}

/// The folder of the mod `name` of the game: one staged in this run, or one on disk.
pub(super) fn folder_of(
    game: &Game<'_>,
    files: &GameFiles,
    name: &str,
) -> Result<Option<PathBuf>, AdapterError> {
    let plain = Path::new(name).components().count() == 1
        && Path::new(name)
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)));
    if !plain || is_cheats(name.as_ref()) {
        return Ok(None);
    }
    let staged = files
        .folders
        .iter()
        .chain(&files.held)
        .find(|folder| folder.destination.file_name().is_some_and(|n| n == name))
        .map(|folder| folder.destination.clone());
    if staged.is_some() {
        return Ok(staged);
    }
    let on_disk = game.location.game_mods(game.id)?.join(name);
    Ok(on_disk.is_dir().then_some(on_disk))
}

/// Turns the mod `name` on in the game's `mods.json`, which is staged beside the game's own
/// file, starting from what the run leaves there. `Ok(false)` when the game has no such mod.
pub(super) fn enable(
    game: &Game<'_>,
    files: &mut GameFiles,
    name: &str,
) -> Result<bool, AdapterError> {
    let Some(folder) = folder_of(game, files, name)? else {
        return Ok(false);
    };
    let path = game.location.mods_json(game.id);
    let staged = files
        .beside
        .iter()
        .find(|file| file.path == path)
        .map(|file| file.codec.render().to_owned());
    let on_disk = match read_file(game.target, "mods.json", &path) {
        Ok(text) => Some(text),
        Err(AdapterError::NotFound { .. }) => None,
        Err(err) => return Err(err),
    };
    let Some(base) = staged.or_else(|| on_disk.clone()) else {
        return Ok(true);
    };
    let text = turn_on(&base, &folder)?;
    if text == base {
        return Ok(true);
    }
    let codec = codec::open(Format::Json, "mods.json", &text)?;
    match files.beside.iter_mut().find(|file| file.path == path) {
        Some(file) => file.codec = codec,
        None => files.beside.push(OpenFile {
            path,
            original: on_disk.unwrap_or_default(),
            codec,
        }),
    }
    Ok(true)
}

/// `text`, a `mods.json`, with every entry for the mod at `folder` (or a mod inside it) turned on.
fn turn_on(text: &str, folder: &Path) -> Result<String, AdapterError> {
    let mut file = codec::open(Format::Json, "mods.json", text)?;
    // A file with no list of mods turns nothing off.
    if matches!(
        file.get(&NativeKey::new("mods.json", None, "mods")),
        Ok(None)
    ) {
        return Ok(text.to_owned());
    }
    // The codec refuses a path through an item past the end of a list, and takes one through an
    // object as not there: the loop below would have no end in an object.
    let past_the_end = NativeKey::new("mods.json", Some("mods/4294967295"), "path");
    if matches!(file.get(&past_the_end), Ok(None)) {
        return Err(CodecError::new("mods.json", "`mods` is not a list of mods").into());
    }
    let mut index = 0;
    loop {
        let section = format!("mods/{index}");
        let key = |name: &str| NativeKey::new("mods.json", Some(&section), name);
        // The list ends where it has no item: the codec refuses an item past the end.
        let Ok(path) = file.get(&key("path")) else {
            break;
        };
        index += 1;
        // An entry that does not say is off: Ryubing reads a missing `enabled` as false.
        let (Some(Value::String(path)), Ok(None | Some(Value::Boolean(false)))) =
            (path, file.get(&key("enabled")))
        else {
            continue;
        };
        if Path::new(&path).starts_with(folder) {
            file.set(&key("enabled"), &Value::Boolean(true))?;
        }
    }
    Ok(file.render().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOLDER: &str = "/c/mods/contents/01007300020fa000/Widescreen";

    fn mods(entries: &str) -> String {
        format!("{{\n  \"mods\": [\n{entries}\n  ]\n}}\n")
    }

    fn entry(path: &str, enabled: bool) -> String {
        format!(
            "    {{\n      \"name\": \"x\",\n      \"path\": \"{path}\",\n      \"enabled\": {enabled}\n    }}"
        )
    }

    #[test]
    fn a_disabled_entry_for_the_mod_is_turned_on_and_nothing_else_changes() {
        let other = entry("/c/mods/contents/01007300020fa000/Other", false);
        let before = mods(&format!("{},\n{}", entry(FOLDER, false), other));
        let after = turn_on(&before, Path::new(FOLDER)).expect("turned on");
        assert_eq!(after, mods(&format!("{},\n{}", entry(FOLDER, true), other)));
    }

    #[test]
    fn an_entry_that_is_on_a_file_without_mods_and_another_mod_change_nothing() {
        let on = mods(&entry(FOLDER, true));
        assert_eq!(turn_on(&on, Path::new(FOLDER)).expect("same"), on);
        assert_eq!(turn_on("{}", Path::new(FOLDER)).expect("same"), "{}");
        let empty = mods("");
        assert_eq!(turn_on(&empty, Path::new(FOLDER)).expect("same"), empty);
        let off = mods(&entry(
            "/c/mods/contents/01007300020fa000/Widescreen2",
            false,
        ));
        assert_eq!(turn_on(&off, Path::new(FOLDER)).expect("same"), off);
    }

    #[test]
    fn an_entry_that_does_not_say_whether_it_is_on_is_turned_on() {
        let before = format!("{{\"mods\": [{{\"path\": \"{FOLDER}\"}}]}}");
        let after = turn_on(&before, Path::new(FOLDER)).expect("turned on");
        let file = codec::open(Format::Json, "mods.json", &after).expect("JSON");
        assert_eq!(
            file.get(&NativeKey::new("mods.json", Some("mods/0"), "enabled")),
            Ok(Some(Value::Boolean(true)))
        );
    }

    #[test]
    fn mods_that_are_no_list_are_refused() {
        for text in ["{\"mods\": {}}", "{\"mods\": {\"a\": 1}}"] {
            let err = turn_on(text, Path::new(FOLDER)).expect_err(text);
            assert!(err.to_string().contains("not a list"), "{err}");
        }
    }

    #[test]
    fn an_entry_for_a_folder_inside_the_mod_is_the_mods() {
        let inner = format!("{FOLDER}/sub");
        let before = mods(&entry(&inner, false));
        assert_eq!(
            turn_on(&before, Path::new(FOLDER)).expect("on"),
            mods(&entry(&inner, true))
        );
    }
}
