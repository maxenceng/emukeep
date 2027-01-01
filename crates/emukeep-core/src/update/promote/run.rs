use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use sha2::{Digest, Sha256};

use super::backup::Backup;
use super::followed::updates_itself;
use super::installed::{Installed, InstalledBuild, UNKNOWN};
use super::others::other_flatpaks;
use super::outcome::{Done, Outcome, UpdateReport};
use super::program::{promote_program, restore_program};
use super::steps::{Age, Followed, Promotable, UpdateSteps};
use super::store::Store;
use crate::notify::{Notify, Urgency};
use crate::update::candidate::{Candidate, utc};
use crate::update::flatpak::Flatpak;
use crate::update::report::{Report, Verdict};

pub const BACKUPS_KEPT: usize = 8;

#[derive(Debug, Clone, Copy)]
pub struct UpdateRequest<'a> {
    pub emulators: &'a [String],
    pub accept_inconclusive: bool,
    pub allow_downgrade: bool,
    pub now: u64,
}

pub struct UpdateMachine<'a> {
    pub steps: &'a dyn UpdateSteps,
    pub store: &'a Store,
    pub flatpak: &'a dyn Flatpak,
    pub notify: &'a dyn Notify,
    pub interrupted: &'a dyn Fn() -> bool,
}

pub fn update_all(request: &UpdateRequest<'_>, machine: &UpdateMachine<'_>) -> UpdateReport {
    let mut report = UpdateReport::default();
    if let Some(why) = machine.steps.frontend_running() {
        report.postponed = Some(why);
        return report;
    }
    let mut installed = match Installed::read(machine.store) {
        Ok(installed) => installed,
        Err(why) => {
            let names = names(request, machine);
            report.emulators = names
                .into_iter()
                .map(|emulator| Done {
                    emulator,
                    outcome: Outcome::Failed(format!("the installed record cannot be read: {why}")),
                })
                .collect();
            list_others(request, machine, &mut report);
            notify(&report, machine);
            return report;
        }
    };
    let run = Run {
        request,
        machine,
        name: run_name(request.now),
        date: date(request.now),
    };
    for emulator in names(request, machine) {
        let outcome = if (machine.interrupted)() {
            Outcome::Interrupted("not started: the run was interrupted".to_owned())
        } else {
            run.one(&emulator, &mut installed)
        };
        report.emulators.push(Done { emulator, outcome });
    }
    if let Err(why) = installed.write(machine.store) {
        report
            .notes
            .push(format!("the installed record could not be written: {why}"));
    }
    if let Err(why) = Backup::prune(machine.store, BACKUPS_KEPT) {
        report
            .notes
            .push(format!("old config backups could not be deleted: {why}"));
    }
    list_others(request, machine, &mut report);
    notify(&report, machine);
    report
}

fn list_others(
    request: &UpdateRequest<'_>,
    machine: &UpdateMachine<'_>,
    report: &mut UpdateReport,
) {
    if !request.emulators.is_empty() {
        return;
    }
    match other_flatpaks(machine.flatpak, &machine.steps.handled_flatpaks()) {
        Ok(others) => report.other_flatpaks = others,
        Err(why) => report.notes.push(format!(
            "the other installed Flatpaks cannot be listed: {why}"
        )),
    }
}

fn names(request: &UpdateRequest<'_>, machine: &UpdateMachine<'_>) -> Vec<String> {
    let mut names = if request.emulators.is_empty() {
        machine.steps.every_target()
    } else {
        request.emulators.to_vec()
    };
    let mut seen = std::collections::BTreeSet::new();
    names.retain(|name| seen.insert(name.clone()));
    names
}

pub(super) fn run_name(now: u64) -> String {
    date(now).replace(['-', ':'], "")
}

fn date(now: u64) -> String {
    utc(now).trim_end_matches(" UTC").replace(' ', "T") + "Z"
}

struct Run<'a> {
    request: &'a UpdateRequest<'a>,
    machine: &'a UpdateMachine<'a>,
    name: String,
    date: String,
}

struct Promotion<'a> {
    followed: &'a Followed,
    candidate: &'a Candidate,
    built: InstalledBuild,
    restore: Option<Backup>,
}

impl Run<'_> {
    fn one(&self, emulator: &str, installed: &mut Installed) -> Outcome {
        let steps = self.machine.steps;
        if !updates_itself(emulator)
            && let Some(why) = steps.running(emulator)
        {
            return Outcome::Running(why);
        }
        let followed = match steps.followed(emulator) {
            Ok(followed) => followed,
            Err(why) => return Outcome::NotUpdated(why),
        };
        if let Err(why) = steps.admitted(emulator) {
            return Outcome::Failed(why);
        }
        let obtained = match steps.obtain(emulator) {
            Ok(obtained) => obtained,
            Err(report) => return no_candidate(&report),
        };
        let candidate = obtained.candidate.clone();
        let outcome = self.judged(emulator, &followed, &candidate, installed);
        match (outcome, obtained.discard()) {
            (Outcome::Updated { from, to, source }, Err(why)) => Outcome::Updated {
                from,
                to,
                source: format!("{source}; {why}"),
            },
            (outcome, _) => outcome,
        }
    }

    fn judged(
        &self,
        emulator: &str,
        followed: &Followed,
        candidate: &Candidate,
        installed: &mut Installed,
    ) -> Outcome {
        let steps = self.machine.steps;
        let candidate_sha = match &followed.promotable {
            Promotable::Program { .. } => match sha256(&candidate.path) {
                Ok(sha) => Some(sha),
                Err(why) => return Outcome::Failed(why),
            },
            Promotable::Flatpak { .. } => None,
        };
        let current = match self.current_build(followed, candidate, candidate_sha.as_deref()) {
            Ok(current) => current,
            Err(why) => return Outcome::Failed(why),
        };
        if !installed
            .get(emulator)
            .is_some_and(|recorded| is_build(recorded, &current))
        {
            installed.set(emulator, current.clone());
        }
        if is_same(
            &current,
            candidate_sha.as_deref(),
            candidate.commit.as_deref(),
        ) {
            return Outcome::Current(format!(
                "the candidate is the installed build ({})",
                current.label()
            ));
        }
        let age = steps.candidate_version(emulator, candidate);
        let restore = match &age {
            Age::Older(version) => match self.downgrade(emulator, followed, version) {
                Ok(backup) => Some(backup),
                Err(outcome) => return outcome,
            },
            Age::Newer(_) => {
                if let Some(outcome) = self.gate(emulator, candidate) {
                    return outcome;
                }
                None
            }
        };
        if (self.machine.interrupted)() {
            return Outcome::Interrupted("the run was interrupted before the promotion".to_owned());
        }
        let version = match &age {
            Age::Older(version) | Age::Newer(Some(version)) => Some(version.clone()),
            Age::Newer(None) => None,
        };
        let built = InstalledBuild {
            version: version.unwrap_or_else(|| UNKNOWN.to_owned()),
            tag: candidate.tag.clone(),
            sha256: candidate_sha,
            commit: candidate.commit.clone(),
            source: candidate.source.clone(),
            date: self.date.clone(),
        };
        let previous = installed.get(emulator).cloned().unwrap_or(current);
        let promotion = Promotion {
            followed,
            candidate,
            built,
            restore,
        };
        let outcome = self.promote(emulator, &promotion, &previous);
        if matches!(outcome, Outcome::Updated { .. }) {
            installed.set(emulator, promotion.built);
        }
        outcome
    }

    fn current_build(
        &self,
        followed: &Followed,
        candidate: &Candidate,
        candidate_sha: Option<&str>,
    ) -> Result<InstalledBuild, String> {
        Ok(match &followed.promotable {
            Promotable::Program { path } => {
                let sha = sha256(path)?;
                if Some(sha.as_str()) == candidate_sha {
                    InstalledBuild {
                        version: followed
                            .version
                            .clone()
                            .unwrap_or_else(|| UNKNOWN.to_owned()),
                        tag: candidate.tag.clone(),
                        sha256: Some(sha),
                        commit: None,
                        source: candidate.source.clone(),
                        date: self.date.clone(),
                    }
                } else {
                    InstalledBuild::unknown(Some(sha), None, &self.date)
                }
            }
            Promotable::Flatpak {
                installed_commit, ..
            } => InstalledBuild::unknown(None, Some(installed_commit.clone()), &self.date),
        })
    }

    fn gate(&self, emulator: &str, candidate: &Candidate) -> Option<Outcome> {
        let report = self.machine.steps.probe(emulator, candidate);
        match &report.verdict {
            Verdict::Intact => None,
            Verdict::Affected => Some(Outcome::HeldBack(
                report
                    .entries
                    .iter()
                    .filter(|judged| !judged.class.holds())
                    .map(|judged| match &judged.game {
                        Some(game) => format!("{} (game {game})", judged.entry.key),
                        None => judged.entry.key.to_string(),
                    })
                    .collect(),
            )),
            Verdict::Inconclusive(why) if !self.request.accept_inconclusive => {
                Some(Outcome::Inconclusive(why.clone()))
            }
            Verdict::Inconclusive(_) => None,
            Verdict::Refused(why) => {
                Some(Outcome::NoUpdate(format!("check-update refused it: {why}")))
            }
        }
    }

    fn downgrade(
        &self,
        emulator: &str,
        followed: &Followed,
        version: &str,
    ) -> Result<Backup, Outcome> {
        let installed = followed.version.as_deref().unwrap_or(UNKNOWN);
        if !self.request.allow_downgrade {
            return Err(Outcome::NoUpdate(format!(
                "the candidate {version} is older than the installed {installed}: --allow-downgrade installs it"
            )));
        }
        Backup::from_version(self.machine.store, emulator, version).ok_or_else(|| {
            Outcome::NoUpdate(format!(
                "the candidate {version} is older than the installed {installed}, and no config backup was taken while {emulator} had {version}: a downgrade is not installed without one"
            ))
        })
    }

    fn promote(
        &self,
        emulator: &str,
        promotion: &Promotion<'_>,
        previous: &InstalledBuild,
    ) -> Outcome {
        let machine = self.machine;
        let followed = promotion.followed;
        let from = followed
            .version
            .clone()
            .unwrap_or_else(|| previous.version.clone());
        let backup = match Backup::take(
            machine.store,
            &self.name,
            emulator,
            &from,
            &followed.files,
            &followed.folders,
        ) {
            Ok(backup) => backup,
            Err(why) => return Outcome::Failed(format!("the config backup failed: {why}")),
        };
        let staging = machine.store.staging(emulator);
        if let Err(why) = keep_previous(&staging, &backup, emulator, previous) {
            let _ = fs::remove_dir_all(&staging);
            return Outcome::Failed(format!("the rollback store could not be written: {why}"));
        }
        let promoted = match &followed.promotable {
            Promotable::Program { path } => {
                promote_program(path, &promotion.candidate.path, &staging)
            }
            Promotable::Flatpak {
                installation,
                app_ref,
                ..
            } => match &promotion.candidate.commit {
                Some(commit) => machine.flatpak.deploy(*installation, app_ref, commit),
                None => Err("the candidate names no commit to deploy".to_owned()),
            },
        };
        if let Err(why) = promoted {
            let _ = fs::remove_dir_all(&staging);
            return Outcome::Failed(format!(
                "the promotion failed, and the installed build is unchanged: {why}"
            ));
        }
        let put_back = || self.put_back(emulator, followed, &backup);
        if (machine.interrupted)() {
            return Outcome::Interrupted(put_back());
        }
        if let Some(downgrade) = &promotion.restore
            && let Err(why) = downgrade.restore()
        {
            return Outcome::Failed(format!(
                "the config backup from {} could not be restored: {why}; {}",
                downgrade.version(),
                put_back()
            ));
        }
        let applied = machine.steps.apply(emulator);
        if (machine.interrupted)() {
            return Outcome::Interrupted(put_back());
        }
        match applied {
            Ok(_) => {
                let source = match settle(&staging, &machine.store.rollback(emulator)) {
                    Ok(()) => promotion.candidate.source.clone(),
                    Err(why) => format!(
                        "{}; the previous build could not be kept for a rollback: {why}",
                        promotion.candidate.source
                    ),
                };
                Outcome::Updated {
                    from: if from == UNKNOWN {
                        previous.label().to_owned()
                    } else {
                        from
                    },
                    to: promotion.built.label().to_owned(),
                    source,
                }
            }
            Err(why) => Outcome::Failed(format!("apply failed: {why}; {}", put_back())),
        }
    }

    fn put_back(&self, emulator: &str, followed: &Followed, backup: &Backup) -> String {
        let staging = self.machine.store.staging(emulator);
        let build = match &followed.promotable {
            Promotable::Program { path } => restore_program(path, &staging),
            Promotable::Flatpak {
                installation,
                app_ref,
                installed_commit,
            } => self
                .machine
                .flatpak
                .deploy(*installation, app_ref, installed_commit),
        };
        let config = backup.restore();
        if build.is_ok() {
            let _ = fs::remove_dir_all(&staging);
        }
        match (build, config) {
            (Ok(()), Ok(())) => "the previous build and the config backup were put back".to_owned(),
            (Err(why), Ok(())) => format!(
                "the config backup was put back, and the previous build could not be: {why}"
            ),
            (Ok(()), Err(why)) => {
                format!("the previous build was put back, and the config could not be: {why}")
            }
            (Err(build), Err(config)) => format!(
                "neither the previous build ({build}) nor the config ({config}) could be put back"
            ),
        }
    }
}

fn keep_previous(
    keep: &Path,
    backup: &Backup,
    emulator: &str,
    previous: &InstalledBuild,
) -> Result<(), String> {
    match fs::remove_dir_all(keep) {
        Ok(()) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err(format!("{}: {err}", keep.display())),
    }
    fs::create_dir_all(keep).map_err(|err| format!("{}: {err}", keep.display()))?;
    backup.keep_in(keep)?;
    let mut record = Installed::default();
    record.set(emulator, previous.clone());
    record.write_at(&keep.join(super::rollback::PREVIOUS))
}

fn settle(staging: &Path, keep: &Path) -> Result<(), String> {
    let folder = keep
        .parent()
        .ok_or_else(|| format!("{} has no folder", keep.display()))?;
    fs::create_dir_all(folder).map_err(|err| format!("{}: {err}", folder.display()))?;
    let old = keep.with_extension("old");
    let _ = fs::remove_dir_all(&old);
    match fs::rename(keep, &old) {
        Ok(()) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err(format!("{}: {err}", keep.display())),
    }
    fs::rename(staging, keep).map_err(|err| format!("{}: {err}", keep.display()))?;
    let _ = fs::remove_dir_all(&old);
    Ok(())
}

fn is_build(recorded: &InstalledBuild, current: &InstalledBuild) -> bool {
    match (&current.sha256, &current.commit) {
        (Some(sha), _) => recorded.sha256.as_ref() == Some(sha),
        (None, Some(commit)) => recorded.commit.as_ref() == Some(commit),
        (None, None) => false,
    }
}

fn is_same(current: &InstalledBuild, sha: Option<&str>, commit: Option<&str>) -> bool {
    match (sha, commit) {
        (Some(sha), _) => current.sha256.as_deref() == Some(sha),
        (None, Some(commit)) => current.commit.as_deref() == Some(commit),
        (None, None) => false,
    }
}

fn no_candidate(report: &Report) -> Outcome {
    let builds = &report.builds;
    if builds.installed_commit.is_some() && builds.installed_commit == builds.candidate_commit {
        return Outcome::Current("the newest commit on Flathub is the installed one".to_owned());
    }
    match &report.verdict {
        Verdict::Refused(why) | Verdict::Inconclusive(why) => Outcome::Failed(why.clone()),
        Verdict::Intact | Verdict::Affected => {
            Outcome::Failed("no candidate could be had".to_owned())
        }
    }
}

fn sha256(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|err| format!("{}: {err}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut chunk = vec![0_u8; 1 << 16];
    loop {
        let read = std::io::Read::read(&mut file, &mut chunk)
            .map_err(|err| format!("{}: {err}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&chunk[..read]);
    }
    let mut hex = String::new();
    for byte in hasher.finalize() {
        let _ = write!(hex, "{byte:02x}");
    }
    Ok(hex)
}

fn notify(report: &UpdateReport, machine: &UpdateMachine<'_>) {
    let notify = machine.notify;
    let mut updated = Vec::new();
    let mut failed = Vec::new();
    for done in &report.emulators {
        let name = &done.emulator;
        match &done.outcome {
            Outcome::HeldBack(keys) => notify.notify(
                Urgency::Normal,
                &format!("{name} update held back"),
                &format!("The new build would not keep: {}", keys.join(", ")),
            ),
            Outcome::Updated { from, to, .. } => updated.push(format!("{name}: {from} → {to}")),
            Outcome::Failed(why) | Outcome::Interrupted(why) => {
                failed.push(format!("{name}: {why}"))
            }
            _ => {}
        }
    }
    if !failed.is_empty() {
        notify.notify(
            Urgency::Critical,
            "Emulator update had problems",
            &failed.join("\n"),
        );
    } else if !updated.is_empty() {
        notify.notify(
            Urgency::Normal,
            "Emulators updated",
            &format!("{}\nYour settings were re-applied.", updated.join("\n")),
        );
    }
}
