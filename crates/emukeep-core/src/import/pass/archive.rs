//! An archive in a watch folder: its volumes settle together, `7z` extracts it into a scratch
//! folder on the watch folder's own filesystem, and the importer works on the extracted tree.

use std::path::Path;

use super::extract::{Extraction, extract};
use super::importer::Importer;
use super::item::{Handled, Run, display_name};
use super::log::Level;
use super::names::clean_title;

/// What marks a scratch folder as this pass's own. An importer names its scratch folders with it
/// too, so a run that was killed has them removed by the next one.
pub(in crate::import) const SCRATCH_PREFIX: &str = ".emukeep-import-";

impl Run<'_> {
    /// Removes the scratch folders a run that was killed left in `folder`: they hold copies of
    /// archives that are still where they were.
    pub(super) fn remove_stale_scratch(&mut self, folder: &Path) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        for entry in entries.filter_map(Result::ok) {
            let stale = entry
                .file_name()
                .to_string_lossy()
                .starts_with(SCRATCH_PREFIX)
                && entry.file_type().is_ok_and(|kind| kind.is_dir());
            if stale && let Err(why) = std::fs::remove_dir_all(entry.path()) {
                self.warn(format!(
                    "the scratch folder {} cannot be removed: {why}",
                    entry.path().display()
                ));
            } else if stale {
                self.note(
                    Level::Info,
                    &format!(
                        "removed the scratch folder an earlier run left: {}",
                        entry.path().display()
                    ),
                );
            }
        }
    }

    /// Extracts the archive whose first volume is `first`, with the later `parts` beside it, and
    /// imports what is in it. The archive and its volumes are consumed when the importer
    /// imported or skipped something; they go to the failed folder when `7z` cannot extract them,
    /// nothing in them is usable or everything found failed; an interruption leaves them where
    /// they are.
    pub(super) fn archive(
        &mut self,
        system: &str,
        importer: &dyn Importer,
        first: &Path,
        parts: &[std::path::PathBuf],
    ) {
        let name = display_name(first);
        let Some(program) = self.machine.extractor else {
            self.fail_archive(
                system,
                first,
                parts,
                "7z is not installed: archives cannot be extracted until it is",
            );
            return;
        };
        let Some(folder) = first.parent() else {
            return;
        };
        let scratch = match tempfile::Builder::new()
            .prefix(SCRATCH_PREFIX)
            .tempdir_in(folder)
        {
            Ok(scratch) => scratch,
            Err(why) => {
                self.warn(format!(
                    "{name} stays where it is: a scratch folder cannot be made in {}: {why}",
                    folder.display()
                ));
                return;
            }
        };
        match extract(
            program,
            first,
            scratch.path(),
            self.machine.limits.extraction,
            self.machine.interrupted,
        ) {
            Extraction::Interrupted => {
                self.report.interrupted = true;
                self.note(
                    Level::Info,
                    &format!("{name}: interrupted while extracting, left as it is"),
                );
            }
            Extraction::Failed(why) => {
                self.fail_archive(system, first, parts, &format!("extraction failed: {why}"));
            }
            Extraction::Done => {
                let title = clean_title(&name, false);
                let found = importer.import(scratch.path(), &title, self.machine.interrupted);
                match self.apply(system, scratch.path(), &[], &found) {
                    Handled::Nothing => self.fail_archive(
                        system,
                        first,
                        parts,
                        "archive contained no recognised game files",
                    ),
                    Handled::Interrupted => self.report.interrupted = true,
                    Handled::Failed => self.send_archive_to_failed(system, first, parts),
                    Handled::Done => {
                        self.note_leftovers(&name, scratch.path());
                        self.consume(first);
                        for part in parts {
                            self.consume(part);
                        }
                    }
                }
            }
        }
        if let Err(why) = scratch.close() {
            self.warn(format!(
                "the scratch folder of {name} cannot be removed: {why}"
            ));
        }
    }

    /// Sends the archive and every volume to the failed folder, as one failure.
    fn fail_archive(
        &mut self,
        system: &str,
        first: &Path,
        parts: &[std::path::PathBuf],
        reason: &str,
    ) {
        self.record_failure(first, reason);
        self.send_archive_to_failed(system, first, parts);
    }

    /// Moves the archive and every volume to the failed folder. The failure itself is reported by
    /// the caller.
    fn send_archive_to_failed(&mut self, system: &str, first: &Path, parts: &[std::path::PathBuf]) {
        self.send_to_failed(system, first);
        let name = display_name(first);
        for part in parts {
            // The archive is the failure; its volumes follow it without a failure of their own.
            self.note(
                Level::Fail,
                &format!("{}: a volume of {name}, which failed", display_name(part)),
            );
            self.send_to_failed(system, part);
        }
    }

    /// Logs the files the importer left in the extracted tree.
    fn note_leftovers(&mut self, archive: &str, tree: &Path) {
        let mut left = Vec::new();
        let mut pending = vec![tree.to_owned()];
        while let Some(folder) = pending.pop() {
            let Ok(entries) = std::fs::read_dir(&folder) else {
                continue;
            };
            for entry in entries.filter_map(Result::ok) {
                let path = entry.path();
                match entry.file_type() {
                    Ok(kind) if kind.is_dir() => pending.push(path),
                    Ok(_) => left.push(entry.file_name().to_string_lossy().into_owned()),
                    Err(_) => {}
                }
            }
        }
        left.sort();
        if let Some(example) = left.first() {
            self.note(
                Level::Info,
                &format!(
                    "ignored {} extra file(s) from {archive} (e.g. {example})",
                    left.len()
                ),
            );
        }
    }
}
