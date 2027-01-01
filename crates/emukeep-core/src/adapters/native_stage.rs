use super::translate::translate_entries;
use super::{Adapter, AdapterError, GameSettings, Install, OpenFile, Unsupported};
use crate::intent::{NativeEntry, Setting};

pub struct Written<'a> {
    pub entry: NativeEntry,
    pub from: Option<&'a NativeEntry>,
}

pub struct GlobalStaged<'a> {
    pub files: Vec<(String, OpenFile)>,
    pub written: Vec<Written<'a>>,
    pub warnings: Vec<String>,
}

impl GlobalStaged<'_> {
    pub fn entries(&self) -> Vec<NativeEntry> {
        self.written
            .iter()
            .map(|written| written.entry.clone())
            .collect()
    }
}

pub struct GameStaged<'a> {
    pub files: Vec<(String, OpenFile)>,
    pub written: Vec<Written<'a>>,
    pub warnings: Vec<String>,
}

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

pub fn stage_game<'a>(
    adapter: &dyn Adapter,
    install: &Install,
    id: &str,
    entries: &[&'a NativeEntry],
    global: &[NativeEntry],
) -> Result<GameStaged<'a>, String> {
    let translated = translate_entries(adapter, install, entries)?;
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

pub fn describe(err: AdapterError) -> String {
    match err {
        AdapterError::Io { path, message } => {
            format!("{} could not be read: {message}", path.display())
        }
        other => other.to_string(),
    }
}
