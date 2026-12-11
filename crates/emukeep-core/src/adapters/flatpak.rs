//! Where a Flatpak app is installed, shared by the adapters of Flatpak emulators.

use std::path::PathBuf;

use super::host::Host;

/// The active deployment of the app `app_id` in each Flatpak installation that has it: the
/// user's, then the system's. Its `files` dir is the app's `/app`.
pub(super) fn active_deployments(host: &Host, app_id: &str) -> Vec<PathBuf> {
    roots(host)
        .into_iter()
        .map(|root| root.join("app").join(app_id).join("current/active"))
        .filter(|active| active.is_dir())
        .collect()
}

/// Where Flatpak keeps installations: the user's, then the system's.
fn roots(host: &Host) -> Vec<PathBuf> {
    let data = host
        .absolute_env("XDG_DATA_HOME")
        .unwrap_or_else(|| host.home.join(".local/share"));
    let mut roots = vec![data.join("flatpak")];
    roots.extend(host.flatpak_system.clone());
    roots
}
