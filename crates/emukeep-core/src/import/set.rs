//! The disc set: the discs of one game on one ES-DE system that `merge-discs` puts in one
//! `Game.m3u/` folder.
//!
//! Discs are a set when their names match in every tag but the disc tag, they number unbroken
//! from 1 or A, and there are at least two. Discs that look like one game but do not meet that
//! (different subtitles, a gap, no first disc) are an [`UncertainSet`], never merged unless the
//! intent lists them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::name::{DiscName, DiscTag};
use super::scan::{self, Found, Listing};
use super::sheets;
use crate::intent::DiscGroup;

/// One disc: the file the playlist lists, and the files that move with it (a `.cue` sheet's
/// tracks).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disc {
    pub file: String,
    pub tracks: Vec<String>,
}

impl Disc {
    pub fn new(file: &str) -> Self {
        Self {
            file: file.to_owned(),
            tracks: Vec::new(),
        }
    }

    /// Every file of the disc: the listed one first.
    pub fn files(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.file.as_str()).chain(self.tracks.iter().map(String::as_str))
    }

    /// The file's name without its extension, which is what the disc's media and saves are named
    /// after.
    pub fn stem(&self) -> String {
        stem_of(&self.file)
    }
}

pub(super) fn stem_of(file: &str) -> String {
    Path::new(file)
        .file_stem()
        .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned())
}

/// The discs of one game, in the order the playlist lists them, and which of their files are in
/// the set's `Game.m3u/` folder already. At least two discs, so a set is never built from a single
/// disc.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscSet {
    name: String,
    discs: Vec<Disc>,
    inside: BTreeSet<String>,
}

impl DiscSet {
    /// The set the intent lists, in the order listed. `None` for fewer than two discs.
    pub fn listed(name: &str, discs: Vec<Disc>) -> Option<Self> {
        (discs.len() >= 2).then(|| Self {
            name: name.to_owned(),
            discs,
            inside: BTreeSet::new(),
        })
    }

    /// The set, with `inside` the files of it that are in its folder already.
    #[must_use]
    pub fn holding(mut self, inside: BTreeSet<String>) -> Self {
        self.inside = inside;
        self
    }

    /// The files of the set that are in its `Game.m3u/` folder already.
    pub fn inside(&self) -> &BTreeSet<String> {
        &self.inside
    }

    /// Whether every file of the set is in its folder already, so there is nothing to merge.
    pub fn is_merged(&self) -> bool {
        self.discs
            .iter()
            .flat_map(Disc::files)
            .all(|file| self.inside.contains(file))
    }

    /// What `Game.m3u/` and `Game.m3u` are called.
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn discs(&self) -> &[Disc] {
        &self.discs
    }

    /// The first disc, whose gamelist entry and media the merged game keeps.
    pub fn first(&self) -> &Disc {
        &self.discs[0]
    }
}

/// Discs that look like one game and are not merged without a set in the intent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UncertainSet {
    /// The title the discs share, before their disc tag.
    pub title: String,
    pub files: Vec<String>,
    /// Why they are not a set.
    pub reason: String,
}

/// What a folder's discs make.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Grouping {
    pub sets: Vec<DiscSet>,
    pub uncertain: Vec<UncertainSet>,
}

/// Groups discs by name. Files without a disc tag are no discs and are left out.
pub fn group(candidates: Vec<Disc>) -> Grouping {
    let mut by_title: BTreeMap<String, Vec<(DiscName, Disc)>> = BTreeMap::new();
    for disc in candidates {
        if let Some(name) = DiscName::parse(&disc.stem()) {
            by_title
                .entry(name.before.clone())
                .or_default()
                .push((name, disc));
        }
    }
    let mut grouping = Grouping::default();
    for (title, discs) in by_title {
        let mut by_rest: BTreeMap<String, Vec<(DiscName, Disc)>> = BTreeMap::new();
        for (name, disc) in discs {
            by_rest
                .entry(name.after.clone())
                .or_default()
                .push((name, disc));
        }
        // The discs that are no set, and why the ones with a broken numbering are not.
        let mut left: Vec<(DiscName, Disc)> = Vec::new();
        let mut reasons: Vec<String> = Vec::new();
        for (_, mut discs) in by_rest {
            discs.sort_by(|a, b| a.0.tag.cmp(&b.0.tag).then_with(|| a.1.file.cmp(&b.1.file)));
            let tags: Vec<DiscTag> = discs.iter().map(|(name, _)| name.tag).collect();
            match unbroken(&tags) {
                Ok(()) if discs.len() >= 2 => grouping.sets.push(DiscSet {
                    name: discs[0].0.without_tag(),
                    discs: discs.into_iter().map(|(_, disc)| disc).collect(),
                    inside: BTreeSet::new(),
                }),
                Ok(()) => left.extend(discs),
                Err(reason) => {
                    reasons.push(reason);
                    left.extend(discs);
                }
            }
        }
        // A first disc alone is a game of its own, unless other discs of the title are in doubt.
        if reasons.is_empty() || left.is_empty() {
            continue;
        }
        let tags_after: std::collections::BTreeSet<&str> =
            left.iter().map(|(name, _)| name.after.as_str()).collect();
        let reason = if tags_after.len() > 1 {
            let named: Vec<String> = left
                .iter()
                .map(|(name, _)| {
                    format!("{} {}", name.tag.text(), name.after)
                        .trim()
                        .to_owned()
                })
                .collect();
            format!(
                "the discs carry different tags after the disc tag: {}",
                named.join(", ")
            )
        } else {
            reasons.swap_remove(0)
        };
        grouping.uncertain.push(UncertainSet {
            title,
            files: left.into_iter().map(|(_, disc)| disc.file).collect(),
            reason,
        });
    }
    grouping
}

/// The sets of one system's folder, and what looked like a set and is not one.
#[derive(Debug, Default)]
pub(super) struct Sets {
    /// The sets the intent lists, in its order, then those the names make.
    pub sets: Vec<DiscSet>,
    pub uncertain: Vec<UncertainSet>,
    /// A file an intent group lists that is nowhere in the folder: the group, then the file.
    pub missing: Vec<(String, String)>,
    /// A set the intent lists that cannot be merged: its name, then why.
    pub refused: Vec<(String, String)>,
}

/// The sets of the folder `dir`: those the intent's `groups` list, then those the names of the
/// other discs make. `found` is what the folder holds of discs, `folders` its `Game.m3u/` folders
/// with the discs their playlists list, and `listing` every file directly in it.
pub(super) fn sets_of(
    dir: &Path,
    groups: &[&DiscGroup],
    found: &Found,
    folders: &[(String, Vec<Disc>)],
    listing: &Listing,
) -> Sets {
    let mut out = Sets::default();
    let mut claimed: BTreeSet<String> = BTreeSet::new();
    for group in groups {
        let mut discs = Vec::new();
        let mut inside = BTreeSet::new();
        let mut refused = None;
        for file in &group.discs {
            claimed.insert(file.clone());
            if let Some(disc) = found.discs.iter().find(|disc| disc.file == *file) {
                discs.push(disc.clone());
            } else if let Some(disc) = folders
                .iter()
                .filter(|(name, _)| *name == group.name)
                .flat_map(|(_, discs)| discs)
                .find(|disc| disc.file == *file)
            {
                inside.extend(disc.files().map(str::to_owned));
                discs.push(disc.clone());
            } else if listing.files.contains(file) {
                match unlisted(dir, file, found, listing) {
                    Ok(disc) => discs.push(disc),
                    Err(why) => {
                        refused.get_or_insert(why);
                    }
                }
            } else {
                out.missing.push((group.name.clone(), file.clone()));
            }
        }
        if let Some(why) = refused {
            out.refused.push((group.name.clone(), why));
        } else if let Some(set) = DiscSet::listed(&group.name, discs) {
            out.sets.push(set.holding(inside));
        }
    }
    let mut candidates: Vec<Disc> = found
        .discs
        .iter()
        .filter(|disc| !claimed.contains(&disc.file))
        .cloned()
        .collect();
    let mut inside_of: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for (name, discs) in folders {
        for disc in discs.iter().filter(|disc| !claimed.contains(&disc.file)) {
            inside_of
                .entry(name)
                .or_default()
                .extend(disc.files().map(str::to_owned));
            candidates.push(disc.clone());
        }
    }
    let grouping = group(candidates);
    for set in grouping.sets {
        let inside = inside_of.get(set.name()).cloned().unwrap_or_default();
        out.sets.push(set.holding(inside));
    }
    out.uncertain = grouping.uncertain;
    out
}

/// The disc of a file the intent lists that ES-DE does not list for the system: never an archive
/// or a sheet's track, and a sheet moves with its tracks.
fn unlisted(dir: &Path, file: &str, found: &Found, listing: &Listing) -> Result<Disc, String> {
    if scan::is_archive(file) {
        return Err(format!(
            "the intent lists {file}, an archive: archives are never merged"
        ));
    }
    if let Some(sheet) = found
        .discs
        .iter()
        .find(|disc| disc.tracks.iter().any(|track| track == file))
    {
        return Err(format!(
            "the intent lists {file}, a track of {}: list the sheet instead",
            sheet.file
        ));
    }
    let mut disc = Disc::new(file);
    if sheets::is_sheet(file) {
        disc.tracks = scan::sheet_tracks(dir, file, listing)?;
    }
    Ok(disc)
}

/// Whether `tags`, sorted, number unbroken from the first disc.
fn unbroken(tags: &[DiscTag]) -> Result<(), String> {
    let Some(first) = tags.first() else {
        return Ok(());
    };
    if tags.iter().any(|tag| tag.is_letter() != first.is_letter()) {
        return Err("it mixes numbered and lettered discs".to_owned());
    }
    let name = |ordinal: u32| {
        if first.is_letter() {
            DiscTag::Letter(char::from_u32(u32::from('A') + ordinal).unwrap_or('?'))
        } else {
            DiscTag::Number(ordinal + 1)
        }
        .text()
    };
    let mut expected = 0;
    for tag in tags {
        match tag.ordinal().cmp(&expected) {
            std::cmp::Ordering::Less => {
                return Err(format!("{} appears twice", tag.text()));
            }
            std::cmp::Ordering::Greater if expected == 0 => {
                return Err(format!("there is no first disc {}", name(0)));
            }
            std::cmp::Ordering::Greater => {
                return Err(format!("{} is missing", name(expected)));
            }
            std::cmp::Ordering::Equal => expected += 1,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
