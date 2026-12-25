//! A decrypted folder (`code/app.xml` and `meta/meta.xml`): installed into the MLC at
//! `usr/title/<first 8 hex>/<last 8 hex>`, where Cemu's own install puts it, as a base game, an
//! update or DLC, told by the type word of the title id in `app.xml`.

use std::fs;
use std::path::{Path, PathBuf};

use super::installed::{Storage, in_mlc, newest};
use super::place::{Described, Target};
use super::put::entry_named;
use super::title::{from_app_xml, installable, long_name};
use super::{Job, fail};
use crate::adapters::{WiiuContentType, WiiuTitleId};
use crate::import::pass::Found;

impl Job<'_> {
    /// Reads the folder's `app.xml` and `meta.xml`: what it is, or why it cannot be installed.
    fn describe_folder(&self, folder: &Path) -> Result<Described, Found> {
        let read = |relative: &str| {
            fs::read_to_string(folder.join(relative))
                .map_err(|err| fail(folder, format!("its {relative} cannot be read: {err}")))
        };
        let title = from_app_xml(&read("code/app.xml")?).map_err(|why| fail(folder, why))?;
        let kind = installable(&title.id);
        let Some(kind) = kind else {
            return Err(fail(
                folder,
                format!(
                    "its title type is {} ({}): only base (00050000), update (0005000e) and DLC (0005000c) are imported",
                    title.id.high(),
                    title.id.as_str()
                ),
            ));
        };
        if kind != WiiuContentType::Dlc && !has_rpx(&folder.join("code")) {
            return Err(fail(
                folder,
                "its code folder holds no .rpx: encrypted or incomplete dump?",
            ));
        }
        Ok(Described {
            folder: folder.to_owned(),
            long_name: long_name(&read("meta/meta.xml")?),
            title,
            kind: Some(kind),
        })
    }

    /// Installs a decrypted folder into the MLC.
    pub(super) fn folder(&self, folder: &Path) -> Vec<Found> {
        let one = match self.describe_folder(folder) {
            Ok(one) => one,
            Err(failure) => return vec![failure],
        };
        let (mlc, game_paths) = match &self.facts().cemu {
            Ok(cemu) => (&cemu.mlc, &cemu.game_paths),
            Err(why) => return vec![fail(folder, why.clone())],
        };
        if !mlc.is_dir() {
            return vec![fail(
                folder,
                format!(
                    "Cemu's MLC folder {} was not found: is its drive connected?",
                    mlc.display()
                ),
            )];
        }
        let target = match target(mlc, game_paths, &one.title.id) {
            Ok(target) => target,
            Err(why) => return vec![fail(folder, why)],
        };
        self.place(&one, &target)
    }
}

/// Where the title with `id` goes in the MLC, what is installed there, and the newest copy in
/// Cemu's game paths.
fn target(mlc: &Path, game_paths: &[PathBuf], id: &WiiuTitleId) -> Result<Target, String> {
    let titles = mlc.join("usr/title");
    let parent = entry_named(&titles, id.high())?.unwrap_or_else(|| titles.join(id.high()));
    Ok(Target {
        destination: parent.join(id.low()),
        installed: in_mlc(mlc, id)?,
        elsewhere: newest(game_paths.iter().map(|path| Storage::GamePath(path)), id)?,
        parent,
    })
}

/// Whether `code` holds a `.rpx`.
fn has_rpx(code: &Path) -> bool {
    fs::read_dir(code).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("rpx"))
        })
    })
}
