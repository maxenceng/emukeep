//! Ryubing's cheat files and the list of cheats that are on.
//!
//! A cheat file is `mods/contents/<title id>/cheats/<build id>.txt`, the build id being sixteen hex
//! digits (`ModLoader.QueryCheatsDir` skips any other `.txt`, `enabled.txt` among them). Its
//! lines are read trimmed: a line starting with `[` starts a cheat, must end with `]` and be at
//! least three characters long, and any other such line ends the file there, losing the cheat
//! before it too; the rest are instructions, and a cheat with none does not count. A cheat is called
//! `<name Cheat>` by Ryubing, and `cheats/enabled.txt` turns it on with a line of the build id in
//! upper case and that name (`TamperMachine` keys a cheat `{build id}-{name}`):
//! `0123456789ABCDEF-<Infinite HP Cheat>`. The intent decides which cheats are on, as Azahar's does: a
//! game with cheat content in the intent gets an `enabled.txt` of exactly the cheats it enables.

use std::fs;
use std::path::{Component, Path, PathBuf};

use super::mods::Game;
use crate::adapters::adapter::read_file;
use crate::adapters::content::{TextFile, stage_text};
use crate::adapters::{AdapterError, GameFiles, OpenFile, Unsupported};

/// The folder of a game's cheats under its mods.
pub(super) const FOLDER: &str = "cheats";

/// The list of cheats that are on.
const ENABLED: &str = "enabled.txt";

/// The cheat file name `file` is, as its build id in upper case, when it is one.
pub(super) fn build_id(file: &str) -> Option<String> {
    let (stem, extension) = file.rsplit_once('.')?;
    let id = stem.len() == 16 && stem.bytes().all(|b| b.is_ascii_hexdigit());
    (id && extension.eq_ignore_ascii_case("txt")).then(|| stem.to_ascii_uppercase())
}

/// The cheats Ryubing reads from `text`, by name: those before a malformed header, which ends it.
pub(super) fn names(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut name = "<default>".to_owned();
    let mut instructions = 0;
    // Ryubing's reader (`StreamReader`) skips a byte-order mark.
    for raw in text.strip_prefix('\u{feff}').unwrap_or(text).lines() {
        let line = raw.trim();
        if line.starts_with('[') {
            if !line.ends_with(']') || line.chars().count() < 3 {
                return found;
            }
            if instructions > 0 {
                found.push(name);
            }
            name = line[1..line.len() - 1].to_owned();
            instructions = 0;
        } else if !line.is_empty() {
            instructions += 1;
        }
    }
    if instructions > 0 {
        found.push(name);
    }
    found
}

/// The line of `enabled.txt` that turns the cheat `name` of a file for `build` on.
fn line(build: &str, name: &str) -> String {
    format!("{build}-<{name} Cheat>")
}

fn io_error(path: &Path, message: impl ToString) -> AdapterError {
    AdapterError::Io {
        path: path.to_owned(),
        message: message.to_string(),
    }
}

fn folder(game: &Game<'_>) -> Result<PathBuf, AdapterError> {
    Ok(game.location.game_mods(game.id)?.join(FOLDER))
}

/// Stages the `.txt` file `relative` of `files/` as the game's cheat file of that name, and starts
/// the list of cheats that are on. The file the game has is replaced, and two different files for
/// one destination are refused, as only one could be kept.
pub(super) fn place(
    game: &Game<'_>,
    files: &mut GameFiles,
    source: &Path,
    relative: &Path,
) -> Result<(), AdapterError> {
    let path = source.join(relative);
    let inside = relative
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    if !inside {
        return Err(io_error(&path, "a cheat file is a path inside files/"));
    }
    if !path.exists() {
        return Err(io_error(&path, "is not in files/"));
    }
    let name = path
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .unwrap_or_default()
        .to_owned();
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("txt"))
    {
        return Err(Unsupported {
            what: "content that is not a .txt cheat file or a folder",
        }
        .into());
    }
    let Some(build) = build_id(&name) else {
        return Err(AdapterError::ContentRefused {
            target: game.target.to_owned(),
            name: name.clone(),
            reason: "a cheat file is named after the build id of the game's executable, sixteen hex digits, then .txt: Ryubing reads no other .txt".to_owned(),
        });
    };
    let text = fs::read_to_string(&path).map_err(|err| io_error(&path, err))?;
    // Ryubing reads a build id in any case, so a file for this one is the one to replace.
    let held = files_of(game, files)?
        .into_iter()
        .map(|(held, _)| held)
        .find(|held| build_id(held).as_ref() == Some(&build));
    let destination = folder(game)?.join(held.unwrap_or(name));
    stage_text(game.target, game.id, files, path, &text, destination)?;
    begin(game, files)
}

/// Starts the game's `enabled.txt` as an empty list, unless the run has started it: what the
/// intent turns on is added to it.
fn begin(game: &Game<'_>, files: &mut GameFiles) -> Result<(), AdapterError> {
    let path = folder(game)?.join(ENABLED);
    if files.beside.iter().any(|file| file.path == path) {
        return Ok(());
    }
    let original = match read_file(game.target, ENABLED, &path) {
        Ok(text) => text,
        Err(AdapterError::NotFound { .. }) => String::new(),
        Err(err) => return Err(err),
    };
    files.beside.push(OpenFile {
        path: path.clone(),
        original,
        codec: Box::new(TextFile::edited(&path.display().to_string(), "")),
    });
    Ok(())
}

/// Every cheat file of the game with its text: those on disk, and those the run stages in their
/// place or beside them.
fn files_of(game: &Game<'_>, staged: &GameFiles) -> Result<Vec<(String, String)>, AdapterError> {
    let dir = folder(game)?;
    let mut all: Vec<(String, String)> = Vec::new();
    match fs::read_dir(&dir) {
        Ok(entries) => {
            for entry in entries {
                let entry = entry.map_err(|err| io_error(&dir, err))?;
                let name = entry.file_name().to_string_lossy().into_owned();
                if build_id(&name).is_some() {
                    let path = entry.path();
                    let bytes = fs::read(&path).map_err(|err| io_error(&path, err))?;
                    all.push((name, String::from_utf8_lossy(&bytes).into_owned()));
                }
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err(io_error(&dir, err)),
    }
    for file in &staged.beside {
        let name = file
            .path
            .file_name()
            .and_then(std::ffi::OsStr::to_str)
            .unwrap_or_default();
        if file.path.parent() == Some(dir.as_path()) && build_id(name).is_some() {
            all.retain(|(known, _)| known != name);
            all.push((name.to_owned(), file.codec.render().to_owned()));
        }
    }
    all.sort();
    Ok(all)
}

/// Whether a cheat file of the game, staged or on disk, has a cheat called `name`.
pub(super) fn has(game: &Game<'_>, files: &GameFiles, name: &str) -> Result<bool, AdapterError> {
    Ok(files_of(game, files)?
        .iter()
        .any(|(_, text)| names(text).iter().any(|cheat| cheat == name)))
}

/// Turns the cheat `name` on, in every cheat file of the game that has one of that name. `false`
/// when none has.
pub(super) fn enable(
    game: &Game<'_>,
    files: &mut GameFiles,
    name: &str,
) -> Result<bool, AdapterError> {
    let lines: Vec<String> = files_of(game, files)?
        .iter()
        .filter(|(_, text)| names(text).iter().any(|cheat| cheat == name))
        .filter_map(|(file, _)| build_id(file))
        .map(|build| line(&build, name))
        .collect();
    if lines.is_empty() {
        return Ok(false);
    }
    begin(game, files)?;
    let path = folder(game)?.join(ENABLED);
    if let Some(list) = files.beside.iter_mut().find(|file| file.path == path) {
        let mut text = list.codec.render().to_owned();
        for new in lines {
            if !text.lines().any(|held| held == new) {
                text.push_str(&new);
                text.push('\n');
            }
        }
        list.codec = Box::new(TextFile::edited(&path.display().to_string(), &text));
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_sixteen_hex_digits_and_txt_name_a_cheat_file() {
        assert_eq!(
            build_id("0123456789abcdef.txt").as_deref(),
            Some("0123456789ABCDEF")
        );
        assert_eq!(
            build_id("0123456789ABCDEF.TXT").as_deref(),
            Some("0123456789ABCDEF")
        );
        for other in [
            "enabled.txt",
            "0123456789abcde.txt",
            "0123456789abcdef0.txt",
            "0123456789abcdeg.txt",
            "0123456789abcdef.txt.bak",
            "0123456789abcdef",
            "0123456789abcdef.md",
        ] {
            assert_eq!(build_id(other), None, "{other}");
        }
    }

    #[test]
    fn a_cheat_is_a_name_with_instructions_and_code_before_a_name_is_the_default() {
        let text =
            "04000000 00000000 00000001\n[Infinite HP]\n 04000000 1 2 \n\n[Empty]\n[Moon]\n0\n";
        assert_eq!(names(text), ["<default>", "Infinite HP", "Moon"]);
        assert_eq!(
            names("\u{feff}[Infinite HP]\r\n0\r\n\r\n[Moon]\r\n0\r\n"),
            ["Infinite HP", "Moon"]
        );
        assert_eq!(names(""), Vec::<String>::new());
        assert_eq!(names("[Only]\n"), Vec::<String>::new());
    }

    #[test]
    fn a_malformed_header_ends_the_file_and_loses_the_cheat_before_it() {
        assert_eq!(names("[A]\n1\n[B]\n2\n[C\n3\n"), ["A"]);
        assert_eq!(names("[A]\n1\n[B\n2\n"), Vec::<String>::new());
        assert_eq!(names("[A]\n1\n[]\n2\n"), Vec::<String>::new());
        assert_eq!(names("[A]\n1\n[x] y\n2\n"), Vec::<String>::new());
        assert_eq!(names("[A]\n1\n  [B]  \n2\n"), ["A", "B"]);
    }

    #[test]
    fn a_line_of_the_enabled_list_has_the_upper_case_build_id_and_the_angled_name() {
        assert_eq!(
            line("0123456789ABCDEF", "Infinite HP"),
            "0123456789ABCDEF-<Infinite HP Cheat>"
        );
    }
}
