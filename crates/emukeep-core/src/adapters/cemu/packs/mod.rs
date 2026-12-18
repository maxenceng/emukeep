//! Cemu's graphic packs: placing a pack's folder under `graphicPacks/` and turning it on in
//! `settings.xml`, with the presets the intent chooses.
//!
//! Cemu reads a pack from any folder under `graphicPacks/` that holds a `rules.txt`, and the
//! ones it downloads are in `graphicPacks/downloadedGraphicPacks/`. A pack is global, whatever
//! titles its `rules.txt` names. A folder placed from `files/` goes to `graphicPacks/<its
//! name>`, never into `downloadedGraphicPacks/`, which Cemu's downloader owns and replaces.
//! Enabling names a pack by the path under either folder, and is refused when no pack of that
//! name is on disk or placed by the same run, or when the name is in both folders and so could
//! mean either.

mod settings;

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use super::rules::GraphicPackRules;
use crate::adapters::adapter::read_file;
use crate::adapters::codec::{self, Format};
use crate::adapters::content::folder_holds;
use crate::adapters::{AdapterError, GlobalFiles, OpenFile, PlacedFolder};
use crate::intent::{Content, Enabling};

/// The folder Cemu's own downloader fills.
pub(super) const DOWNLOADED: &str = "downloadedGraphicPacks";

/// What staging graphic packs needs of the install.
pub(super) struct Packs<'a> {
    pub target: &'a str,
    /// The data folder, which holds `graphicPacks/`.
    pub data_folder: &'a Path,
    /// The `settings.xml` of the install, by its logical name and path.
    pub config: (&'a str, &'a Path),
}

fn refused(packs: &Packs<'_>, name: &str, reason: impl Into<String>) -> AdapterError {
    AdapterError::ContentRefused {
        target: packs.target.to_owned(),
        name: name.to_owned(),
        reason: reason.into(),
    }
}

fn io_error(path: &Path, err: &io::Error) -> AdapterError {
    AdapterError::Io {
        path: path.to_owned(),
        message: err.to_string(),
    }
}

/// `relative` as a name of a pack: plain components inside a folder, none of them `.` or `..`.
fn plain(relative: &Path) -> Option<PathBuf> {
    let parts: Vec<_> = relative
        .components()
        .filter(|part| !matches!(part, Component::CurDir))
        .collect();
    (!parts.is_empty()
        && parts
            .iter()
            .all(|part| matches!(part, Component::Normal(_))))
    .then(|| parts.into_iter().collect())
}

/// Whether a `rules.txt` is in `folder` or any folder under it.
fn holds_rules(folder: &Path) -> io::Result<bool> {
    if folder.join("rules.txt").is_file() {
        return Ok(true);
    }
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() && holds_rules(&path)? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn stage(
    packs: &Packs<'_>,
    files: &mut GlobalFiles,
    source: &Path,
    content: &Content,
    open: &dyn Fn() -> Result<OpenFile, AdapterError>,
) -> Result<(), AdapterError> {
    match content {
        Content::Place(relative) => place(packs, files, source, relative),
        Content::Enable(enabling) => enable(packs, files, enabling, open),
    }
}

/// Where a placed pack is staged: beside `graphicPacks/`, outside what Cemu scans for packs. When
/// that folder is a link, beside what it leads to, which may be on another filesystem.
fn scratch(data_folder: &Path) -> PathBuf {
    fs::canonicalize(data_folder.join("graphicPacks"))
        .ok()
        .and_then(|packs| packs.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| data_folder.to_path_buf())
}

/// Stages the folder `relative` of `files/` as the pack of that name. A folder that holds the
/// same files already is left alone.
fn place(
    packs: &Packs<'_>,
    files: &mut GlobalFiles,
    source: &Path,
    relative: &Path,
) -> Result<(), AdapterError> {
    let shown = relative.display().to_string();
    let Some(plain) = plain(relative) else {
        return Err(refused(
            packs,
            &shown,
            "a graphic pack is a folder inside files/",
        ));
    };
    let from = source.join(&plain);
    if !from.is_dir() {
        return Err(refused(packs, &shown, "is not a folder of files/"));
    }
    let name = plain.file_name().unwrap_or_default();
    if name == DOWNLOADED {
        return Err(refused(
            packs,
            &shown,
            "is the folder Cemu downloads its graphic packs into and replaces: give the pack its own name",
        ));
    }
    if !holds_rules(&from).map_err(|err| io_error(&from, &err))? {
        return Err(refused(
            packs,
            &shown,
            "holds no rules.txt, so Cemu would not see it as a graphic pack",
        ));
    }
    let destination = packs.data_folder.join("graphicPacks").join(name);
    if let Some(known) = files.folders.iter().find(|f| f.destination == destination) {
        let same = folder_holds(&known.source, &from).map_err(|err| io_error(&from, &err))?;
        return if same {
            Ok(())
        } else {
            Err(refused(
                packs,
                &shown,
                format!(
                    "is a second folder for {}, which another folder of files/ already places there with other files",
                    destination.display()
                ),
            ))
        };
    }
    if !folder_holds(&from, &destination).map_err(|err| io_error(&destination, &err))? {
        files.folders.push(PlacedFolder {
            source: from,
            destination,
            scratch: scratch(packs.data_folder),
        });
    }
    Ok(())
}

/// The text of the `rules.txt` at `path`; `None` when it is not there.
fn read_rules(path: &Path) -> Result<Option<String>, AdapterError> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(io_error(path, &err)),
    }
}

/// The `rules.txt` of the pack `name` under `folder` (`graphicPacks` or its downloaded one),
/// as the run leaves it: from a folder it places there, else from the disk.
fn rules_in(
    files: &GlobalFiles,
    folder: &Path,
    name: &Path,
) -> Result<Option<String>, AdapterError> {
    let mut parts = name.components();
    let first = parts.next().map(|part| part.as_os_str().to_owned());
    let rest: PathBuf = parts.collect();
    let placed = files.folders.iter().find(|placed| {
        placed.destination.parent() == Some(folder)
            && first.as_deref() == placed.destination.file_name()
    });
    match placed {
        Some(placed) => read_rules(&placed.source.join(rest).join("rules.txt")),
        None => read_rules(&folder.join(name).join("rules.txt")),
    }
}

/// Turns the pack named by `enabling` on, with its presets chosen.
fn enable(
    packs: &Packs<'_>,
    files: &mut GlobalFiles,
    enabling: &Enabling,
    open: &dyn Fn() -> Result<OpenFile, AdapterError>,
) -> Result<(), AdapterError> {
    let name = &enabling.name;
    let Some(pack) = plain(Path::new(name)) else {
        return Err(refused(
            packs,
            name,
            "is not the name of a graphic pack: name the folder under graphicPacks/",
        ));
    };
    let own = packs.data_folder.join("graphicPacks");
    let downloaded = own.join(DOWNLOADED);
    let in_own = rules_in(files, &own, &pack)?;
    let in_downloaded = rules_in(files, &downloaded, &pack)?;
    let (relative, text) = match (in_own, in_downloaded) {
        (Some(_), Some(_)) => {
            return Err(refused(
                packs,
                name,
                format!(
                    "is in both graphicPacks/{name} and graphicPacks/{DOWNLOADED}/{name}, so it could mean either: place one under another name"
                ),
            ));
        }
        (Some(text), None) => (format!("graphicPacks/{}/rules.txt", pack.display()), text),
        (None, Some(text)) => (
            format!("graphicPacks/{DOWNLOADED}/{}/rules.txt", pack.display()),
            text,
        ),
        (None, None) => {
            return Err(refused(
                packs,
                name,
                "is not a graphic pack Cemu has: place its folder from files/ or name one under graphicPacks/",
            ));
        }
    };
    // The pack is told by the file it resolves to: one pack can be named in several ways.
    for (category, preset) in &enabling.presets {
        let chosen = files
            .enabled
            .iter()
            .filter(|earlier| earlier.name == relative)
            .find_map(|earlier| earlier.presets.get(category));
        if let Some(chosen) = chosen.filter(|chosen| *chosen != preset) {
            return Err(refused(
                packs,
                name,
                format!(
                    "is enabled twice with different presets for `{category}`: `{chosen}` and `{preset}`"
                ),
            ));
        }
    }
    let rules = GraphicPackRules::parse(&text);
    for (category, preset) in &enabling.presets {
        let Some(found) = rules.preset(category, preset) else {
            return Err(refused(
                packs,
                name,
                if rules.has_category(category) {
                    format!("has no preset `{preset}` in the category `{category}`")
                } else {
                    format!("has no category `{category}` of presets")
                },
            ));
        };
        if found.condition.is_some() {
            let warning = format!(
                "the preset `{preset}` of `{name}` depends on other presets and was not checked"
            );
            if !files.warnings.contains(&warning) {
                files.warnings.push(warning);
            }
        }
    }
    let (logical, path) = packs.config;
    let at = match files.own.iter().position(|file| file.path == path) {
        Some(at) => at,
        None => {
            files.own.push(open()?);
            files.own.len() - 1
        }
    };
    let held = files.own[at].codec.render().to_owned();
    let absolute = packs.data_folder.join(&relative).display().to_string();
    let edited = settings::enable(&held, &[relative.clone(), absolute], &enabling.presets)?;
    if edited != held {
        files.own[at].codec = codec::open(Format::Xml, logical, &edited)?;
    }
    files.enabled.push(Enabling {
        name: relative,
        presets: enabling.presets.clone(),
    });
    Ok(())
}

/// The `settings.xml` of `path` opened when the run has not staged it.
pub(super) fn open_config(
    target: &str,
    logical: &str,
    path: &Path,
) -> Result<OpenFile, AdapterError> {
    let original = read_file(target, logical, path)?;
    let codec = codec::open(Format::Xml, logical, &original)?;
    Ok(OpenFile {
        path: path.to_owned(),
        original,
        codec,
    })
}
