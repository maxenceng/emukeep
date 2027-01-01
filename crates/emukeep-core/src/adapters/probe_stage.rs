use super::native_stage::{describe, stage_game, stage_global};
use super::{Adapter, GameFiles, Install, OpenFile, Run};
use crate::intent::{NativeEntry, NativeKey, Scope, Setting};

pub struct StagedConfig {
    pub open: OpenFile,
    pub file: String,
    pub game: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProbedEntry {
    pub entry: NativeEntry,
    pub file: String,
    pub game: Option<String>,
    pub written_key: NativeKey,
    pub written: Setting,
}

pub struct StagedProbe {
    pub files: Vec<StagedConfig>,
    pub entries: Vec<ProbedEntry>,
    pub warnings: Vec<String>,
}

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
