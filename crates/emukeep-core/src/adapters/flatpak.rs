//! Where a Flatpak app is installed, shared by the adapters of Flatpak emulators.

use std::fs;
use std::path::{Path, PathBuf};

use super::build::application;
use super::host::Host;

/// A Flatpak installation: where apps are deployed and which `flatpak` flag works on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installation {
    /// The user's, `~/.local/share/flatpak`.
    User,
    /// The machine's, `/var/lib/flatpak`, which changes go through a polkit-guarded helper.
    System,
}

impl Installation {
    /// The flag that makes a `flatpak` command work on this installation.
    pub fn flag(self) -> &'static str {
        match self {
            Self::User => "--user",
            Self::System => "--system",
        }
    }

    /// The installation as a person is told of it: its [`flag`](Self::flag) without the dashes.
    pub fn name(self) -> &'static str {
        self.flag().trim_start_matches('-')
    }
}

/// The ref a deployment holds, as its place under the installation says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deployed {
    pub arch: String,
    pub branch: String,
    /// The commit the app runs: the one `active` links to. A remote ref that moved on a pull is
    /// not it, so `flatpak info` is not asked.
    pub commit: String,
}

/// Where an installed Flatpak app is: the installation it is in, the ref and commit it is
/// deployed from, and the runtime it names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deployment {
    pub installation: Installation,
    /// The installation's folder, which holds `app/`, `runtime/` and `repo/`.
    pub root: PathBuf,
    /// `None` when `active` does not lead to `<arch>/<branch>/<commit>` under `app/<id>`.
    pub deployed: Option<Deployed>,
    /// What the deployment's `metadata` names as its runtime (`org.kde.Platform/x86_64/6.11`).
    pub runtime: Option<String>,
    /// The remote the app was installed from (`flathub`), as its `deploy` file says; `None` when
    /// that cannot be read.
    pub origin: Option<String>,
}

impl Deployment {
    /// The installation's OSTree repo, which a pull fills.
    pub fn repo(&self) -> PathBuf {
        self.root.join("repo")
    }

    fn read(installation: Installation, root: &Path, app_id: &str, active: &Path) -> Self {
        let runtime = fs::read_to_string(active.join("metadata"))
            .ok()
            .and_then(|metadata| application(&metadata, "runtime"));
        Self {
            installation,
            root: root.to_owned(),
            deployed: deployed(root, app_id, active),
            runtime,
            origin: origin(&active.join("deploy")),
        }
    }
}

/// The origin a deployment's `deploy` file names. The file is a GVariant whose first member is
/// the origin's name, a string, so it is the bytes before the first NUL.
fn origin(deploy: &Path) -> Option<String> {
    let bytes = fs::read(deploy).ok()?;
    let end = bytes.iter().position(|byte| *byte == 0)?;
    let name = std::str::from_utf8(&bytes[..end]).ok()?;
    (!name.is_empty()).then(|| name.to_owned())
}

/// The ref `active` is, when it is `<root>/app/<id>/<arch>/<branch>/<commit>` once its links are
/// followed.
fn deployed(root: &Path, app_id: &str, active: &Path) -> Option<Deployed> {
    let real = fs::canonicalize(active).ok()?;
    let under = real.strip_prefix(fs::canonicalize(root).ok()?).ok()?;
    let parts: Vec<&str> = under.iter().filter_map(|part| part.to_str()).collect();
    match parts.as_slice() {
        ["app", id, arch, branch, commit] if *id == app_id => Some(Deployed {
            arch: (*arch).to_owned(),
            branch: (*branch).to_owned(),
            commit: (*commit).to_owned(),
        }),
        _ => None,
    }
}

/// An app's active deployment in one Flatpak installation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Active {
    /// Its `files` dir is the app's `/app`.
    pub path: PathBuf,
    pub deployment: Deployment,
}

/// The active deployment of the app `app_id` in each Flatpak installation that has it: the
/// user's, then the system's.
pub(super) fn active_deployments(host: &Host, app_id: &str) -> Vec<Active> {
    roots(host)
        .into_iter()
        .filter_map(|(installation, root)| {
            let path = root.join("app").join(app_id).join("current/active");
            path.is_dir().then(|| Active {
                deployment: Deployment::read(installation, &root, app_id, &path),
                path,
            })
        })
        .collect()
}

/// Where Flatpak keeps installations: the user's, then the system's.
fn roots(host: &Host) -> Vec<(Installation, PathBuf)> {
    let data = host
        .absolute_env("XDG_DATA_HOME")
        .unwrap_or_else(|| host.home.join(".local/share"));
    let mut roots = vec![(Installation::User, data.join("flatpak"))];
    roots.extend(
        host.flatpak_system
            .clone()
            .map(|root| (Installation::System, root)),
    );
    roots
}
