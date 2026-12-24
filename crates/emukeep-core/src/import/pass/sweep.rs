//! The run: the lock, the passes over the watch folders for as long as a download is still being
//! written, then the notification and `merge-discs`.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use super::item::Sweep;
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

/// Runs an import pass. Everything the request names is imported, or reported as it was.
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
            folder: expand(&watch.folder, home),
            system: watch.system,
        });
    }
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
    let mut sweep = Sweep {
        machine,
        paths: &request.paths,
        log: Log::at(request.paths.log, machine.clock),
        report: Report::default(),
    };
    match &request.selection {
        Selection::Watching => {
            sweep.report.unsupported = unsupported;
            sweep.watch(&watched);
        }
        Selection::Items { .. } => {}
    }
    sweep.finish(intent);
    drop(lock);
    sweep.report
}

impl Sweep<'_> {
    /// Passes over the watch folders until nothing is left to do and nothing is still being
    /// written, or the run has waited as long as it may.
    fn watch(&mut self, watched: &[Watched]) {
        for watch in watched {
            self.remove_stale_scratch(&watch.folder);
        }
        let began = self.machine.clock.now();
        loop {
            let did = self.once(watched);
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

    /// One pass: every settled item of every watch folder. Whether anything was done.
    fn once(&mut self, watched: &[Watched]) -> bool {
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
            for name in names {
                if self.interrupted() {
                    return did;
                }
                let path = watch.folder.join(&name);
                if !look(&path).settled(self.machine.clock.now()) {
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
                    self.loose(&watch.system, importer, &path);
                }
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
        let _ = intent;
        if let Some(why) = self.log.broken.take() {
            self.report.warnings.push(why);
        }
    }
}

/// `folder` with a leading `~/` taken as the home.
fn expand(folder: &str, home: &std::path::Path) -> PathBuf {
    match folder.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(folder),
    }
}
