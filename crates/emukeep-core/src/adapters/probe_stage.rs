//! Staging the intent's native entries for a probe: the files a build will be given, opened from
//! the user's own and edited in memory with the words the installed version reads. Nothing is
//! written here and nothing is checked beyond what editing refuses: `check-update` copies the
//! staged files into its scratch, and reads each entry back from the build's own save.

use super::translate::translate_entries;
use super::{Adapter, AdapterError, GameSettings, Install, OpenFile};
use crate::intent::{NativeEntry, NativeKey, Scope, Setting};

/// One settings file a probe copies, with the entries staged in it.
pub struct StagedConfig {
    /// The file as the user has it (its `path`), with the entries set in its codec.
    pub open: OpenFile,
    /// The logical file's name.
    pub file: String,
    /// The game it is the file of, by native id; `None` for the target's own.
    pub game: Option<String>,
}

/// One entry of the intent, as the probe judges it.
#[derive(Debug, Clone, PartialEq)]
pub struct ProbedEntry {
    /// The entry as the intent writes it.
    pub entry: NativeEntry,
    /// The logical file it is staged in, and the game whose file that is.
    pub file: String,
    pub game: Option<String>,
    /// The key and the setting as the installed version reads them: a renamed key under its
    /// installed name, an enum's name as its stored value.
    pub written_key: NativeKey,
    pub written: Setting,
}

/// What a probe starts from.
pub struct StagedProbe {
    pub files: Vec<StagedConfig>,
    pub entries: Vec<ProbedEntry>,
    /// What the adapter found to say and the probe goes on despite.
    pub warnings: Vec<String>,
}

/// Stages the global and per-game entries of `entries` (a profile's are machine-specific, and
/// left to `apply`) in `install`'s files. The reason, when the installed version cannot read an
/// entry or a file is refused: a probe of a config that could not be written is no probe.
pub fn stage_for_probe(
    adapter: &dyn Adapter,
    install: &Install,
    entries: &[&NativeEntry],
) -> Result<StagedProbe, String> {
    let global: Vec<&NativeEntry> = entries
        .iter()
        .copied()
        .filter(|entry| entry.scope == Scope::Global)
        .collect();
    let translated = translate_entries(adapter, install, &global)?;
    let global_written = translated.entries;
    let mut staged = StagedProbe {
        files: Vec::new(),
        entries: Vec::new(),
        warnings: translated.warnings,
    };
    for (entry, written) in global.iter().zip(&global_written) {
        let at = global_file(adapter, install, &mut staged.files, &written.key.file)?;
        edit(&mut staged.files[at].open, written)?;
        staged.entries.push(probed(entry, written, None));
    }
    // What the target keeps in two files is given to the build in both, as `apply` writes it; the
    // copy is the entry's, so only the entry is judged.
    let mirrored = adapter.mirror(&global_written).map_err(describe)?;
    staged.warnings.extend(mirrored.warnings);
    for copy in &mirrored.entries {
        let at = global_file(adapter, install, &mut staged.files, &copy.key.file)?;
        edit(&mut staged.files[at].open, copy)?;
    }
    for id in game_ids(entries) {
        let own: Vec<&NativeEntry> = entries
            .iter()
            .copied()
            .filter(|entry| matches!(&entry.scope, Scope::Game { id: game, .. } if *game == id))
            .collect();
        let translated = translate_entries(adapter, install, &own)?;
        staged.warnings.extend(translated.warnings);
        let inherited = adapter
            .inherited(&global_written, &id, &own)
            .map_err(describe)?;
        staged.warnings.extend(inherited.warnings);
        let mut wanted: Vec<(NativeEntry, Option<&NativeEntry>)> = inherited
            .entries
            .into_iter()
            .map(|entry| (entry, None))
            .collect();
        wanted.extend(
            translated
                .entries
                .into_iter()
                .zip(own.iter().copied().map(Some)),
        );
        let names = settings_files(adapter, &id, &wanted)?;
        let mut opened = Vec::new();
        for file in &names {
            opened.push(StagedConfig {
                open: adapter.open_game(install, &id, file).map_err(describe)?,
                file: file.clone(),
                game: Some(id.clone()),
            });
        }
        for (written, intent) in &wanted {
            let at = names
                .iter()
                .position(|file| *file == written.key.file)
                .expect("every entry's file was opened");
            edit(&mut opened[at].open, written)?;
            if let Some(intent) = intent {
                staged
                    .entries
                    .push(probed(intent, written, Some(id.clone())));
            }
        }
        staged.files.extend(opened);
    }
    Ok(staged)
}

/// Where the target's own `file` is among `files`, opened when it is not yet.
fn global_file(
    adapter: &dyn Adapter,
    install: &Install,
    files: &mut Vec<StagedConfig>,
    file: &str,
) -> Result<usize, String> {
    if let Some(at) = files
        .iter()
        .position(|f| f.game.is_none() && f.file == file)
    {
        return Ok(at);
    }
    files.push(StagedConfig {
        open: adapter.open(install, file).map_err(describe)?,
        file: file.to_owned(),
        game: None,
    });
    Ok(files.len() - 1)
}

fn probed(entry: &NativeEntry, written: &NativeEntry, game: Option<String>) -> ProbedEntry {
    ProbedEntry {
        entry: entry.clone(),
        file: entry.key.file.clone(),
        game,
        written_key: written.key.clone(),
        written: written.setting.clone(),
    }
}

fn edit(open: &mut OpenFile, entry: &NativeEntry) -> Result<(), String> {
    match &entry.setting {
        Setting::Set(value) => open.codec.set(&entry.key, value),
        Setting::Unset => open.codec.unset(&entry.key),
    }
    .map_err(|err| describe(err.into()))
}

/// The native ids of the games `entries` name, once each, in order.
fn game_ids(entries: &[&NativeEntry]) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for entry in entries {
        if let Scope::Game { id, .. } = &entry.scope
            && !ids.contains(id)
        {
            ids.push(id.clone());
        }
    }
    ids
}

/// The logical files a game's entries are in, in the order the entries first name them. A target
/// whose games have one settings file refuses entries in two.
fn settings_files(
    adapter: &dyn Adapter,
    id: &str,
    wanted: &[(NativeEntry, Option<&NativeEntry>)],
) -> Result<Vec<String>, String> {
    let mut files: Vec<String> = Vec::new();
    for (entry, _) in wanted {
        if !files.contains(&entry.key.file) {
            files.push(entry.key.file.clone());
        }
    }
    match (adapter.game_settings(), files.len()) {
        (GameSettings::Several, _) | (_, 1) => Ok(files),
        (GameSettings::One(file), 0) => Ok(vec![file.to_owned()]),
        (GameSettings::None, 0) => Err("the target has no per-game files".to_owned()),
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
fn describe(err: AdapterError) -> String {
    match err {
        AdapterError::Io { path, message } => {
            format!("{} could not be read: {message}", path.display())
        }
        other => other.to_string(),
    }
}
