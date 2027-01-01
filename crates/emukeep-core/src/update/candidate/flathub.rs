use std::fs;
use std::path::{Path, PathBuf};

use super::chosen::Candidate;
use crate::adapters::{Adapter, Deployed, Install};
use crate::intent::Intent;
use crate::update::flatpak::{Flatpak, Lookup, REMOTE};
use crate::update::report::{Builds, Report};

pub struct Flathub<'a> {
    pub cache: &'a Path,
    pub flatpak: &'a dyn Flatpak,
    pub interrupted: &'a dyn Fn() -> bool,
}

pub struct Obtained {
    pub candidate: Candidate,
    checkout: Option<Checkout>,
}

impl Obtained {
    pub fn kept(candidate: Candidate) -> Self {
        Self {
            candidate,
            checkout: None,
        }
    }

    pub fn discard(mut self) -> Result<(), String> {
        self.checkout.take().map_or(Ok(()), Checkout::delete)
    }

    #[must_use]
    pub fn finish(mut self, report: Report) -> Report {
        match self.checkout.take().map(Checkout::delete) {
            Some(Err(why)) => report.noting(why),
            _ => report,
        }
    }
}

struct Checkout(PathBuf);

impl Checkout {
    fn delete(self) -> Result<(), String> {
        self.remove()
    }

    fn remove(&self) -> Result<(), String> {
        match fs::remove_dir_all(&self.0) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => {
                return Err(format!(
                    "the checkout {} was left behind: {err}",
                    self.0.display()
                ));
            }
        }
        if let Some(parent) = self.0.parent() {
            let _ = fs::remove_dir(parent);
        }
        Ok(())
    }
}

impl Drop for Checkout {
    fn drop(&mut self) {
        let _ = self.remove();
    }
}

impl Candidate {
    pub fn following(
        intent: &Intent,
        adapter: &dyn Adapter,
        emulator: &str,
        fetcher: &super::Fetcher<'_>,
        flathub: &Flathub<'_>,
    ) -> Result<Obtained, Box<Report>> {
        match adapter.launched() {
            Some(install) if install.deployment().is_some() => {
                from_flathub(intent, adapter, emulator, &install, flathub)
            }
            _ => Self::from_channel(intent, emulator, fetcher).map(Obtained::kept),
        }
    }
}

fn from_flathub(
    intent: &Intent,
    adapter: &dyn Adapter,
    emulator: &str,
    install: &Install,
    flathub: &Flathub<'_>,
) -> Result<Obtained, Box<Report>> {
    let refused = |why: String| Box::new(Report::refused(emulator, why));
    let unavailable = |why: String| {
        Box::new(Report::inconclusive(
            emulator,
            format!("no candidate: {why}"),
        ))
    };
    let (Some(deployment), Some(app_id)) = (install.deployment(), app_id(install)) else {
        return Err(refused(format!("{emulator} is no Flatpak install")));
    };
    if let Err(unsupported) = adapter.probe_recipe(install) {
        return Err(refused(format!(
            "{emulator} cannot be probed: {unsupported}"
        )));
    }
    let Some(deployed) = &deployment.deployed else {
        return Err(refused(format!(
            "the installed commit of {emulator} cannot be read: its active deployment is no link to a commit"
        )));
    };
    if let Some(origin) = deployment
        .origin
        .as_deref()
        .filter(|origin| *origin != REMOTE)
    {
        return Err(refused(format!(
            "{emulator} is installed from the remote \"{origin}\", and a Flatpak's candidate is only taken from {REMOTE}"
        )));
    }
    let flatpak = flathub.flatpak;
    let installation = deployment.installation;
    let channel = intent.update_channel(emulator);
    if channel.off_branch(&deployed.branch) {
        return Err(match flatpak.branches(installation, REMOTE, &app_id) {
            Ok(branches) => refused(format!(
                "{emulator} is installed on branch {}, and the channel \"{}\" is not it: the branches Flathub has: {}",
                deployed.branch,
                channel.name,
                branches.join(", ")
            )),
            Err(why) => unavailable(format!("Flathub cannot be reached: {why}")),
        });
    }
    if let Some(pin) = &channel.pin
        && !is_commit(pin)
    {
        return Err(refused(format!(
            "the pin \"{pin}\" is no Flathub commit id: a Flatpak's pin is a commit, 64 lowercase hexadecimal digits"
        )));
    }
    let Some(app_ref) = install.app_ref() else {
        return Err(refused(format!(
            "the ref {emulator} is installed from cannot be read"
        )));
    };
    let remote = match flatpak.remote_info(installation, REMOTE, &app_ref, channel.pin.as_deref()) {
        Ok(remote) => remote,
        Err(Lookup::Missing(_)) => {
            return Err(refused(format!(
                "Flathub has no commit {} of {app_ref}",
                channel.pin.as_deref().unwrap_or("tip")
            )));
        }
        Err(Lookup::Failed(why)) => {
            return Err(unavailable(format!("Flathub cannot be reached: {why}")));
        }
    };
    let commit = remote.commit;
    if !is_commit(&commit) {
        return Err(unavailable(format!(
            "Flathub named \"{commit}\" as the commit of {app_ref}, which is no commit id"
        )));
    }
    if commit == deployed.commit {
        return Err(Box::new(
            Report::refused(
                emulator,
                format!("nothing to probe: {commit} is the installed commit"),
            )
            .about(builds(adapter, install, deployed, &commit)),
        ));
    }
    let stopped = || Box::new(Report::inconclusive(emulator, "the probe was interrupted"));
    if (flathub.interrupted)() {
        return Err(stopped());
    }
    flatpak
        .pull(installation, &app_ref, &commit)
        .map_err(|why| unavailable(format!("the pull of commit {commit} failed: {why}")))?;
    if (flathub.interrupted)() {
        return Err(stopped());
    }
    let dir = flathub.cache.join(emulator).join(&commit);
    let checkout = Checkout(dir.clone());
    checkout.remove().map_err(unavailable)?;
    if let Some(parent) = dir.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| unavailable(format!("{}: {err}", parent.display())))?;
    }
    flatpak
        .checkout(&deployment.repo(), &commit, &dir)
        .map_err(|why| unavailable(format!("the checkout of commit {commit} failed: {why}")))?;
    Ok(Obtained {
        candidate: Candidate {
            path: dir,
            source: format!(
                "Flathub commit {commit} of {app_ref}, pulled without deploying and checked out"
            ),
            tag: None,
            commit: Some(commit),
            installation: Some(installation),
        },
        checkout: Some(checkout),
    })
}

fn app_id(install: &Install) -> Option<String> {
    match &install.start {
        Some(crate::adapters::StartCommand::Flatpak { app_id, .. }) => Some(app_id.clone()),
        _ => None,
    }
}

fn is_commit(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn builds(
    adapter: &dyn Adapter,
    install: &Install,
    deployed: &Deployed,
    candidate: &str,
) -> Builds {
    let version = install
        .version
        .as_ref()
        .zip(adapter.version_scheme())
        .map(|(version, scheme)| scheme.format(version));
    let mut builds = Builds::new("", "", "").commits(&deployed.commit, candidate);
    builds.installed = version;
    builds
}
