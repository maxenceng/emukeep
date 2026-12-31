//! What a Flathub candidate needs of Flatpak and OSTree, as a seam: asking the remote, pulling a
//! commit without deploying it, installing a runtime, and checking a commit out. The real one is
//! [`system`](super::system); the engine is tested with a fake, so no test reaches Flathub.

use std::path::Path;

use crate::adapters::Installation;

/// The remote an app is followed on. Flathub is the only one `--candidate` knows.
pub const REMOTE: &str = "flathub";

/// What the remote says of a commit of an app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    /// The commit: the tip of the branch, or the one asked for.
    pub commit: String,
    /// The runtime its `metadata` names (`org.kde.Platform/x86_64/6.11`).
    pub runtime: Option<String>,
}

/// Why the remote could not say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lookup {
    /// The remote has no such ref or commit.
    Missing(String),
    /// It could not be asked: no network, a slow answer, a failing `flatpak`.
    Failed(String),
}

/// Flatpak and OSTree, as far as a candidate goes.
pub trait Flatpak {
    /// The ref (`app/<id>/<arch>/<branch>`) of every app in the installation; `None` when there is
    /// no `flatpak`. An error when what is installed cannot be told whole.
    fn installed_apps(&self, installation: Installation) -> Result<Option<Vec<String>>, String>;

    /// The branches the remote has of the app `app_id`.
    fn branches(
        &self,
        installation: Installation,
        remote: &str,
        app_id: &str,
    ) -> Result<Vec<String>, String>;

    /// What the remote says of `app_ref` (`app/<id>/<arch>/<branch>`) at `commit`, or at its tip
    /// when there is none.
    fn remote_info(
        &self,
        installation: Installation,
        remote: &str,
        app_ref: &str,
        commit: Option<&str>,
    ) -> Result<Remote, Lookup>;

    /// How many bytes downloading `runtime` (`org.kde.Platform/x86_64/6.11`) takes.
    fn runtime_download(
        &self,
        installation: Installation,
        remote: &str,
        runtime: &str,
    ) -> Result<u64, String>;

    /// Whether `runtime` is installed in any installation.
    fn has_runtime(&self, runtime: &str) -> Result<bool, String>;

    /// Pulls `commit` of `app_ref` into the installation's repo, and deploys nothing:
    /// `flatpak update --no-deploy --commit=<commit> --noninteractive`.
    fn pull(&self, installation: Installation, app_ref: &str, commit: &str) -> Result<(), String>;

    /// Deploys `commit` of `app_ref` in the installation, pulling it first if the repo lacks it,
    /// with no prompt: `flatpak update --commit=<commit> --noninteractive --assumeyes`. A system
    /// installation asks polkit, and a refusal is the error.
    fn deploy(&self, installation: Installation, app_ref: &str, commit: &str)
    -> Result<(), String>;

    /// Installs `runtime` for real in the installation, with no prompt.
    fn install_runtime(
        &self,
        installation: Installation,
        remote: &str,
        runtime: &str,
    ) -> Result<(), String>;

    /// Checks the whole of `commit` out of `repo` into `to`: `ostree checkout -U`.
    fn checkout(&self, repo: &Path, commit: &str, to: &Path) -> Result<(), String>;
}
