//! `pads --fix`: rewriting the bindings that are to be, one target at a time.
//!
//! A target is all or nothing: the files of all its installs are staged in memory, every file
//! about to change is read first, each is saved, and what each holds is read back; a failure at
//! any step puts back the bytes of every file written for the target.

use emukeep_core::adapters::restore::{backup, failed};
use emukeep_core::adapters::{
    Adapter, AutoMapEmulator, BindingFix, Install, ProcessList, StagedFile,
};
use emukeep_core::apply::running_refusal;
use emukeep_core::controllers::Verdict;

use super::model::{AutoMapState, AutoMapView, Change, InstallReport, Line, Request};

/// What a fix reads of the machine.
pub(super) struct Machine<'a> {
    pub processes: &'a dyn ProcessList,
    pub automap: &'a AutoMapView,
}

/// Where a line is: its install and its place among the install's lines.
type At = (usize, usize);

/// Rewrites what `request` asks for in the installs of the target `name`, and records what became
/// of each binding in `reports`, which are the installs' reports in the order of `installs`.
/// Returns what to say of the target as a whole.
pub(super) fn run(
    name: &str,
    adapter: &dyn Adapter,
    installs: &[Install],
    reports: &mut [InstallReport],
    request: &Request<'_>,
    machine: &Machine<'_>,
) -> Vec<String> {
    if !request.fix {
        return Vec::new();
    }
    let wanted = wanted(reports, request);
    if wanted.is_empty() {
        return Vec::new();
    }
    let refuse = |reports: &mut [InstallReport], reason: &str| {
        for &(install, line) in &wanted {
            reports[install].lines[line].change = Change::Refused(reason.to_owned());
        }
        vec![reason.to_owned()]
    };
    if let Some(reason) = automap_refusal(name, machine.automap) {
        return refuse(reports, &reason);
    }
    let state = adapter.is_running(machine.processes);
    if let Some(reason) = running_refusal(name, state, request.force, "pads --fix") {
        return refuse(reports, &reason);
    }
    // A binding the install writes no id for is refused on its own: the others still go.
    let mut writable: Vec<At> = Vec::new();
    for &at in &wanted {
        if reports[at.0].lines[at.1].target.is_some() {
            writable.push(at);
        } else {
            reports[at.0].lines[at.1].change = Change::Refused(
                "this install writes no id for the pad it would name, so it is left as it is"
                    .to_owned(),
            );
        }
    }
    if writable.is_empty() {
        return Vec::new();
    }
    let staged = match stage(adapter, installs, reports, &writable) {
        Ok(staged) => staged,
        Err(reason) => return refuse(reports, &reason),
    };
    match save(adapter, installs, reports, &writable, &staged) {
        Ok(()) => {
            for (install, line) in writable {
                reports[install].lines[line].change = Change::Done;
            }
            Vec::new()
        }
        Err(Unsaved::Refused(reason)) => refuse(reports, &reason),
        Err(Unsaved::Failed(reason)) => {
            for &(install, line) in &writable {
                reports[install].lines[line].change = Change::Failed(reason.clone());
            }
            vec![reason]
        }
    }
}

/// The lines to rewrite: each drifted one, and with `--yes` each stale one that has a pad to be
/// pointed at. A stale one without `--yes` is marked as needing it.
fn wanted(reports: &mut [InstallReport], request: &Request<'_>) -> Vec<At> {
    let mut wanted = Vec::new();
    for (install, report) in reports.iter_mut().enumerate() {
        for (index, line) in report.lines.iter_mut().enumerate() {
            match &line.verdict {
                Some(Verdict::Drifted { .. }) => wanted.push((install, index)),
                Some(Verdict::Stale { .. }) if line.target.is_some() && request.yes => {
                    wanted.push((install, index));
                }
                Some(Verdict::Stale { .. }) if line.target.is_some() => {
                    line.change = Change::NeedsYes;
                }
                _ => {}
            }
        }
    }
    wanted
}

/// Why `name` is not rewritten when EmuDeck's AutoMap rewrites its bindings at each launch.
pub fn automap_refusal(name: &str, view: &AutoMapView) -> Option<String> {
    match view {
        AutoMapView::Known(states) => match states.get(name) {
            Some(AutoMapState { on: true, setting }) => Some(format!(
                "AutoMap is on for {name}: EmuDeck rewrites its pad bindings at each launch and would undo this; turn AutoMap off for {name} in EmuDeck's settings ({setting}) and run again"
            )),
            _ => None,
        },
        AutoMapView::Unreadable(why) => AutoMapEmulator::ALL
            .iter()
            .any(|emulator| emulator.name() == name)
            .then(|| {
                format!(
                    "whether EmuDeck's AutoMap is on for {name} is not known, as its settings could not be read ({why}): AutoMap would undo this fix at the next launch"
                )
            }),
    }
}

/// The files each install's fixes change, staged in memory.
fn stage(
    adapter: &dyn Adapter,
    installs: &[Install],
    reports: &[InstallReport],
    writable: &[At],
) -> Result<Vec<(usize, Vec<StagedFile>)>, String> {
    let mut staged: Vec<(usize, Vec<StagedFile>)> = Vec::new();
    for (index, install) in installs.iter().enumerate() {
        let fixes: Vec<BindingFix> = writable
            .iter()
            .filter(|(of, _)| *of == index)
            .filter_map(|&(of, line)| fix_of(&reports[of].lines[line]))
            .collect();
        if fixes.is_empty() {
            continue;
        }
        let files = adapter
            .stage_binding_fixes(install, &fixes)
            .map_err(|err| err.to_string())?;
        staged.push((index, files));
    }
    // Installs that share a file each stage it: the same bytes are one write, different ones are
    // two writes to one destination, of which one would win.
    let mut seen: Vec<&StagedFile> = Vec::new();
    for file in staged.iter().flat_map(|(_, files)| files) {
        match seen.iter().find(|earlier| earlier.path == file.path) {
            Some(earlier) if earlier.bytes != file.bytes => {
                return Err(format!(
                    "two installs would write different ids to {}",
                    file.path.display()
                ));
            }
            Some(_) => {}
            None => seen.push(file),
        }
    }
    Ok(staged)
}

fn fix_of(line: &Line) -> Option<BindingFix> {
    Some(BindingFix {
        binding: line.binding.clone(),
        new: line.target.as_ref()?.id.clone(),
    })
}

enum Unsaved {
    /// Nothing was written.
    Refused(String),
    /// Something was written, and is put back as far as it could be.
    Failed(String),
}

/// Saves every changed file once, then reads each install's bindings again and checks each
/// rewritten one holds its new id.
fn save(
    adapter: &dyn Adapter,
    installs: &[Install],
    reports: &[InstallReport],
    writable: &[At],
    staged: &[(usize, Vec<StagedFile>)],
) -> Result<(), Unsaved> {
    let mut files: Vec<&StagedFile> = Vec::new();
    for file in staged.iter().flat_map(|(_, files)| files) {
        if file.changed() && !files.iter().any(|done| done.path == file.path) {
            files.push(file);
        }
    }
    let mut backups = Vec::new();
    for file in &files {
        // Taken before anything is written, so a file that cannot be read stops the target.
        backups.push(backup(&file.path, false).map_err(Unsaved::Refused)?);
    }
    for (index, file) in files.iter().enumerate() {
        file.save()
            .map_err(|err| Unsaved::Failed(failed(&backups[..index], &err.to_string())))?;
    }
    for (index, install) in installs.iter().enumerate() {
        let wanted: Vec<&Line> = writable
            .iter()
            .filter(|(of, _)| *of == index)
            .map(|&(of, line)| &reports[of].lines[line])
            .collect();
        read_back(adapter, install, &wanted, &files)
            .map_err(|reason| Unsaved::Failed(failed(&backups, &reason)))?;
    }
    Ok(())
}

/// Whether each rewritten binding is in its file now with the id it was rewritten to, and each
/// file `saved` can be read again. A file the run did not write is no concern of the read-back,
/// however it reads.
fn read_back(
    adapter: &dyn Adapter,
    install: &Install,
    lines: &[&Line],
    saved: &[&StagedFile],
) -> Result<(), String> {
    if lines.is_empty() {
        return Ok(());
    }
    let now = adapter.bindings(install).map_err(|err| err.to_string())?;
    for line in lines {
        let Some(target) = &line.target else { continue };
        let holds = now.found.iter().any(|binding| {
            binding.file == line.binding.file
                && binding.place == line.binding.place
                && binding.slot == line.binding.slot
                && binding.written == target.id
        });
        if !holds {
            return Err(format!(
                "{} reads {} as something else than {} after saving: the file changed under emukeep",
                line.binding.file.display(),
                line.binding.place,
                target.id
            ));
        }
    }
    if let Some(file) = now
        .unreadable
        .iter()
        .find(|file| saved.iter().any(|done| done.path == file.file))
    {
        return Err(format!(
            "{} could not be read back: {}",
            file.file.display(),
            file.reason
        ));
    }
    Ok(())
}
