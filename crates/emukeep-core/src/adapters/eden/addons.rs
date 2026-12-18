//! Eden's list of disabled add-ons: `[DisabledAddOns]` of `qt-config.ini`, a Qt array of games
//! (`Config::SaveDisabledAddOnValues`), each with the title id in decimal and an array of the
//! names of its mods that are off:
//!
//! ```text
//! [DisabledAddOns]
//! size=1
//! 1\title_id\default=false
//! 1\title_id=72057594037993472
//! 1\disabled\size=2
//! 1\disabled\1\d\default=false
//! 1\disabled\1\d=First
//! 1\disabled\2\d\default=false
//! 1\disabled\2\d=Second
//! ```
//!
//! Eden loads every mod of a game unless it is on its list, so enabling a mod is taking its name
//! off. Arrays count from 1 and the indexes of what stays are made consecutive again.

use crate::adapters::codec::{self, Codec, CodecError, Format};
use crate::intent::{NativeKey, Value};

pub(super) const SECTION: &str = "DisabledAddOns";

fn key(name: &str) -> NativeKey {
    NativeKey::new(super::CONFIG, Some(SECTION), name)
}

fn text_of(value: Value) -> String {
    match value {
        Value::String(text) => text,
        Value::Integer(number) => number.to_string(),
        Value::Float(number) => number.to_string(),
        Value::Boolean(flag) => flag.to_string(),
    }
}

/// The names `title_id`'s entry lists as off, and the entry's index, when `text` has one.
fn listed(file: &dyn Codec, title_id: u64) -> Result<Option<(i64, Vec<String>)>, CodecError> {
    let Some(Value::Integer(games)) = file.get(&key("size"))? else {
        return Ok(None);
    };
    for game in 1..=games {
        let found = file.get(&key(&format!("{game}\\title_id")))?;
        if found != i64::try_from(title_id).ok().map(Value::Integer) {
            continue;
        }
        let Some(Value::Integer(count)) = file.get(&key(&format!("{game}\\disabled\\size")))?
        else {
            return Ok(Some((game, Vec::new())));
        };
        let mut names = Vec::new();
        for index in 1..=count {
            let name = file.get(&key(&format!("{game}\\disabled\\{index}\\d")))?;
            names.push(name.map(text_of).unwrap_or_default());
        }
        return Ok(Some((game, names)));
    }
    Ok(None)
}

/// `text` with `name` taken off the game's list, and the rest of the list and of the file as it
/// was. A name that is not on the list, and a game that has none, leave the text as it is.
pub(super) fn enable(text: &str, title_id: u64, name: &str) -> Result<String, CodecError> {
    let file = codec::open(Format::QtIni, super::CONFIG, text)?;
    let Some((game, names)) = listed(file.as_ref(), title_id)? else {
        return Ok(text.to_owned());
    };
    if !names.iter().any(|n| n == name) {
        return Ok(text.to_owned());
    }
    let keep: Vec<usize> = (0..names.len()).filter(|&i| names[i] != name).collect();
    Ok(renumbered(text, game, &keep))
}

/// `text` where game `game`'s disabled names are the ones at `keep` (0-based), in order, with
/// their lines kept as they were and numbered from 1.
fn renumbered(text: &str, game: i64, keep: &[usize]) -> String {
    let prefix = format!("{game}\\disabled\\");
    let mut out = String::new();
    let mut section = String::new();
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\r', '\n']);
        let trimmed = body.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed[1..trimmed.len() - 1].to_owned();
            out.push_str(line);
            continue;
        }
        let Some((name, value)) = body.split_once('=') else {
            out.push_str(line);
            continue;
        };
        let Some(rest) = name
            .trim()
            .strip_prefix(&prefix)
            .filter(|_| section == SECTION)
        else {
            out.push_str(line);
            continue;
        };
        let eol = &line[body.len()..];
        if rest == "size" {
            out.push_str(&format!("{prefix}size={}{eol}", keep.len()));
            continue;
        }
        // `<index>\d` or `<index>\d\default`: its index, one-based, as the list had it.
        let Some((index, tail)) = rest.split_once('\\') else {
            out.push_str(line);
            continue;
        };
        let old: Option<usize> = index.parse().ok();
        match old.and_then(|old| keep.iter().position(|&k| k + 1 == old)) {
            Some(new) => out.push_str(&format!("{prefix}{}\\{tail}={value}{eol}", new + 1)),
            None if old.is_none() => out.push_str(line),
            None => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether `name` is on the list of disabled add-ons `text` has for `title_id`.
    fn is_disabled(text: &str, title_id: u64, name: &str) -> Result<bool, CodecError> {
        let file = codec::open(Format::QtIni, crate::adapters::eden::CONFIG, text)?;
        Ok(listed(file.as_ref(), title_id)?
            .is_some_and(|(_, names)| names.iter().any(|n| n == name)))
    }

    const ID: u64 = 72_057_594_037_993_472;

    fn file(first: &[&str], second: &[&str]) -> String {
        let mut text = String::from("[Core]\na=1\n\n[DisabledAddOns]\nsize=2\n");
        for (game, (id, names)) in [(ID, first), (ID + 0x10000, second)]
            .into_iter()
            .enumerate()
        {
            let game = game + 1;
            text.push_str(&format!(
                "{game}\\title_id\\default=false\n{game}\\title_id={id}\n{game}\\disabled\\size={}\n",
                names.len()
            ));
            for (i, name) in names.iter().enumerate() {
                text.push_str(&format!(
                    "{game}\\disabled\\{n}\\d\\default=false\n{game}\\disabled\\{n}\\d={name}\n",
                    n = i + 1
                ));
            }
        }
        text.push_str("\n[Controls]\nb=2\n");
        text
    }

    #[test]
    fn a_name_is_taken_off_its_games_list_and_the_rest_is_kept_and_renumbered() {
        let before = file(&["A", "B", "C"], &["B", "X"]);
        let after = enable(&before, ID, "B").unwrap();
        assert_eq!(after, file(&["A", "C"], &["B", "X"]));
        assert!(!is_disabled(&after, ID, "B").unwrap());
        assert!(is_disabled(&after, ID, "C").unwrap());
        assert!(
            is_disabled(&after, ID + 0x10000, "B").unwrap(),
            "another game's list"
        );
    }

    #[test]
    fn the_last_name_leaves_an_empty_list_as_eden_writes_one() {
        assert_eq!(enable(&file(&["A"], &[]), ID, "A").unwrap(), file(&[], &[]));
    }

    #[test]
    fn a_name_not_on_the_list_and_a_game_with_no_entry_change_nothing() {
        let text = file(&["A"], &["B"]);
        assert_eq!(enable(&text, ID, "Z").unwrap(), text);
        assert_eq!(enable(&text, ID + 0x20000, "A").unwrap(), text);
        assert_eq!(enable("[Core]\na=1\n", ID, "A").unwrap(), "[Core]\na=1\n");
        assert_eq!(enable("", ID, "A").unwrap(), "");
    }

    #[test]
    fn a_quoted_name_is_read_as_the_name_and_its_line_is_kept() {
        let text = "[DisabledAddOns]\nsize=1\n1\\title_id=72057594037993472\n1\\disabled\\size=2\n1\\disabled\\1\\d=\"A, b\"\n1\\disabled\\2\\d=C\r\n";
        assert!(is_disabled(text, ID, "A, b").unwrap());
        assert_eq!(
            enable(text, ID, "C").unwrap(),
            "[DisabledAddOns]\nsize=1\n1\\title_id=72057594037993472\n1\\disabled\\size=1\n1\\disabled\\1\\d=\"A, b\"\n"
        );
    }

    #[test]
    fn a_file_the_codec_refuses_is_an_error() {
        assert!(enable("[A]\nstray\n", ID, "A").is_err());
    }
}
