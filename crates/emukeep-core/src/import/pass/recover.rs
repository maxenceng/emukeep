use super::importer::{Found, Importer};
use super::item::{Run, display_name};
use super::log::Level;

impl Run<'_> {
    pub(super) fn recover_all(&mut self) {
        let importers = self.machine.importers;
        for system in importers.systems() {
            if self.interrupted() {
                return;
            }
            if let Some(importer) = importers.get(system) {
                self.recover(system, importer);
            }
        }
    }

    pub(super) fn recover(&mut self, system: &str, importer: &dyn Importer) {
        if self.recovered.contains(system) {
            return;
        }
        if let Some(why) = importer.held() {
            if !self.waiting.contains(system)
                && importer.recovery().is_some_and(|recovery| recovery.waiting)
            {
                let line =
                    format!("{system}: {why}; an interrupted update is left for the next run");
                self.log.note(Level::Skip, &line);
                self.report.held.push(line);
                self.waiting.insert(system.to_owned());
            }
            return;
        }
        self.recovered.insert(system.to_owned());
        let Some(recovery) = importer.recovery() else {
            return;
        };
        for one in (recovery.finish)() {
            match one {
                Found::Imported(what) => {
                    self.log.note(Level::Ok, &what);
                    self.report.done.push(what);
                }
                Found::Warning(what) => self.warn(what),
                Found::Superseded { path, by } => {
                    self.log.note(
                        Level::Info,
                        &format!("{} was replaced by {by}", display_name(&path)),
                    );
                    self.consume(&path);
                }
                Found::AlreadyInLibrary(what) => {
                    self.log.note(Level::Skip, &what);
                    self.report.skipped.push(what);
                }
                Found::Failed { path, reason } => self.record_failure(&path, &reason),
                Found::Interrupted => self.report.interrupted = true,
            }
        }
    }
}
