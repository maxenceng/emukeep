//! A NUS dump (`title.tmd` and `.app` files, as the Wii U's servers hold a title): encrypted, so it
//! cannot live in the MLC. It is moved whole into Cemu's first game path, which Cemu scans for
//! them, with its title id and version read from the header of `title.tmd`. Cemu reads it only
//! with its `title.tik`.

use std::fs;
use std::path::Path;

use super::facts::CemuFacts;
use super::installed::{Shape, Storage, in_game_path, newest};
use super::place::{Described, Target};
use super::title::{from_tmd, installable};
use super::{Job, fail};
use crate::adapters::WiiuTitleId;
use crate::import::pass::Found;
use crate::import::place::free_name;

impl Job<'_> {
    /// Reads the dump's `title.tmd`: what it is, or why it cannot be moved.
    fn describe_dump(&self, folder: &Path) -> Result<Described, Found> {
        let tmd = fs::read(folder.join("title.tmd"))
            .map_err(|err| fail(folder, format!("its title.tmd cannot be read: {err}")))?;
        let title = from_tmd(&tmd).map_err(|why| fail(folder, why))?;
        if !has_app_files(folder) {
            return Err(fail(
                folder,
                "it holds a title.tmd and no .app files: incomplete dump?",
            ));
        }
        if !folder.join("title.tik").is_file() {
            return Err(fail(
                folder,
                "it has no title.tik, without which Cemu cannot read the dump",
            ));
        }
        Ok(Described {
            folder: folder.to_owned(),
            kind: installable(&title.id),
            long_name: None,
            title,
        })
    }

    /// Moves a NUS dump into Cemu's first game path.
    pub(super) fn dump(&self, folder: &Path) -> Vec<Found> {
        let one = match self.describe_dump(folder) {
            Ok(one) => one,
            Err(failure) => return vec![failure],
        };
        let (cemu, game_path) = match &self.facts().cemu {
            Ok(cemu) => match &cemu.game_path {
                Ok(game_path) => (cemu, game_path),
                Err(why) => return vec![fail(folder, why.clone())],
            },
            Err(why) => return vec![fail(folder, why.clone())],
        };
        if !game_path.is_dir() {
            return vec![fail(
                folder,
                format!(
                    "Cemu's game path {} was not found: is its drive connected?",
                    game_path.display()
                ),
            )];
        }
        let target = match target(cemu, game_path, folder, &one.title.id) {
            Ok(target) => target,
            Err(why) => return vec![fail(folder, why)],
        };
        self.place(&one, &target)
    }
}

/// Where the dump of the title `id` goes under the first game path, what is installed there, and
/// the newest copy in the MLC and the other game paths.
fn target(
    cemu: &CemuFacts,
    game_path: &Path,
    folder: &Path,
    id: &WiiuTitleId,
) -> Result<Target, String> {
    let name = folder
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let others = std::iter::once(Storage::Mlc(&cemu.mlc)).chain(
        cemu.game_paths
            .iter()
            .filter(|path| path.as_path() != game_path)
            .map(|path| Storage::GamePath(path)),
    );
    Ok(Target {
        destination: game_path.join(free_name(game_path, &name)),
        installed: in_game_path(game_path, id, Shape::Dump)?,
        elsewhere: newest(others, id)?,
        parent: game_path.to_owned(),
    })
}

/// Whether `folder` holds a `.app` file.
fn has_app_files(folder: &Path) -> bool {
    fs::read_dir(folder).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("app"))
        })
    })
}
