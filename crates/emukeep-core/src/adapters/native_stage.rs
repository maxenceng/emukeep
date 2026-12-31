//! Staging the intent's native entries in one install's files, in memory: the one path `apply` and
//! `check-update` both take, so a rule an adapter adds reaches what is written and what is probed
//! alike. Global entries are translated for the install, given the copies the target keeps in a
//! second file (`mirror`) and edited into the target's own files; each game's are translated,
//! given what it takes from the global ones (`inherited`) and edited into the game's own files.
//! Nothing is saved here, and content, layouts and display profiles are the caller's.

use super::translate::translate_entries;
use super::{Adapter, AdapterError, GameSettings, Install, OpenFile, Unsupported};
use crate::intent::{NativeEntry, Setting};

/// An entry as the install is given it, and the intent's entry it comes from: `None` for a copy
/// the target needs besides (a mirrored or inherited entry), which is the other entry's.
pub struct Written<'a> {
    pub entry: NativeEntry,
    pub from: Option<&'a NativeEntry>,
}

/// The target's own files with the global entries in them.
pub struct GlobalStaged<'a> {
    /// Each file the entries are in, by logical name, in the order they first name it, changed
    /// or not.
    pub files: Vec<(String, OpenFile)>,
    /// The entries as written, in order, the mirrored copies after the entries they copy.
    pub written: Vec<Written<'a>>,
    pub warnings: Vec<String>,
}

impl GlobalStaged<'_> {
    /// The global entries as the install is given them, copies included: what a game inherits
    /// from and what [`Adapter::check_run`] judges.
    pub fn entries(&self) -> Vec<NativeEntry> {
        self.written
            .iter()
            .map(|written| written.entry.clone())
            .collect()
    }
}

/// One game's settings files with its entries in them.
pub struct GameStaged<'a> {
    /// Each settings file by logical name, in the order the entries first name them, or the one
    /// the target always has when there are none; changed or not.
    pub files: Vec<(String, OpenFile)>,
    /// The entries as written, what the game inherits first.
    pub written: Vec<Written<'a>>,
    pub warnings: Vec<String>,
}

/// Stages the target's global `entries` in `install`'s own files. The reason, when the install
/// cannot read an entry or a file is refused: the target is refused whole.
pub fn stage_global<'a>(
    adapter: &dyn Adapter,
    install: &Install,
    entries: &[&'a NativeEntry],
) -> Result<GlobalStaged<'a>, String> {
    let translated = translate_entries(adapter, install, entries)?;
    let mut warnings = translated.warnings;
    let mut written: Vec<Written<'a>> = translated
        .entries
        .into_iter()
        .zip(entries.iter().copied())
        .map(|(entry, from)| Written {
            entry,
            from: Some(from),
        })
        .collect();
    // What the target keeps in two files is written to both in one run.
    let plain: Vec<NativeEntry> = written.iter().map(|w| w.entry.clone()).collect();
    let mirrored = adapter.mirror(&plain).map_err(describe)?;
    warnings.extend(mirrored.warnings);
    written.extend(
        mirrored
            .entries
            .into_iter()
            .map(|entry| Written { entry, from: None }),
    );
    let mut files: Vec<(String, OpenFile)> = Vec::new();
    for item in &written {
        let file = &item.entry.key.file;
        let at = match files.iter().position(|(name, _)| name == file) {
            Some(at) => at,
            None => {
                files.push((file.clone(), adapter.open(install, file).map_err(describe)?));
                files.len() - 1
            }
        };
        edit(&mut files[at].1, &item.entry)?;
    }
    Ok(GlobalStaged {
        files,
        written,
        warnings,
    })
}

/// Stages game `id`'s own `entries` in its settings files, after what it inherits from `global`
/// (the global entries as the install is given them). The reason, when the install cannot read
/// an entry, the target has no per-game files, or a target with one file per game is given two.
pub fn stage_game<'a>(
    adapter: &dyn Adapter,
    install: &Install,
    id: &str,
    entries: &[&'a NativeEntry],
    global: &[NativeEntry],
) -> Result<GameStaged<'a>, String> {
    let translated = translate_entries(adapter, install, entries)?;
    // What the game's files take from the global entries comes first: the game's own win.
    let inherited = adapter.inherited(global, id, entries).map_err(describe)?;
    let mut warnings = translated.warnings;
    warnings.extend(inherited.warnings);
    let mut written: Vec<Written<'a>> = inherited
        .entries
        .into_iter()
        .map(|entry| Written { entry, from: None })
        .collect();
    written.extend(
        translated
            .entries
            .into_iter()
            .zip(entries.iter().copied())
            .map(|(entry, from)| Written {
                entry,
                from: Some(from),
            }),
    );
    let names = settings_files(adapter, id, &written)?;
    let mut files = Vec::new();
    for name in names {
        let open = adapter.open_game(install, id, &name).map_err(describe)?;
        files.push((name, open));
    }
    for item in &written {
        let (_, open) = files
            .iter_mut()
            .find(|(name, _)| *name == item.entry.key.file)
            .ok_or_else(|| {
                format!(
                    "{} cannot be written: its file was not opened",
                    item.entry.key
                )
            })?;
        edit(open, &item.entry)?;
    }
    Ok(GameStaged {
        files,
        written,
        warnings,
    })
}

fn edit(open: &mut OpenFile, entry: &NativeEntry) -> Result<(), String> {
    match &entry.setting {
        Setting::Set(value) => open.codec.set(&entry.key, value),
        Setting::Unset => open.codec.unset(&entry.key),
    }
    .map_err(|err| describe(err.into()))
}

/// The logical files a game's entries are in, in the order the entries first name them, or the
/// adapter's when there are none, as [`Adapter::game_settings`] says. A target whose games have
/// one settings file refuses entries in two.
fn settings_files(
    adapter: &dyn Adapter,
    id: &str,
    written: &[Written<'_>],
) -> Result<Vec<String>, String> {
    let mut files: Vec<String> = Vec::new();
    for item in written {
        if !files.contains(&item.entry.key.file) {
            files.push(item.entry.key.file.clone());
        }
    }
    match (adapter.game_settings(), files.len()) {
        (GameSettings::Several, _) | (_, 1) => Ok(files),
        (GameSettings::One(file), 0) => Ok(vec![file.to_owned()]),
        (GameSettings::None, 0) => Err(describe(
            Unsupported {
                what: "per-game files",
            }
            .into(),
        )),
        _ => {
            files.sort_unstable();
            Err(format!(
                "game `{id}` has entries in {}: a game has one settings file",
                files.join(" and ")
            ))
        }
    }
}

/// What an adapter's refusal says, with a file that is there and could not be read said so.
pub fn describe(err: AdapterError) -> String {
    match err {
        AdapterError::Io { path, message } => {
            format!("{} could not be read: {message}", path.display())
        }
        other => other.to_string(),
    }
}
