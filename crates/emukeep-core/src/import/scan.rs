//! What is in a system's folder: the files that may be discs, the sheets and the tracks they
//! name, and the `Game.m3u/` folders already there.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use super::name::DiscName;
use super::set::{Disc, stem_of};
use super::sheets;
use crate::adapters::EsSystem;

/// The names directly in a folder.
#[derive(Debug, Default)]
pub(super) struct Listing {
    pub files: BTreeSet<String>,
    pub dirs: BTreeSet<String>,
}

impl Listing {
    pub fn of(dir: &Path) -> std::io::Result<Self> {
        let mut listing = Self::default();
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if entry.file_type()?.is_dir() {
                listing.dirs.insert(name);
            } else {
                listing.files.insert(name);
            }
        }
        Ok(listing)
    }
}

/// What a system's folder holds of discs.
#[derive(Debug, Default)]
pub(super) struct Found {
    /// The files ES-DE lists for the system that may be discs, each with the tracks of its sheet.
    pub discs: Vec<Disc>,
    /// A sheet that cannot be moved with its tracks, and why: its set is skipped with the reason.
    pub problems: BTreeMap<String, String>,
    /// Archives with a disc tag, which are never merged.
    pub archives: Vec<String>,
}

const ARCHIVES: [&str; 2] = ["zip", "7z"];

fn extension(file: &str) -> String {
    Path::new(file)
        .extension()
        .map(|ext| ext.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Whether `file` is an archive, which is never merged.
pub(super) fn is_archive(file: &str) -> bool {
    ARCHIVES.contains(&extension(file).as_str())
}

impl Found {
    /// The discs among the files of `listing`, which is the folder `dir`.
    pub fn of(dir: &Path, listing: &Listing, system: &EsSystem) -> Self {
        let mut found = Self::default();
        let mut claimed: BTreeSet<String> = BTreeSet::new();
        let mut listed: Vec<Disc> = Vec::new();
        for file in &listing.files {
            let ext = extension(file);
            if is_archive(file) {
                if DiscName::parse(&stem_of(file)).is_some() {
                    found.archives.push(file.clone());
                }
                continue;
            }
            if ext == "m3u" || !system.lists(&format!(".{ext}")) {
                continue;
            }
            let mut disc = Disc::new(file);
            if sheets::is_sheet(file) {
                match sheet_tracks(dir, file, listing) {
                    Ok(tracks) => {
                        claimed.extend(tracks.iter().cloned());
                        disc.tracks = tracks;
                    }
                    Err(why) => {
                        found.problems.insert(file.clone(), why);
                    }
                }
            }
            listed.push(disc);
        }
        found.discs = listed
            .into_iter()
            .filter(|disc| !claimed.contains(&disc.file))
            .collect();
        found
    }
}

/// The tracks `file`, a sheet in `dir`, names, all of which are files of `listing`.
pub(super) fn sheet_tracks(
    dir: &Path,
    file: &str,
    listing: &Listing,
) -> Result<Vec<String>, String> {
    let bytes =
        fs::read(dir.join(file)).map_err(|err| format!("`{file}` cannot be read: {err}"))?;
    let tracks = sheets::tracks(file, &String::from_utf8_lossy(&bytes))?;
    for track in &tracks {
        if !listing.files.contains(track) {
            return Err(format!(
                "`{file}` names `{track}`, which is not in the folder"
            ));
        }
    }
    Ok(tracks)
}

/// The playlist of the set folder `folder`: the file names it lists, in order. A missing or
/// unreadable playlist is an error.
pub(super) fn playlist(folder: &Path, name: &str) -> Result<Vec<String>, String> {
    let path = folder.join(format!("{name}.m3u"));
    let text =
        fs::read(&path).map_err(|err| format!("{} cannot be read: {err}", path.display()))?;
    Ok(String::from_utf8_lossy(&text)
        .lines()
        .map(|line| line.trim_start_matches('\u{feff}').trim())
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.strip_prefix("./").unwrap_or(line).to_owned())
        .collect())
}

/// The `Game.m3u/` folders of `listing`, the folder `dir`, with the discs their playlists list
/// that are in them.
pub(super) fn set_folders(dir: &Path, listing: &Listing) -> Vec<(String, Vec<Disc>)> {
    let mut found = Vec::new();
    for name in listing
        .dirs
        .iter()
        .filter_map(|entry| entry.strip_suffix(".m3u"))
        .filter(|name| !name.is_empty())
    {
        let inner = dir.join(format!("{name}.m3u"));
        let (Ok(files), Ok(listed)) = (Listing::of(&inner), playlist(&inner, name)) else {
            continue;
        };
        let discs = listed
            .iter()
            .map(|file| {
                let mut disc = Disc::new(file);
                if sheets::is_sheet(file)
                    && let Ok(tracks) = sheet_tracks(&inner, file, &files)
                {
                    disc.tracks = tracks;
                }
                disc
            })
            .filter(|disc| files.files.contains(&disc.file) && !stem_of(&disc.file).is_empty())
            .collect();
        found.push((name.to_owned(), discs));
    }
    found
}
