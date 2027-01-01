use std::path::Path;

use crate::adapters::Installation;

pub const REMOTE: &str = "flathub";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    pub commit: String,
    pub runtime: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lookup {
    Missing(String),
    Failed(String),
}

pub trait Flatpak {
    fn installed_apps(&self, installation: Installation) -> Result<Option<Vec<String>>, String>;

    fn branches(
        &self,
        installation: Installation,
        remote: &str,
        app_id: &str,
    ) -> Result<Vec<String>, String>;

    fn remote_info(
        &self,
        installation: Installation,
        remote: &str,
        app_ref: &str,
        commit: Option<&str>,
    ) -> Result<Remote, Lookup>;

    fn runtime_download(
        &self,
        installation: Installation,
        remote: &str,
        runtime: &str,
    ) -> Result<u64, String>;

    fn has_runtime(&self, runtime: &str) -> Result<bool, String>;

    fn pull(&self, installation: Installation, app_ref: &str, commit: &str) -> Result<(), String>;

    fn deploy(&self, installation: Installation, app_ref: &str, commit: &str)
    -> Result<(), String>;

    fn install_runtime(
        &self,
        installation: Installation,
        remote: &str,
        runtime: &str,
    ) -> Result<(), String>;

    fn checkout(&self, repo: &Path, commit: &str, to: &Path) -> Result<(), String>;
}
