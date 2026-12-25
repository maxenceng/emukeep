//! The import run: the lock, the import passes over the watch folders for as long as a download is
//! still being written, then the notification and `merge-discs`.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use super::item::Run;
use super::lock::Lock;
use super::log::{Level, Log};
use super::names::{archive_base, is_later_volume, later_volumes_of};
use super::report::Report;
use super::settle::look;
use super::{Machine, Request, Selection};
use crate::intent::Intent;
use crate::notify::Urgency;

/// A watch folder of a system that has an importer.
struct Watched {
    system: String,
    folder: PathBuf,
}

/// Starts an import run. Everything the request names is imported, or reported as it was.
pub fn run(intent: &Intent, machine: &Machine<'_>, request: &Request<'_>) -> Report {
    let home = request.paths.home;
    let mut unsupported = Vec::new();
    let mut watched = Vec::new();
    for watch in intent.watch_folders() {
        if machine.importers.get(&watch.system).is_none() {
            unsupported.push(watch.system);
            continue;
        }
        watched.push(Watched {
            folder: watch.path(home),
            system: watch.system,
        });
    }
    let named = match &request.selection {
        Selection::Watching => None,
        Selection::Items { paths, system } => {
            match super::named::resolve(intent, machine, home, paths, *system) {
                Ok(items) => Some(items),
                Err(why) => return Report::refused(why),
            }
        }
    };
    let lock = match Lock::try_acquire(request.paths.lock) {
        Ok(Some(lock)) => lock,
        Ok(None) => {
            return Report {
                busy: true,
                ..Report::default()
            };
        }
        Err(why) => return Report::refused(why),
    };
    let mut run = Run {
        machine,
        paths: &request.paths,
        log: Log::at(request.paths.log, machine.clock),
        report: Report::default(),
        handled: BTreeSet::new(),
        held: BTreeSet::new(),
    };
    match named {
        None => {
            run.report.unsupported = unsupported;
            run.watch(&watched);
        }
        Some(items) => run.named(&items),
    }
    run.finish(intent);
    drop(lock);
    run.report
}

impl Run<'_> {
    /// Passes over the watch folders until nothing is left to do and nothing is still being
    /// written, or the run has waited as long as it may.
    fn watch(&mut self, watched: &[Watched]) {
        for watch in watched {
            self.remove_stale_scratch(&watch.folder);
        }
        let began = self.machine.clock.now();
        loop {
            let did = self.pass(watched);
            if self.interrupted() {
                return;
            }
            if !did && !self.writing(watched) {
                return;
            }
            let waited = self
                .machine
                .clock
                .now()
                .duration_since(began)
                .unwrap_or_default();
            if waited >= self.machine.limits.run {
                self.note(
                    Level::Warn,
                    "stopped waiting for downloads still being written: the next run goes on",
                );
                return;
            }
            if !did {
                self.wait(self.machine.limits.between_passes);
            }
        }
    }

    /// Waits `time`, in slices short enough to see an interruption.
    fn wait(&mut self, time: Duration) {
        let slice = Duration::from_secs(1);
        let mut left = time;
        while !left.is_zero() && !self.interrupted() {
            let step = left.min(slice);
            self.machine.clock.sleep(step);
            left -= step;
        }
    }

    /// One import pass: every settled item of every watch folder that this run has not handled
    /// yet. Whether anything was done. An item handled once is not handled again in the same run,
    /// even when it is still there (the Trash or the failed folder could not take it): the run
    /// warned about it, and going round again would only repeat that until the cap.
    fn pass(&mut self, watched: &[Watched]) -> bool {
        let mut did = false;
        for watch in watched {
            let Some(importer) = self.machine.importers.get(&watch.system) else {
                continue;
            };
            let Ok(entries) = fs::read_dir(&watch.folder) else {
                continue;
            };
            let mut all: Vec<String> = entries
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| !name.starts_with('.'))
                .collect();
            all.sort();
            let names: Vec<String> = all
                .iter()
                .filter(|name| !is_later_volume(name))
                .cloned()
                .collect();
            let companions: Vec<(String, Vec<PathBuf>)> = names
                .iter()
                .map(|name| (name.clone(), importer.companions(&watch.folder.join(name))))
                .collect();
            let taken: BTreeSet<PathBuf> = companions
                .iter()
                .flat_map(|(_, of)| of.iter().cloned())
                .collect();
            let mut names: Vec<(String, Vec<PathBuf>)> = companions
                .into_iter()
                .filter(|(name, _)| !taken.contains(&watch.folder.join(name)))
                .collect();
            // Stable: by name within each rank.
            names.sort_by_key(|(name, _)| importer.order(&watch.folder.join(name)));
            let now = self.machine.clock.now();
            let has_work = names.iter().any(|(name, _)| {
                let path = watch.folder.join(name);
                !self.handled.contains(&path) && look(&path).settled(now)
            });
            if !has_work || self.holds(&watch.system, importer) {
                continue;
            }
            for (name, companions) in names {
                if self.interrupted() {
                    return did;
                }
                let path = watch.folder.join(&name);
                let now = self.machine.clock.now();
                if self.handled.contains(&path)
                    || !look(&path).settled(now)
                    || !companions
                        .iter()
                        .all(|companion| look(companion).settled(now))
                {
                    continue;
                }
                let volumes: Vec<PathBuf> = later_volumes_of(&name, all.iter().map(String::as_str))
                    .into_iter()
                    .map(|part| watch.folder.join(part))
                    .collect();
                if archive_base(&name).is_some() && path.is_file() {
                    let now = self.machine.clock.now();
                    if !volumes.iter().all(|part| look(part).settled(now)) {
                        continue;
                    }
                    self.archive(&watch.system, importer, &path, &volumes);
                } else {
                    self.loose(&watch.system, importer, &path, &companions);
                }
                self.handled.insert(path);
                did = true;
            }
        }
        did
    }

    /// Whether any item is still being written: not settled, and changed in the last 10 minutes.
    fn writing(&self, watched: &[Watched]) -> bool {
        let now = self.machine.clock.now();
        watched.iter().any(|watch| {
            fs::read_dir(&watch.folder).is_ok_and(|entries| {
                entries
                    .filter_map(Result::ok)
                    .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
                    .any(|entry| {
                        let found = look(&entry.path());
                        !found.settled(now) && found.being_written(now)
                    })
            })
        })
    }

    /// What follows a pass: the notification, and `merge-discs` when one was asked for.
    fn finish(&mut self, intent: &Intent) {
        if let Some((title, body)) = self.report.notification() {
            match self.machine.notify {
                Some(notify) => notify.notify(Urgency::Normal, &title, &body),
                None => {
                    self.warn("notify-send is not installed: no notification was sent".to_owned())
                }
            }
        }
        if !self.report.interrupted {
            self.merge_discs(intent);
        }
        if let Some(why) = self.log.broken.take() {
            self.report.warnings.push(why);
        }
    }
}

impl Run<'_> {
    /// Runs `merge-discs` when the run was given it. What it says is logged; a refusal is no
    /// failure of the import.
    fn merge_discs(&mut self, intent: &Intent) {
        let Some(merge) = &self.machine.merge else {
            return;
        };
        let result = super::super::merge_discs(intent, merge.machine, merge.request);
        let said = super::super::text(&result);
        let worth_saying = result.refusal.is_some()
            || result.interrupted
            || result
                .systems
                .iter()
                .any(|system| !system.outcomes.is_empty());
        if worth_saying {
            self.note(Level::Info, &format!("merge-discs: {}", said.trim_end()));
            self.report.merge = Some(said);
        }
    }
}
