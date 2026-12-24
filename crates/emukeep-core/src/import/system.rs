//! One ES-DE system's part of a `merge-discs` run: the repairs, then each set.
//!
//! Each repair and each set is a unit that is done whole or put back whole, and the game list is
//! carried from one to the next as the text it has after the units done so far.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use super::merge::{self, Place};
use super::report::{Kind, Outcome, SystemReport};
use super::scan::{self, Found, Listing};
use super::set::{Disc, DiscSet, group, stem_of};
use super::steps::{self, Step};
use super::{Machine, Request, Verdict, repair, saves};
use crate::adapters::{Active, Emulator, EsDeLibrary, EsSystem, Gamelist, RunState};
use crate::intent::{Intent, Setting};

/// What a run of one system reads and carries.
pub(super) struct System<'a> {
    pub intent: &'a Intent,
    pub machine: &'a Machine<'a>,
    pub request: &'a Request<'a>,
    pub library: &'a EsDeLibrary,
    pub system: &'a EsSystem,
}

/// The game list of the system: where it is and the text it has now.
struct List {
    path: std::path::PathBuf,
    text: String,
}

/// The verdict of a system, as `doctor` and a run both state it: from its list's emulator.
pub(super) fn verdict_of(
    library: &EsDeLibrary,
    system: &EsSystem,
    list: Option<&str>,
) -> Result<(Verdict, Option<Active>), String> {
    let label = match list {
        Some(text) => Gamelist::parse(text)
            .and_then(|list| list.system_emulator())
            .map_err(|err| err.to_string())?,
        None => None,
    };
    let active = library.active(system, label.as_deref());
    Ok((Verdict::of(system, active.as_ref()), active))
}

impl System<'_> {
    pub fn run(&self) -> SystemReport {
        let name = self.system.name.clone();
        let mut report = SystemReport {
            system: name,
            skipped: None,
            outcomes: Vec::new(),
        };
        let folder = self.library.folder_of(self.system);
        let media = self.library.media_of(self.system);
        let list_path = self.library.gamelist_of(self.system);
        let mut list = match fs::read_to_string(&list_path) {
            Ok(text) => Some(List {
                path: list_path.clone(),
                text,
            }),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => {
                report.skipped = Some(format!("{} cannot be read: {err}", list_path.display()));
                return report;
            }
        };
        let (verdict, active) = match verdict_of(
            self.library,
            self.system,
            list.as_ref().map(|list| list.text.as_str()),
        ) {
            Ok(found) => found,
            Err(why) => {
                report.skipped = Some(format!("{} cannot be read: {why}", list_path.display()));
                return report;
            }
        };
        let listing = match Listing::of(&folder) {
            Ok(listing) => listing,
            Err(err) => {
                report.skipped = Some(format!("{} cannot be read: {err}", folder.display()));
                return report;
            }
        };
        let repairs = {
            let place = place(&folder, &media, list.as_ref());
            if self.system.lists(".m3u") {
                repair::media(&place, &listing)
            } else {
                repair::splits(
                    &place,
                    &listing,
                    list.as_ref().map(|list| list.text.as_str()),
                )
            }
        };
        for repair in repairs {
            let outcome = self.unit(repair.outcome, repair.steps, repair.gamelist, &mut list);
            report.outcomes.push(outcome);
        }
        if let Verdict::Skip(why) = verdict {
            report.skipped = Some(why);
            return report;
        }
        // Repairs may have moved files; the sets are looked for in what is there now.
        let Ok(listing) = Listing::of(&folder) else {
            return report;
        };
        self.sets(
            &folder,
            &media,
            &listing,
            active.as_ref(),
            &mut list,
            &mut report,
        );
        report
    }

    fn sets(
        &self,
        folder: &Path,
        media: &Path,
        listing: &Listing,
        active: Option<&Active>,
        list: &mut Option<List>,
        report: &mut SystemReport,
    ) {
        let found = Found::of(folder, listing, self.system);
        let mut sets: Vec<(DiscSet, BTreeSet<String>)> = Vec::new();
        let members = existing_folders(folder, listing);
        let mut claimed: BTreeSet<String> = BTreeSet::new();
        for group in self.intent.disc_groups(&self.system.name) {
            let mut discs = Vec::new();
            let mut inside = BTreeSet::new();
            for file in &group.discs {
                claimed.insert(file.clone());
                if let Some(disc) = found.discs.iter().find(|disc| disc.file == *file) {
                    discs.push(disc.clone());
                } else if let Some(disc) = members
                    .iter()
                    .filter(|(name, _)| *name == group.name)
                    .flat_map(|(_, discs)| discs)
                    .find(|disc| disc.file == *file)
                {
                    inside.insert(disc.file.clone());
                    inside.extend(disc.tracks.iter().cloned());
                    discs.push(disc.clone());
                } else if listing.files.contains(file) {
                    // A file ES-DE does not list for the system, or a sheet with a problem.
                    discs.push(Disc::new(file));
                } else {
                    report
                        .outcomes
                        .push(
                            Outcome::new(Kind::Warning, group.name.clone()).note(format!(
                                "the intent lists {file}, which is nowhere in {}",
                                folder.display()
                            )),
                        );
                }
            }
            if let Some(set) = DiscSet::listed(&group.name, discs) {
                sets.push((set, inside));
            }
        }
        let mut candidates: Vec<Disc> = found
            .discs
            .iter()
            .filter(|disc| !claimed.contains(&disc.file))
            .cloned()
            .collect();
        let mut inside_of: std::collections::BTreeMap<String, BTreeSet<String>> =
            Default::default();
        for (name, discs) in &members {
            for disc in discs {
                if claimed.contains(&disc.file) {
                    continue;
                }
                let held = inside_of.entry(name.clone()).or_default();
                held.insert(disc.file.clone());
                held.extend(disc.tracks.iter().cloned());
                candidates.push(disc.clone());
            }
        }
        let grouping = group(candidates);
        for set in grouping.sets {
            let inside = inside_of.get(set.name()).cloned().unwrap_or_default();
            sets.push((set, inside));
        }
        for uncertain in grouping.uncertain {
            let mut outcome = Outcome::new(Kind::Uncertain, uncertain.title).note(uncertain.reason);
            outcome
                .notes
                .push(format!("files: {}", uncertain.files.join(", ")));
            outcome.notes.push(format!(
                "list them under [multidisc.groups.{}] in emukeep.toml to merge them",
                self.system.name
            ));
            report.outcomes.push(outcome);
        }
        if !found.archives.is_empty() {
            report
                .outcomes
                .push(Outcome::new(Kind::Skipped, "archives").note(format!(
                    "{} archive(s) with a disc tag are never merged: {}",
                    found.archives.len(),
                    found.archives.join(", ")
                )));
        }
        let mut dolphin_merged = false;
        for (set, inside) in sets {
            if (self.machine.interrupted)() {
                break;
            }
            let all: BTreeSet<&str> = set.discs().iter().flat_map(Disc::files).collect();
            if all.iter().all(|file| inside.contains(*file)) {
                continue;
            }
            let outcome = self.set(&set, &inside, folder, media, &found, active, list);
            dolphin_merged |= matches!(outcome.kind, Kind::Merged | Kind::Extended)
                && self.emulator_of(&set, list.as_ref(), active) == Some(Emulator::Dolphin);
            report.outcomes.push(outcome);
        }
        if dolphin_merged && self.system.name == "gc" && !self.intent_sets_auto_disc_change() {
            report.outcomes.push(
                Outcome::new(Kind::Warning, "Dolphin does not change discs by itself").note(
                    "add `AutoDiscChange = true` under [\"Dolphin.ini\".Core] in emulators/dolphin.toml of the intent, so apply keeps it: merge-discs never writes emulator config",
                ),
            );
        }
    }

    /// One set: its plan, then the plan done or listed.
    #[allow(clippy::too_many_arguments)]
    fn set(
        &self,
        set: &DiscSet,
        inside: &BTreeSet<String>,
        folder: &Path,
        media: &Path,
        found: &Found,
        active: Option<&Active>,
        list: &mut Option<List>,
    ) -> Outcome {
        let title = set.name().to_owned();
        let skip = |why: String| Outcome::new(Kind::Skipped, title.clone()).note(why);
        if let Some(why) = set
            .discs()
            .iter()
            .find_map(|disc| found.problems.get(&disc.file))
        {
            return skip(why.clone());
        }
        let emulator = match self.emulator_of_checked(set, list.as_ref(), active) {
            Ok(emulator) => emulator,
            Err(why) => return skip(why),
        };
        if let Some(why) = self.running(&emulator) {
            return skip(why);
        }
        let backups = self.request.backups.join(&self.system.name);
        let retroarch = self.machine.registry.retroarch();
        let source = emulator.core().map(|core| saves::Source {
            retroarch: &retroarch,
            core,
            backups: &backups,
        });
        let place = place(folder, media, list.as_ref());
        let plan = match merge::plan(&place, set, inside, source.as_ref()) {
            Ok(plan) => plan,
            Err(why) => return skip(why),
        };
        let kind = if plan.extends {
            Kind::Extended
        } else {
            Kind::Merged
        };
        let mut outcome = Outcome::new(kind, format!("{title} ({} discs)", set.discs().len()));
        outcome.notes = plan.notes;
        self.unit(outcome, plan.steps, plan.gamelist, list)
    }

    /// Does `steps` (or only describes them on a dry run), carrying the game list on.
    fn unit(
        &self,
        mut outcome: Outcome,
        steps: Vec<Step>,
        gamelist: Option<String>,
        list: &mut Option<List>,
    ) -> Outcome {
        outcome.steps = steps.iter().map(Step::describe).collect();
        if !self.request.dry_run
            && let Err(stopped) = steps::run(&steps, self.machine.interrupted)
        {
            outcome.kind = Kind::PutBack;
            outcome.notes.push(format!("failed: {}", stopped.why));
            outcome.notes.extend(stopped.not_restored);
            outcome.notes.push(
                "the set is put back as it was; the sets done before it stay done".to_owned(),
            );
            return outcome;
        }
        if let (Some(text), Some(list)) = (gamelist, list.as_mut()) {
            list.text = text;
        }
        outcome
    }

    /// The emulator that starts the set's first disc: the game's own `<altemulator>` when it has
    /// one, the system's otherwise.
    fn emulator_of_checked(
        &self,
        set: &DiscSet,
        list: Option<&List>,
        active: Option<&Active>,
    ) -> Result<Emulator, String> {
        let own = list
            .and_then(|list| Gamelist::parse(&list.text).ok())
            .and_then(|parsed| parsed.games().ok())
            .and_then(|games| {
                games
                    .into_iter()
                    .find(|game| game.file() == Some(set.first().file.as_str()))
                    .and_then(|game| game.emulator)
            });
        let active = match own {
            Some(label) => {
                let active = self.library.active(self.system, Some(&label));
                match Verdict::of(self.system, active.as_ref()) {
                    Verdict::Merge => active,
                    Verdict::Skip(why) => {
                        return Err(format!("its game starts with {label}: {why}"));
                    }
                }
            }
            None => active.cloned(),
        };
        active
            .and_then(|active| active.emulator)
            .ok_or_else(|| "no emulator starts it".to_owned())
    }

    fn emulator_of(
        &self,
        set: &DiscSet,
        list: Option<&List>,
        active: Option<&Active>,
    ) -> Option<Emulator> {
        self.emulator_of_checked(set, list, active).ok()
    }

    /// Why the set's emulator may not be touched now, when it may not: it runs, or whether it
    /// runs is not known and `--force` does not vouch for it.
    fn running(&self, emulator: &Emulator) -> Option<String> {
        let target = emulator.target()?;
        let adapter = self.machine.registry.emulator(target)?;
        match adapter.is_running(self.machine.processes) {
            RunState::Running => Some(format!("{target} is running: close it to merge this set")),
            RunState::CannotList if !self.request.force => Some(format!(
                "whether {target} runs is not known, as the running processes could not be listed: close it, then run again with --force"
            )),
            _ => None,
        }
    }

    fn intent_sets_auto_disc_change(&self) -> bool {
        self.intent.entries_of("dolphin").iter().any(|entry| {
            entry.key.file == "Dolphin.ini"
                && entry.key.section.as_deref() == Some("Core")
                && entry.key.key == "AutoDiscChange"
                && matches!(entry.setting, Setting::Set(_))
        })
    }
}

fn place<'a>(folder: &'a Path, media: &'a Path, list: Option<&'a List>) -> Place<'a> {
    Place {
        folder,
        media,
        gamelist: list.map(|list| (list.path.as_path(), list.text.as_str())),
    }
}

/// The `Game.m3u/` folders of the listing and the discs their playlists list.
fn existing_folders(folder: &Path, listing: &Listing) -> Vec<(String, Vec<Disc>)> {
    let mut found = Vec::new();
    for dir in &listing.dirs {
        let Some(name) = dir.strip_suffix(".m3u").filter(|name| !name.is_empty()) else {
            continue;
        };
        let inner = folder.join(dir);
        let (Ok(files), Ok(listed)) = (Listing::of(&inner), scan::playlist(&inner, name)) else {
            continue;
        };
        let discs = listed
            .iter()
            .map(|file| {
                let mut disc = Disc::new(file);
                if super::sheets::is_sheet(file)
                    && let Ok(tracks) = scan::sheet_tracks(&inner, file, &files)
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
