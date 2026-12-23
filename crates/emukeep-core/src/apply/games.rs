//! Staging the games of a target: each game's own settings file and the content placed for it,
//! judged together as one run.

use super::Change;
use super::stage::{Expected, Reopen, describe};

use std::path::PathBuf;

use crate::adapters::{Adapter, GameFiles, Install, OpenFile, Run, stage_game};
use crate::intent::{Content, ContentRef, Intent, NativeEntry, Scope};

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
        // The one staging `check-update` takes too.
        let game = stage_game(adapter, install, &id, &entries, global)?;
        let names: Vec<String> = game.files.iter().map(|(name, _)| name.clone()).collect();
        let entries: Vec<NativeEntry> = game.written.into_iter().map(|w| w.entry).collect();
        let game_warnings = game.warnings;
        let mut files = GameFiles::of(game.files.into_iter().map(|(_, open)| open).collect());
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
        for warning in game_warnings.into_iter().chain(found) {
            if !warnings.contains(&warning) {
                warnings.push(warning);
            }
        }
        games.push((id, files));
    }
    let judged = adapter
        .check_run(
            install,
            &Run {
                entries: global,
                own,
                games: &games,
            },
        )
        .map_err(describe)?;
    for warning in judged {
        if !warnings.contains(&warning) {
            warnings.push(warning);
        }
    }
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
