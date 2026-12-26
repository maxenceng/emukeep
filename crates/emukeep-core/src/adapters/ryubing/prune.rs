//! Ryubing's per-game files for `prune`.
//!
//! Ryubing loads `games/<title id>/Config.json` whole in place of the global `Config.json`, and a
//! key it lacks reads as 0, false or null (`ConfigurationFileFormat.TryLoad`,
//! `ConfigurationState.Load`). A key of it is therefore never removed on its own: removing one
//! changes the game's setting to the C# default and not to the global value. The file is judged
//! whole, and goes only when it holds exactly what the global config holds.

use super::{AdapterError, CONFIG, Install, RyubingAdapter};
use crate::adapters::codec::{self, Format};
use crate::adapters::prune::{same_settings, text_if_there};
use crate::adapters::{GameFile, OpenFile, PerGame, Reach, Reading, Whole};

impl RyubingAdapter {
    pub(super) fn prune_files(&self, install: &Install) -> Result<Option<PerGame>, AdapterError> {
        let Some(location) = self.location(install) else {
            return Ok(None);
        };
        let global_path = location.files().remove(CONFIG);
        let global = match global_path {
            Some(ref path) => text_if_there(&self.name, CONFIG, path)?
                .map(|text| {
                    codec::open(Format::Json, CONFIG, &text).map(|file| (path.clone(), file))
                })
                .transpose()?,
            None => None,
        };
        let mut found = PerGame::default();
        let games = location.games();
        let folders = std::fs::read_dir(&games).map(|entries| {
            let mut dirs: Vec<_> = entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.is_dir())
                .collect();
            dirs.sort();
            dirs
        });
        let folders = match folders {
            Ok(folders) => folders,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(err) => {
                return Err(AdapterError::Io {
                    path: games,
                    message: err.to_string(),
                });
            }
        };
        for folder in folders {
            let Some(id) = folder
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::to_owned)
            else {
                continue;
            };
            let path = folder.join(CONFIG);
            let Some(text) = text_if_there(&self.name, CONFIG, &path)? else {
                continue;
            };
            let file = match codec::open(Format::Json, CONFIG, &text) {
                Ok(file) => file,
                Err(err) => {
                    found.warnings.push(format!(
                        "{} left alone, it cannot be read: {err}",
                        path.display()
                    ));
                    continue;
                }
            };
            let reading = match &global {
                None => {
                    Whole::Differs("the global Config.json is not there to compare with".into())
                }
                Some((as_file, global)) => {
                    if same_settings(file.as_ref(), global.as_ref())? {
                        Whole::Same {
                            as_file: as_file.clone(),
                        }
                    } else {
                        Whole::Differs("it differs from the global Config.json".into())
                    }
                }
            };
            found.files.push(GameFile {
                game: id.clone(),
                reach: vec![Reach {
                    file: CONFIG.to_owned(),
                    game: Some(id),
                }],
                file: OpenFile {
                    path,
                    original: text,
                    codec: file,
                },
                reading: Reading::Whole(reading),
            });
        }
        Ok(Some(found))
    }
}
