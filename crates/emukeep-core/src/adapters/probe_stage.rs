//! Staging the intent's native entries for a probe: the files a build will be given, opened from
//! the user's own and edited in memory with the words the installed version reads, by the staging
//! `apply` takes and judged by the rules it judges by. Nothing is written here: `check-update`
//! copies the staged files into its scratch, and reads each entry back from the build's own save.

use super::native_stage::{describe, stage_game, stage_global};
use super::{Adapter, GameFiles, Install, OpenFile, Run};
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
/// left to `apply`) in `install`'s files, by the staging `apply` takes, and judges them as `apply`
/// does before it writes: what the install cannot read ([`Adapter::check_entries`]) and what the
/// run as a whole would not do ([`Adapter::check_run`]) are refused here too. The reason, when
/// one is refused: a probe of a config `apply` would not write is no probe.
pub fn stage_for_probe(
    adapter: &dyn Adapter,
    install: &Install,
    entries: &[&NativeEntry],
) -> Result<StagedProbe, String> {
    let mut warnings = adapter.check_entries(install, entries).map_err(describe)?;
    let global: Vec<&NativeEntry> = entries
        .iter()
        .copied()
        .filter(|entry| entry.scope == Scope::Global)
        .collect();
    let staged_global = stage_global(adapter, install, &global)?;
    let global_written = staged_global.entries();
    warnings.extend(staged_global.warnings);
    let mut probed: Vec<ProbedEntry> = staged_global
        .written
        .iter()
        .filter_map(|written| Some(probed_entry(written.from?, &written.entry, None)))
        .collect();
    let (own_names, own): (Vec<String>, Vec<OpenFile>) = staged_global.files.into_iter().unzip();
    let mut games: Vec<(String, GameFiles)> = Vec::new();
    let mut game_names: Vec<Vec<String>> = Vec::new();
    for id in game_ids(entries) {
        let of_game: Vec<&NativeEntry> = entries
            .iter()
            .copied()
            .filter(|entry| matches!(&entry.scope, Scope::Game { id: game, .. } if *game == id))
            .collect();
        let game = stage_game(adapter, install, &id, &of_game, &global_written)?;
        warnings.extend(game.warnings);
        probed.extend(game.written.iter().filter_map(|written| {
            Some(probed_entry(
                written.from?,
                &written.entry,
                Some(id.clone()),
            ))
        }));
        let (names, files): (Vec<String>, Vec<OpenFile>) = game.files.into_iter().unzip();
        game_names.push(names);
        games.push((id, GameFiles::of(files)));
    }
    // `apply` judges the run with only the own files that change.
    let (changed, unchanged): (Vec<_>, Vec<_>) = own_names
        .into_iter()
        .zip(own)
        .partition(|(_, open)| open.changed());
    let (changed_names, changed): (Vec<String>, Vec<OpenFile>) = changed.into_iter().unzip();
    warnings.extend(
        adapter
            .check_run(
                install,
                &Run {
                    entries: &global_written,
                    own: &changed,
                    games: &games,
                },
            )
            .map_err(describe)?,
    );
    let mut files: Vec<StagedConfig> = changed_names
        .into_iter()
        .zip(changed)
        .chain(unchanged)
        .map(|(file, open)| StagedConfig {
            open,
            file,
            game: None,
        })
        .collect();
    for ((id, game), names) in games.into_iter().zip(game_names) {
        files.extend(
            names
                .into_iter()
                .zip(game.settings)
                .map(|(file, open)| StagedConfig {
                    open,
                    file,
                    game: Some(id.clone()),
                }),
        );
    }
    Ok(StagedProbe {
        files,
        entries: probed,
        warnings,
    })
}

fn probed_entry(entry: &NativeEntry, written: &NativeEntry, game: Option<String>) -> ProbedEntry {
    ProbedEntry {
        entry: entry.clone(),
        file: entry.key.file.clone(),
        game,
        written_key: written.key.clone(),
        written: written.setting.clone(),
    }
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
