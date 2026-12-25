//! One item of a watch folder: handed to the importer, and what becomes of it after.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::failed;
use super::importer::{Found, Importer};
use super::log::{Level, Log};
use super::names::clean_title;
use super::report::{Failure, Report};
use super::{Machine, Paths};

/// An import run in progress: what it reads, its log, what it has reported so far and the items
/// it has handled.
pub(super) struct Run<'a> {
    pub(super) machine: &'a Machine<'a>,
    pub(super) paths: &'a Paths<'a>,
    pub(super) log: Log<'a>,
    pub(super) report: Report,
    pub(super) handled: BTreeSet<PathBuf>,
    /// The systems whose items were found waiting in this run, said once each.
    pub(super) waited: BTreeSet<String>,
}

/// What the importer's answers add up to.
pub(super) enum Handled {
    /// Nothing in the tree was recognised.
    Nothing,
    /// Something was found, and done with.
    Done,
    /// Everything found failed: the whole item goes to the failed folder, as it was.
    Failed,
    /// The run was interrupted before the importer was through.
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

    /// Whether the items of `system` must wait for a later run: when they must, it is logged and
    /// reported the first time in the run.
    pub(super) fn held(&mut self, system: &str, importer: &dyn Importer) -> bool {
        let Some(why) = importer.waiting() else {
            return false;
        };
        if self.waited.insert(system.to_owned()) {
            let line = format!("{system}: {why}; its items are left for the next run");
            self.log.note(Level::Skip, &line);
            self.report.waiting.push(line);
        }
        true
    }

    pub(super) fn interrupted(&mut self) -> bool {
        let came = (self.machine.interrupted)();
        self.report.interrupted |= came;
        came
    }

    /// Imports a file or a folder as it was downloaded, with the files beside it that belong to it.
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

    /// Records what the importer found in `tree` (with the `companions` beside it), and moves to the
    /// failed folder what it failed.
    /// When everything found failed, nothing is moved here: the caller sends the whole item to the
    /// failed folder, since that is what a retry starts from. A failed path outside `tree` is
    /// reported and left where it is: the pass moves nothing it did not hand over.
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

    /// Sends `path` to the failed folder and reports why. What cannot be moved stays where it is.
    pub(super) fn fail(&mut self, system: &str, path: &Path, reason: &str) {
        self.record_failure(path, reason);
        self.send_to_failed(system, path);
    }

    /// Logs and reports that `path` failed, for `reason`.
    pub(super) fn record_failure(&mut self, path: &Path, reason: &str) {
        let name = display_name(path);
        self.log.note(Level::Fail, &format!("{name}: {reason}"));
        self.report.failed.push(Failure {
            name,
            reason: reason.to_owned(),
        });
    }

    /// Moves `path` to the failed folder of `system`, when it is still there.
    pub(super) fn send_to_failed(&mut self, system: &str, path: &Path) {
        if path.symlink_metadata().is_err() {
            return;
        }
        let root = failed::root(self.paths.home);
        if let Err(why) = failed::move_in(&root, system, path) {
            self.warn(format!("{} stays where it is: {why}", path.display()));
        }
    }

    /// Sends what is left of a source that was imported or skipped to the Trash.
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

/// Whether `path` is `tree` or inside it, read as written: a `..` anywhere is never inside.
fn within(path: &Path, tree: &Path) -> bool {
    path.starts_with(tree)
        && !path
            .components()
            .any(|part| part == std::path::Component::ParentDir)
}
