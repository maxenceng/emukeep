use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::failed;
use super::importer::{Found, Importer};
use super::log::{Level, Log};
use super::names::clean_title;
use super::report::{Failure, Report};
use super::{Machine, Paths, SCRATCH_PREFIX};

pub(super) struct Run<'a> {
    pub(super) machine: &'a Machine<'a>,
    pub(super) paths: &'a Paths<'a>,
    pub(super) log: Log<'a>,
    pub(super) report: Report,
    pub(super) handled: BTreeSet<PathBuf>,
    pub(super) held: BTreeSet<String>,
    pub(super) recovered: BTreeSet<String>,
    pub(super) waiting: BTreeSet<String>,
}

pub(super) enum Handled {
    Nothing,
    Done,
    Failed,
    Interrupted,
}

impl Run<'_> {
    pub(super) fn note(&mut self, level: Level, message: &str) {
        self.log.note(level, message);
    }

    pub(super) fn warn(&mut self, message: String) {
        self.log.note(Level::Warn, &message);
        self.report.warnings.push(message);
    }

    pub(super) fn holds(&mut self, system: &str, importer: &dyn Importer) -> bool {
        let Some(why) = importer.held() else {
            return false;
        };
        if self.held.insert(system.to_owned()) {
            let line = format!("{system}: {why}; its items are left for the next run");
            self.log.note(Level::Skip, &line);
            self.report.held.push(line);
        }
        true
    }

    pub(super) fn interrupted(&mut self) -> bool {
        let came = (self.machine.interrupted)();
        self.report.interrupted |= came;
        came
    }

    pub(super) fn loose(
        &mut self,
        system: &str,
        importer: &dyn Importer,
        path: &Path,
        companions: &[PathBuf],
    ) {
        let name = display_name(path);
        let title = clean_title(&name, path.is_dir());
        let found = importer.import(path, &title, self.machine.interrupted);
        match self.apply(system, path, companions, &found) {
            Handled::Nothing if holds_a_copied_source(path) => {
                self.warn(format!(
                    "{name}: an earlier run moved what it held and was cut short, so it goes to the Trash; check that the game is in ES-DE, or look in {}",
                    failed::root(self.paths.home).display()
                ));
                self.consume(path);
                for companion in companions {
                    self.consume(companion);
                }
            }
            Handled::Nothing => {
                self.fail(
                    system,
                    path,
                    &format!("not a recognised {system} file or folder"),
                );
                for companion in companions {
                    self.send_to_failed(system, companion);
                }
            }
            Handled::Interrupted => self.report.interrupted = true,
            Handled::Failed => {
                self.send_to_failed(system, path);
                for companion in companions {
                    self.send_to_failed(system, companion);
                }
            }
            Handled::Done => {
                self.consume(path);
                for companion in companions {
                    self.consume(companion);
                }
            }
        }
    }

    pub(super) fn apply(
        &mut self,
        system: &str,
        tree: &Path,
        companions: &[PathBuf],
        found: &[Found],
    ) -> Handled {
        let ours = |path: &Path| within(path, tree) || companions.iter().any(|c| c == path);
        if found.is_empty() {
            return Handled::Nothing;
        }
        let mut decisive = found
            .iter()
            .filter(|one| !matches!(one, Found::Warning(_) | Found::Superseded { .. }))
            .peekable();
        if decisive.peek().is_none() {
            return Handled::Nothing;
        }
        let all_failed = decisive.all(|one| matches!(one, Found::Failed { .. }));
        let mut interrupted = false;
        for one in found {
            match one {
                Found::Imported(what) => {
                    self.log.note(Level::Ok, what);
                    self.report.done.push(what.clone());
                }
                Found::AlreadyInLibrary(what) => {
                    self.log.note(Level::Skip, what);
                    self.report.skipped.push(what.clone());
                }
                Found::Failed { path, reason } if all_failed && ours(path) => {
                    self.record_failure(path, reason);
                }
                Found::Failed { path, reason } if ours(path) => {
                    self.fail(system, path, reason);
                }
                Found::Failed { path, reason } => {
                    self.record_failure(path, reason);
                    self.warn(format!(
                        "the importer named {} as failed, which is outside {}: it stays where it is",
                        path.display(),
                        tree.display()
                    ));
                }
                Found::Warning(what) => self.warn(what.clone()),
                Found::Superseded { path, by } => {
                    self.log.note(
                        Level::Info,
                        &format!("{} was replaced by {by}", display_name(path)),
                    );
                    self.consume(path);
                }
                Found::Interrupted => interrupted = true,
            }
        }
        if interrupted {
            Handled::Interrupted
        } else if all_failed {
            Handled::Failed
        } else {
            Handled::Done
        }
    }

    pub(super) fn fail(&mut self, system: &str, path: &Path, reason: &str) {
        self.record_failure(path, reason);
        self.send_to_failed(system, path);
    }

    pub(super) fn record_failure(&mut self, path: &Path, reason: &str) {
        let name = display_name(path);
        self.log.note(Level::Fail, &format!("{name}: {reason}"));
        self.report.failed.push(Failure {
            name,
            reason: reason.to_owned(),
        });
    }

    pub(super) fn send_to_failed(&mut self, system: &str, path: &Path) {
        if path.symlink_metadata().is_err() {
            return;
        }
        let root = failed::root(self.paths.home);
        match failed::move_in(&root, system, path) {
            Ok((_, Some(left))) => self.warn(left),
            Ok((_, None)) => {}
            Err(why) => self.warn(format!("{} stays where it is: {why}", path.display())),
        }
    }

    pub(super) fn consume(&mut self, path: &Path) {
        if path.symlink_metadata().is_err() {
            return;
        }
        if let Err(why) = self.machine.trash.trash(path) {
            self.warn(format!("{} stays where it is: {why}", path.display()));
        }
    }
}

pub(super) fn display_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

fn holds_a_copied_source(folder: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return false;
    };
    entries.filter_map(Result::ok).any(|entry| {
        entry
            .file_name()
            .to_string_lossy()
            .starts_with(SCRATCH_PREFIX)
            || (entry.file_type().is_ok_and(|kind| kind.is_dir())
                && holds_a_copied_source(&entry.path()))
    })
}

fn within(path: &Path, tree: &Path) -> bool {
    path.starts_with(tree)
        && !path
            .components()
            .any(|part| part == std::path::Component::ParentDir)
}
