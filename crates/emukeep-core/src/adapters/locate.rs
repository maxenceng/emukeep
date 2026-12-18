//! Finding which install of an adapter an [`Install`] is, for the adapters that keep their
//! installs as locations.

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::adapter::{Install, InstallKind};
use super::appimage::AppImageRuntime;

/// An install as an adapter finds it, before its version is read.
pub(super) trait Located {
    fn kind(&self) -> InstallKind;

    /// The install as far as the files go, which is what tells one location's install from
    /// another's without reading versions.
    fn files(&self) -> BTreeMap<String, PathBuf>;

    /// The install, with its version read: for an AppImage that runs its own runtime.
    fn install(&self, runtime: &dyn AppImageRuntime) -> Install;
}

/// The location `install` was made from. AppImages share one data root, so they are told apart
/// by their version, which is read only when more than one location has the same files.
pub(super) fn find<L: Located>(
    locations: Vec<L>,
    install: &Install,
    runtime: &dyn AppImageRuntime,
) -> Option<L> {
    let mut same: Vec<L> = locations
        .into_iter()
        .filter(|location| location.kind() == install.kind && location.files() == install.files)
        .collect();
    if same.len() > 1 {
        same.retain(|location| location.install(runtime) == *install);
    }
    same.into_iter().next()
}
