//! RetroArch's per-core and per-game files for `prune`.
//!
//! The `.cfg` overrides stack over `retroarch.cfg`: the core's, then the content folder's, then the
//! game's (`config_load_override`), so they are pruned key by key. The files of options (`.opt`)
//! and remaps (`.rmp`) are not: RetroArch reads one of them, the game's, else the folder's, else
//! the core's (`runloop_init_core_options_path`, `config_load_remap`), so what a key of it reads
//! as without the file is not what the next file holds for it. They go whole, and only when they
//! equal the file RetroArch would read instead.
//!
//! A game's file and a content folder's are named alike (`<Core>/<name>.cfg`), so the adapter
//! cannot tell them apart. Each is judged as if the other files of the core's folder could be the
//! one above it or below it: a key stays when another of them holds it with another value, and
//! a file goes whole only when all of them equal what comes next.

use std::path::{Path, PathBuf};

use super::names::{CONFIG, Kind};
use super::{AdapterError, Install, RetroArchAdapter};
use crate::adapters::codec::{self, Codec, Format};
use crate::adapters::prune::{files_named, same_settings, text_if_there};
use crate::adapters::{
    Fallback, GameFile, Keys, OpenFile, Override, PerGame, Reach, Reading, WhenEmpty, Whole,
};
use crate::intent::{NativeKey, Value};

/// The one `.opt` of a core that RetroArch reads when no file of a narrower level is there and
/// the core has none of its own.
const GLOBAL_OPTIONS: &str = "retroarch-core-options.cfg";

impl RetroArchAdapter {
    pub(super) fn prune_files(&self, install: &Install) -> Result<Option<PerGame>, AdapterError> {
        let Some(location) = self.location(install) else {
            return Ok(None);
        };
        // A retroarch.cfg that is not there is RetroArch's defaults, whose folders still hold
        // what it wrote; one that cannot be read refuses the target, since its folders and flags
        // decide what is read.
        let main_text = text_if_there(&self.name, CONFIG, &location.cfg)?;
        let folders = location.folders(main_text.as_deref().unwrap_or_default());
        let config = folders
            .config()
            .map(Path::to_owned)
            .map_err(|why| self.refused(CONFIG, why))?;
        let main = main_text
            .as_deref()
            .map(|text| codec::open(Format::RetroArchCfg, CONFIG, text))
            .transpose()?;
        let flag = |name: &str| {
            main.as_ref()
                .and_then(|main| main.get(&NativeKey::new(CONFIG, None, name)).ok().flatten())
                .map(|value| truthy(&value))
        };
        let world = World {
            adapter: self,
            main: main.as_deref(),
            options_read: flag("game_specific_options") == Some(true)
                && flag("global_core_options") != Some(true),
            remaps_by_controller: flag("input_remap_sort_by_controller_enable") == Some(true),
            global_options: location.cfg.with_file_name(GLOBAL_OPTIONS),
        };
        let mut found = PerGame::default();
        // A core can have only remaps, in a folder of the remaps folder.
        let remaps_root = folders
            .of("x", Kind::Rmp)
            .ok()
            .and_then(|folder| folder.parent().map(Path::to_owned));
        let mut cores: Vec<String> = Vec::new();
        let named = |dir: &Path| dir.file_name().and_then(|n| n.to_str()).map(str::to_owned);
        for dir in folders_of(&config)? {
            if remaps_root.as_deref() != Some(dir.as_path()) {
                cores.extend(named(&dir));
            }
        }
        if let Some(root) = &remaps_root {
            cores.extend(folders_of(root)?.iter().filter_map(|dir| named(dir)));
        }
        cores.sort();
        cores.dedup();
        for name in cores {
            world.overrides(&name, &config.join(&name), &mut found)?;
            world.whole(&name, Kind::Opt, &config.join(&name), &mut found)?;
            let remaps = folders
                .of(&name, Kind::Rmp)
                .map_err(|why| self.refused(&name, why))?;
            world.whole(&name, Kind::Rmp, &remaps, &mut found)?;
        }
        Ok(Some(found))
    }
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Boolean(flag) => *flag,
        Value::String(text) => text.eq_ignore_ascii_case("true"),
        _ => false,
    }
}

fn folders_of(dir: &Path) -> Result<Vec<PathBuf>, AdapterError> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => {
            return Err(AdapterError::Io {
                path: dir.to_owned(),
                message: err.to_string(),
            });
        }
    };
    let mut found: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    found.sort();
    Ok(found)
}

struct World<'a> {
    adapter: &'a RetroArchAdapter,
    main: Option<&'a dyn Codec>,
    /// Whether RetroArch reads per-game options at all.
    options_read: bool,
    remaps_by_controller: bool,
    global_options: PathBuf,
}

/// A file of a core's folder, read.
struct Read {
    path: PathBuf,
    stem: String,
    text: String,
    codec: Box<dyn Codec>,
}

impl World<'_> {
    fn read_all(
        &self,
        folder: &Path,
        kind: Kind,
        found: &mut PerGame,
    ) -> Result<Vec<Read>, AdapterError> {
        let mut files = Vec::new();
        for path in files_named(folder, kind.extension())? {
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()).map(str::to_owned) else {
                continue;
            };
            let label = format!("{stem}.{}", kind.extension());
            let Some(text) = text_if_there(&self.adapter.name, &label, &path)? else {
                continue;
            };
            match codec::open(Format::RetroArchCfg, &label, &text) {
                Ok(codec) => files.push(Read {
                    path,
                    stem,
                    text,
                    codec,
                }),
                Err(err) => found.warnings.push(format!(
                    "{} left alone, it cannot be read: {err}",
                    path.display()
                )),
            }
        }
        Ok(files)
    }

    /// The `.cfg` files of a core's folder, each key by key.
    fn overrides(
        &self,
        core: &str,
        folder: &Path,
        found: &mut PerGame,
    ) -> Result<(), AdapterError> {
        let files = self.read_all(folder, Kind::Cfg, found)?;
        let core_file = files.iter().find(|file| file.stem == core);
        for file in &files {
            let own = file.stem == core;
            let others: Vec<&Read> = files
                .iter()
                .filter(|other| other.stem != core && other.stem != file.stem)
                .collect();
            let label = format!("{}.cfg", file.stem);
            let keys = self.keys_of(&label, file, if own { None } else { core_file }, &others)?;
            let reach = if own {
                vec![Reach {
                    file: format!("{core}.cfg"),
                    game: None,
                }]
            } else {
                vec![
                    Reach {
                        file: format!("{core}.cfg"),
                        game: Some(file.stem.clone()),
                    },
                    Reach {
                        file: format!("{core}/{}.cfg", file.stem),
                        game: None,
                    },
                ]
            };
            found.files.push(GameFile {
                game: file.stem.clone(),
                reach,
                file: OpenFile {
                    path: file.path.clone(),
                    original: file.text.clone(),
                    codec: codec::open(Format::RetroArchCfg, &label, &file.text)?,
                },
                reading: Reading::Keys(keys),
            });
        }
        Ok(())
    }

    fn keys_of(
        &self,
        label: &str,
        file: &Read,
        core_file: Option<&Read>,
        others: &[&Read],
    ) -> Result<Keys, AdapterError> {
        let mut overrides = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        for held in file.codec.keys() {
            if seen.contains(&held.key) {
                continue;
            }
            seen.push(held.key.clone());
            let key = NativeKey::new(label, None, &held.key);
            let Some(value) = file.codec.get(&key)? else {
                continue;
            };
            let below = core_file
                .and_then(|core| core.codec.get(&key).ok().flatten())
                .or_else(|| {
                    self.main.and_then(|main| {
                        main.get(&NativeKey::new(CONFIG, None, &held.key))
                            .ok()
                            .flatten()
                    })
                });
            let fallback = match below {
                None => Fallback::Unknown(
                    "neither the core's override nor retroarch.cfg holds it".to_owned(),
                ),
                Some(below) => {
                    let disagrees = others
                        .iter()
                        .find(|other| matches!(other.codec.get(&key), Ok(Some(v)) if v != below));
                    match disagrees {
                        Some(other) => Fallback::Unknown(format!(
                            "{}.cfg, which may be the content folder's file, holds another value",
                            other.stem
                        )),
                        None => Fallback::Reads(below),
                    }
                }
            };
            overrides.push(Override {
                key,
                value,
                fallback,
            });
        }
        Ok(Keys {
            overrides,
            references: Vec::new(),
            when_empty: WhenEmpty::Delete,
        })
    }

    /// The `.opt` or `.rmp` files of a core that are not the core's own, each whole.
    fn whole(
        &self,
        core: &str,
        kind: Kind,
        folder: &Path,
        found: &mut PerGame,
    ) -> Result<(), AdapterError> {
        let files = self.read_all(folder, kind, found)?;
        let core_file = files.iter().find(|file| file.stem == core);
        // What RetroArch reads when none of the narrower files is there.
        let (next, why_not): (Option<PathBuf>, &str) = match (kind, core_file) {
            (_, Some(core)) => (Some(core.path.clone()), ""),
            (Kind::Opt, None) => (
                self.global_options
                    .is_file()
                    .then(|| self.global_options.clone()),
                "there is no options file for the core to compare with",
            ),
            _ => (None, "there is no remaps file for the core to compare with"),
        };
        let blocked = match kind {
            Kind::Opt if !self.options_read => {
                Some("RetroArch does not read per-game options as configured")
            }
            Kind::Rmp if self.remaps_by_controller => {
                Some("remaps are kept per controller, which is not compared")
            }
            _ => None,
        };
        let next_codec: Option<(PathBuf, Box<dyn Codec>)> = match &next {
            Some(path) => {
                let text = text_if_there(&self.adapter.name, "options", path)?;
                text.map(|text| {
                    codec::open(Format::RetroArchCfg, "next", &text).map(|c| (path.clone(), c))
                })
                .transpose()?
            }
            None => None,
        };
        for file in files.iter().filter(|file| file.stem != core) {
            let label = format!("{}.{}", file.stem, kind.extension());
            let reading = match (blocked, &next_codec) {
                (Some(reason), _) => Whole::Differs(reason.to_owned()),
                (None, None) => Whole::Differs(why_not.to_owned()),
                (None, Some((path, next))) => {
                    let mut same = same_settings(file.codec.as_ref(), next.as_ref())?;
                    // Another file of the folder may be the one a game reads first.
                    for other in files
                        .iter()
                        .filter(|o| o.stem != core && o.stem != file.stem)
                    {
                        same = same && same_settings(other.codec.as_ref(), next.as_ref())?;
                    }
                    if same {
                        Whole::Same {
                            as_file: path.clone(),
                        }
                    } else {
                        Whole::Differs(
                            "it differs from the file RetroArch would read instead, or another \
                             file of the core's folder does"
                                .to_owned(),
                        )
                    }
                }
            };
            found.files.push(GameFile {
                game: file.stem.clone(),
                reach: vec![
                    Reach {
                        file: format!("{core}.{}", kind.extension()),
                        game: Some(file.stem.clone()),
                    },
                    Reach {
                        file: format!("{core}/{}.{}", file.stem, kind.extension()),
                        game: None,
                    },
                ],
                file: OpenFile {
                    path: file.path.clone(),
                    original: file.text.clone(),
                    codec: codec::open(Format::RetroArchCfg, &label, &file.text)?,
                },
                reading: Reading::Whole(reading),
            });
        }
        Ok(())
    }
}
