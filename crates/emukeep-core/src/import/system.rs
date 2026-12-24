//! One ES-DE system's part of a `merge-discs` run: the repairs, then each set.
//!
//! Each repair and each set is a unit that is done whole or put back whole, and the game list is
//! carried from one to the next as the text it has after the units done so far.

use std::fs;
use std::path::Path;

use super::merge::Place;
use super::report::{Kind, Outcome, SystemReport};
use super::scan::{self, Found, Listing};
use super::set::{self, DiscSet};
use super::steps::{self, Step};
use super::{Machine, Request, Verdict, repair, saves};
use crate::adapters::{Active, DolphinAdapter, Emulator, EsDeLibrary, EsSystem, running_refusal};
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
    let active = library
        .active_of(system, list)
        .map_err(|err| err.to_string())?;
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
        if self.system.lists(".m3u") {
            let repairs = repair::media(&place(&folder, &media, list.as_ref()), &listing);
            for repair in repairs {
                let outcome = self.unit(repair.outcome, repair.steps, repair.gamelist, &mut list);
                report.outcomes.push(outcome);
            }
        } else {
            // A split moves the discs the system's emulator reads, so it waits while that runs.
            let blocked = active
                .as_ref()
                .and_then(|active| active.emulator.as_ref())
                .and_then(|emulator| self.running(emulator));
            for name in repair::set_folders(&listing) {
                if (self.machine.interrupted)() {
                    break;
                }
                // Planned from the list as the splits before it left it.
                let Some(repair) = repair::split(&place(&folder, &media, list.as_ref()), name)
                else {
                    continue;
                };
                let outcome = match &blocked {
                    Some(why) if !repair.steps.is_empty() => {
                        Outcome::new(Kind::Skipped, format!("splitting {name}.m3u"))
                            .note(why.clone())
                    }
                    _ => self.unit(repair.outcome, repair.steps, repair.gamelist, &mut list),
                };
                report.outcomes.push(outcome);
            }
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
        let folders = scan::set_folders(folder, listing);
        let groups = self.intent.disc_groups(&self.system.name);
        let sets = set::sets_of(folder, &groups, &found, &folders, listing);
        for (group, file) in sets.missing {
            report
                .outcomes
                .push(Outcome::new(Kind::Warning, group).note(format!(
                    "the intent lists {file}, which is nowhere in {}",
                    folder.display()
                )));
        }
        for (name, why) in sets.refused {
            report
                .outcomes
                .push(Outcome::new(Kind::Skipped, name).note(why));
        }
        for uncertain in sets.uncertain {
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
        for set in sets.sets {
            if (self.machine.interrupted)() {
                break;
            }
            if set.is_merged() {
                continue;
            }
            let outcome = self.set(&set, folder, media, &found, active, list);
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
    fn set(
        &self,
        set: &DiscSet,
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
        let plan = match set.plan(&place, source.as_ref()) {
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
        let own = self
            .library
            .active_for(
                self.system,
                list.map(|list| list.text.as_str()),
                &set.first().file,
            )
            .map_err(|err| format!("the game list cannot be read: {err}"))?;
        if own.as_ref() != active
            && let Verdict::Skip(why) = Verdict::of(self.system, own.as_ref())
        {
            let label = own.as_ref().map_or("", |own| own.label.as_str());
            return Err(format!("its game starts with {label}: {why}"));
        }
        own.and_then(|own| own.emulator)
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

    /// Why the files `emulator` reads may not be touched now, as for every command that writes
    /// what a target reads.
    fn running(&self, emulator: &Emulator) -> Option<String> {
        let target = emulator.target()?;
        let adapter = self.machine.registry.emulator(target)?;
        running_refusal(
            target,
            adapter.is_running(self.machine.processes),
            self.request.force,
            "merge-discs",
        )
    }

    fn intent_sets_auto_disc_change(&self) -> bool {
        let key = DolphinAdapter::disc_switch_key();
        self.intent
            .entries_of("dolphin")
            .iter()
            .any(|entry| entry.key == key && matches!(entry.setting, Setting::Set(_)))
    }
}

fn place<'a>(folder: &'a Path, media: &'a Path, list: Option<&'a List>) -> Place<'a> {
    Place {
        folder,
        media,
        gamelist: list.map(|list| (list.path.as_path(), list.text.as_str())),
    }
}
