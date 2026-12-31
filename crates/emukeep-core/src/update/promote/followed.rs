//! The install `update` follows, read from its adapter: the one `launch` starts, when it is an
//! AppImage of an emulator with releases to download or a Flatpak from Flathub. Every other
//! install is left to whatever installed it, with the reason.

use std::collections::BTreeSet;

use super::steps::{Age, Followed, Promotable};
use crate::adapters::version::Version;
use crate::adapters::{Adapter, Install, InstallKind, StartCommand};
use crate::intent::{Intent, Scope, TargetKind};
use crate::update::candidate::{Candidate, has_release};
use crate::update::flatpak::REMOTE;

/// The targets that have an updater of their own, which `update` leaves them to.
const SELF_UPDATING: [&str; 2] = ["esde", "vita3k"];

/// Why [`followed`] gives no install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// emukeep does not promote this target as it is installed, so something else may update it.
    Never(String),
    /// It cannot be told now, or nothing of it is found: it may be one emukeep promotes, so
    /// nothing else may update it.
    NotNow(String),
}

impl Refusal {
    /// What a person is told.
    pub fn into_reason(self) -> String {
        match self {
            Self::Never(why) | Self::NotNow(why) => why,
        }
    }
}

/// Whether `target` has an updater of its own.
pub(super) fn updates_itself(target: &str) -> bool {
    SELF_UPDATING.contains(&target)
}

/// The install of `emulator` that `update` promotes, or why emukeep does not update it.
pub fn followed(
    intent: &Intent,
    emulator: &str,
    adapter: Option<&dyn Adapter>,
) -> Result<Followed, Refusal> {
    use Refusal::{Never, NotNow};

    let Some(target) = intent.targets().get(emulator) else {
        return Err(Never(format!("the intent names no emulator {emulator}")));
    };
    if updates_itself(emulator) {
        return Err(Never(
            "it updates itself, while the update check in its settings is on".to_owned(),
        ));
    }
    match target.kind {
        TargetKind::Emulator => {}
        TargetKind::Frontend => {
            return Err(Never(format!(
                "{emulator} is a frontend: emukeep updates emulators only"
            )));
        }
        TargetKind::Generic => {
            return Err(Never(format!(
                "{emulator} is a generic target, with no probe to check an update against"
            )));
        }
    }
    let adapter = adapter.ok_or_else(|| Never(format!("emukeep has no adapter for {emulator}")))?;
    let install = adapter.launched().ok_or_else(|| {
        let why = format!("no install of {emulator} is found");
        if adapter.can_probe() {
            NotNow(why)
        } else {
            Never(why)
        }
    })?;
    refused_as_installed(emulator, adapter, &install)?;
    let promotable = match (&install.start, install.deployment()) {
        (Some(StartCommand::Flatpak { .. }), Some(deployment)) => {
            let deployed = deployment.deployed.as_ref().ok_or_else(|| {
                NotNow(format!("the installed commit of {emulator} cannot be read"))
            })?;
            let app_ref = install.app_ref().ok_or_else(|| {
                NotNow(format!(
                    "the ref {emulator} is installed from cannot be read"
                ))
            })?;
            Promotable::Flatpak {
                installation: deployment.installation,
                app_ref,
                installed_commit: deployed.commit.clone(),
            }
        }
        (Some(StartCommand::Program { program, .. }), _)
            if install.kind == InstallKind::AppImage =>
        {
            if !has_release(emulator) {
                return Err(Never(format!(
                    "{emulator} publishes no AppImage release to update from"
                )));
            }
            Promotable::Program {
                path: program.clone(),
            }
        }
        _ => {
            return Err(Never(format!(
                "{emulator} is a {} install: emukeep updates an AppImage or a Flathub install, and leaves this one to whatever installed it",
                kind_name(install.kind)
            )));
        }
    };
    let mut files = BTreeSet::new();
    for file in install.files.keys() {
        if let Ok(path) = adapter.file_path(&install, file) {
            files.insert(path);
        }
    }
    for entry in intent.entries_of(emulator) {
        if let Scope::Game { id, .. } = &entry.scope
            && let Ok(path) = adapter.game_file(&install, id, &entry.key.file)
        {
            files.insert(path);
        }
    }
    Ok(Followed {
        promotable,
        version: install
            .version
            .as_ref()
            .zip(adapter.version_scheme())
            .map(|(version, scheme)| scheme.format(version)),
        files: files.into_iter().collect(),
        folders: Vec::new(),
    })
}

/// Refuses an install of `emulator` that `check-update` cannot probe, or a Flatpak from a remote
/// emukeep does not update from.
pub(super) fn refused_as_installed(
    emulator: &str,
    adapter: &dyn Adapter,
    install: &Install,
) -> Result<(), Refusal> {
    // Nothing is promoted without `check-update`'s gate, so an install it cannot probe is not
    // updated, whatever its kind.
    if let Err(unsupported) = adapter.probe_recipe(install) {
        let why = format!(
            "check-update cannot probe this install of {emulator} ({unsupported}), and nothing is updated without it"
        );
        // An adapter also refuses an install that went away since it was found.
        return Err(if adapter.installs().contains(install) {
            Refusal::Never(why)
        } else {
            Refusal::NotNow(why)
        });
    }
    match install
        .deployment()
        .and_then(|deployment| deployment.origin.as_deref())
    {
        Some(origin) if origin != REMOTE => Err(Refusal::Never(format!(
            "{emulator} is installed from the remote \"{origin}\", and emukeep updates a Flatpak only from {REMOTE}"
        ))),
        _ => Ok(()),
    }
}

/// The candidate's version against `installed`: the build's own, else its release's tag.
pub fn age(adapter: &dyn Adapter, installed: Option<&Version>, candidate: &Candidate) -> Age {
    let scheme = adapter.version_scheme();
    let version = adapter
        .read_build(&candidate.path)
        .ok()
        .and_then(|build| build.version)
        .or_else(|| {
            candidate
                .tag
                .as_deref()
                .zip(scheme)
                .and_then(|(tag, scheme)| scheme.parse(tag))
        });
    let text = version
        .as_ref()
        .zip(scheme)
        .map(|(version, scheme)| scheme.format(version));
    match (version, installed, text) {
        (Some(version), Some(installed), Some(text)) if &version < installed => Age::Older(text),
        (_, _, text) => Age::Newer(text),
    }
}

fn kind_name(kind: InstallKind) -> &'static str {
    match kind {
        InstallKind::AppImage => "AppImage",
        InstallKind::Flatpak => "Flatpak",
        InstallKind::Native => "native",
        InstallKind::Portable => "portable",
        InstallKind::Tarball => "tarball",
        _ => "declared",
    }
}
