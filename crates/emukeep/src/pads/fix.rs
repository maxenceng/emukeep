use emukeep_core::adapters::restore::{backup, failed};
use emukeep_core::adapters::{
    Adapter, AutoMapEmulator, BindingFix, Install, ProcessList, StagedFile,
};
use emukeep_core::apply::running_refusal;
use emukeep_core::controllers::Verdict;

use super::model::{AutoMapState, AutoMapView, Change, InstallReport, Line, Request};

pub(super) struct Machine<'a> {
    pub processes: &'a dyn ProcessList,
    pub automap: &'a AutoMapView,
}

type At = (usize, usize);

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
    Refused(String),
    Failed(String),
}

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
