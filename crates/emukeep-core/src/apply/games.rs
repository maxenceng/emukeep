//! Staging the games of a target: each game's own settings file and the content placed for it,
//! judged together as one run.

use super::Change;
use super::stage::{Expected, Reopen, describe};
use super::translate;
use std::path::PathBuf;

use crate::adapters::{Adapter, GameFiles, Install, OpenFile, Run, Unsupported};
use crate::intent::{Content, ContentRef, Intent, NativeEntry, Scope, Setting};

/// The games of a target staged in one install.
pub(super) struct StagedGames {
    pub games: Vec<(String, GameFiles)>,
    /// What each game's settings file must read back as.
    pub expected: Vec<Expected>,
    /// The content each game gained.
    pub content: Vec<Change>,
    /// What the games' content found and the run goes on despite.
    pub warnings: Vec<String>,
}

/// The games of `name` staged in `install`, by native id in the order the intent first names
/// them, and what their settings files must read back as. `own` is what was staged of the
/// target's own files, which a game's rule may read. The reason, when the adapter refuses a
/// game or the run as a whole.
pub(super) fn stage(
    adapter: &dyn Adapter,
    intent: &Intent,
    name: &str,
    install: &Install,
    own: &[OpenFile],
    global: &[NativeEntry],
) -> Result<StagedGames, String> {
    let mut games: Vec<(String, GameFiles)> = Vec::new();
    let mut expected = Vec::new();
    let mut changes = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    for id in game_ids(intent, name) {
        let entries: Vec<&NativeEntry> = intent
            .entries()
            .iter()
            .filter(|e| {
                e.target == name && matches!(&e.scope, Scope::Game { id: game, .. } if *game == id)
            })
            .collect();
        let mut translated = translate::entries(adapter, install, &entries)?;
        // What the game's files take from the global entries comes first: the game's own win.
        let inherited = adapter.inherited(global, &id, &entries).map_err(describe)?;
        let mut entries = inherited.entries;
        entries.append(&mut translated.entries);
        translated.warnings.extend(inherited.warnings);
        let names = settings_files(adapter, &id, &entries.iter().collect::<Vec<_>>())?;
        let mut opened = Vec::new();
        for file in &names {
            opened.push(adapter.open_game(install, &id, file).map_err(describe)?);
        }
        let mut files = GameFiles::of(opened);
        for entry in &entries {
            let at = names
                .iter()
                .position(|file| *file == entry.key.file)
                .expect("every entry's file was opened");
            let codec = &mut files.settings[at].codec;
            let edited = match &entry.setting {
                Setting::Set(value) => codec.set(&entry.key, value),
                Setting::Unset => codec.unset(&entry.key),
            };
            edited.map_err(|err| describe(err.into()))?;
        }
        let mut gains = Vec::new();
        for content in contents(intent, name, &id) {
            let run = Run {
                entries: global,
                own,
                games: &games,
            };
            let before = snapshot(&files);
            adapter
                .stage_content(install, &id, &mut files, &intent.files_dir(), content, &run)
                .map_err(describe)?;
            gains.extend(gained(&id, content, &before, &snapshot(&files)));
        }
        // Placing may change a file that enabling then brings back to what the disk holds.
        let saved = snapshot(&files);
        changes.extend(
            gains
                .into_iter()
                .filter(|gain| saved.iter().any(|(path, _)| gain.paths.contains(path)))
                .map(|gain| gain.change),
        );
        for (file, open) in names.iter().zip(&files.settings) {
            let keys: Vec<_> = entries
                .iter()
                .filter(|e| e.key.file == *file)
                .map(|e| e.key.clone())
                .collect();
            if !keys.is_empty() {
                expected.push(Expected {
                    reopen: Reopen::Game {
                        id: id.clone(),
                        file: file.clone(),
                    },
                    path: open.path.clone(),
                    keys,
                });
            }
        }
        let found = std::mem::take(&mut files.warnings);
        for warning in translated.warnings.into_iter().chain(found) {
            if !warnings.contains(&warning) {
                warnings.push(warning);
            }
        }
        games.push((id, files));
    }
    adapter
        .check_run(
            install,
            &Run {
                entries: global,
                own,
                games: &games,
            },
        )
        .map_err(describe)?;
    Ok(StagedGames {
        games,
        expected,
        content: changes,
        warnings,
    })
}

/// The native ids of the games `name` has entries or content for, once each, in order.
fn game_ids(intent: &Intent, name: &str) -> Vec<String> {
    let scopes = intent
        .entries()
        .iter()
        .filter(|e| e.target == name)
        .map(|e| &e.scope)
        .chain(
            intent
                .content()
                .iter()
                .filter(|c| c.target == name)
                .map(|c| &c.scope),
        );
    let mut ids: Vec<String> = Vec::new();
    for scope in scopes {
        if let Scope::Game { id, .. } = scope
            && !ids.contains(id)
        {
            ids.push(id.clone());
        }
    }
    ids
}

/// The content of game `id`, a file to place before any name to turn on, so that a name may be
/// in a file placed in the same run: enabling sees what was staged before it and nothing later.
fn contents<'a>(intent: &'a Intent, name: &str, id: &str) -> Vec<&'a Content> {
    let own: Vec<&ContentRef> = intent
        .content()
        .iter()
        .filter(|c| {
            c.target == name && matches!(&c.scope, Scope::Game { id: game, .. } if game == id)
        })
        .collect();
    let (places, enables): (Vec<_>, Vec<_>) = own
        .into_iter()
        .partition(|c| matches!(c.content, Content::Place(_)));
    places
        .into_iter()
        .chain(enables)
        .map(|c| &c.content)
        .collect()
}

/// The logical files a game's entries are in, in the order the entries first name them, or the
/// adapter's when there are none. A target whose games have one settings file refuses entries in
/// two; one that keeps several ([`Adapter::several_game_files`]) opens each, and a game of it with
/// no entries opens none.
fn settings_files(
    adapter: &dyn Adapter,
    id: &str,
    entries: &[&NativeEntry],
) -> Result<Vec<String>, String> {
    let mut files: Vec<String> = Vec::new();
    for entry in entries {
        if !files.contains(&entry.key.file) {
            files.push(entry.key.file.clone());
        }
    }
    match files.len() {
        0 if adapter.several_game_files() => Ok(files),
        0 => adapter
            .game_settings()
            .map(|file| vec![file.to_owned()])
            .ok_or_else(|| {
                describe(
                    Unsupported {
                        what: "per-game files",
                    }
                    .into(),
                )
            }),
        1 => Ok(files),
        _ if adapter.several_game_files() => Ok(files),
        _ => {
            files.sort_unstable();
            Err(format!(
                "game `{id}` has entries in {}: a game has one settings file",
                files.join(" and ")
            ))
        }
    }
}

/// What a game's files will hold: each file that is saved with its text, and each folder
/// placed, which has no text.
fn snapshot(files: &GameFiles) -> Vec<(PathBuf, String)> {
    files
        .changed()
        .map(|file| (file.path.clone(), file.codec.render().to_owned()))
        .chain(
            files
                .folders
                .iter()
                .map(|folder| (folder.destination.clone(), String::new())),
        )
        .collect()
}

/// A change one content made, and the files and folders it made it in.
struct Gain {
    change: Change,
    paths: Vec<PathBuf>,
}

/// What staging `content` added to a game's files: each file placed that is new or differs, or the
/// name turned on when the settings changed.
fn gained(
    id: &str,
    content: &Content,
    before: &[(PathBuf, String)],
    after: &[(PathBuf, String)],
) -> Vec<Gain> {
    match content {
        Content::Place(_) => after
            .iter()
            .filter(|file| !before.contains(file))
            .map(|(path, _)| Gain {
                change: Change::Placed { path: path.clone() },
                paths: vec![path.clone()],
            })
            .collect(),
        Content::Enable(enabling) if before != after => vec![Gain {
            change: Change::Enabled {
                game: id.to_owned(),
                name: enabling.name.clone(),
            },
            paths: before
                .iter()
                .filter(|file| !after.contains(file))
                .chain(after.iter().filter(|file| !before.contains(file)))
                .map(|(path, _)| path.clone())
                .collect(),
        }],
        Content::Enable(_) => Vec::new(),
    }
}
