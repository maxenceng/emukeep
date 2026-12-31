//! Disc images (`.iso`). A decrypted image is placed in ES-DE's `ps3` folder as `<Title>.iso` when
//! the installed RPCS3 boots images, else extracted with `7z` into a `<Title>.ps3/` disc folder. An
//! encrypted Redump image takes its `.dkey`: placed as it is with the key beside it, named after it,
//! when RPCS3 boots encrypted images (it looks for `<image stem>.dkey` beside the image), else
//! decrypted with the user's PS3Dec first.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::found::extension_of;
use super::iso::Iso;
use super::library::BY_IMAGE;
use super::{Job, dkey, fail, folder::DECRYPTED, name_of};
use crate::adapters::version::Ability;
use crate::import::pass::{Found, SCRATCH_PREFIX};
use crate::import::place::{Moved, move_file};
use crate::import::sfo::Sfo;
use crate::import::tool::{self, Ran};
use crate::import::undo::Journal;

/// The `.dkey` of `image`'s own name beside it, in any case.
pub(super) fn key_beside(image: &Path) -> Option<PathBuf> {
    let stem = image.file_stem()?.to_string_lossy().into_owned();
    let folder = image.parent()?;
    let mut keys: Vec<PathBuf> = fs::read_dir(folder)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            extension_of(path).as_deref() == Some("dkey")
                && path
                    .file_stem()
                    .is_some_and(|s| s.to_string_lossy() == stem)
                && path.is_file()
        })
        .collect();
    keys.sort();
    keys.into_iter().next()
}

/// What is read of an image before anything is done with it.
struct Inspected {
    sfo: Option<Sfo>,
    encrypted: bool,
}

/// Reads `image`'s `PARAM.SFO` (which an encrypted image may not give) and whether its
/// `EBOOT.BIN` is encrypted.
fn inspect(image: &Path) -> Result<Inspected, String> {
    let mut iso = Iso::open(image)?;
    let eboot = iso.read("PS3_GAME/USRDIR/EBOOT.BIN", 4)?.ok_or_else(|| {
        "it is not a PS3 disc image: it has no PS3_GAME/USRDIR/EBOOT.BIN".to_owned()
    })?;
    let sfo = iso
        .read("PS3_GAME/PARAM.SFO", 64 * 1024)?
        .and_then(|bytes| Sfo::parse(&bytes).ok());
    Ok(Inspected {
        sfo,
        encrypted: eboot.as_slice() != DECRYPTED,
    })
}

impl Job<'_> {
    /// A disc image, with the keys of its tree to pick from.
    pub(super) fn image(&self, image: &Path, keys: &[PathBuf]) -> Vec<Found> {
        let inspected = match inspect(image) {
            Ok(inspected) => inspected,
            Err(why) => return vec![fail(image, why)],
        };
        let library = match self.library() {
            Ok(library) => library,
            Err(why) => return vec![fail(image, why)],
        };
        let id = inspected
            .sfo
            .as_ref()
            .and_then(|sfo| sfo.title_id().map(str::to_owned));
        if let Some(id) = &id {
            match super::library::entry_for(&library, id) {
                Ok(Some(entry)) => {
                    return vec![Found::AlreadyInLibrary(format!(
                        "{} ({id}, already in the library as {})",
                        name_of(image),
                        entry.name
                    ))];
                }
                Ok(None) => {}
                Err(why) => return vec![fail(image, why)],
            }
        }
        let rpcs3 = match self.rpcs3() {
            Ok(rpcs3) => rpcs3,
            Err(why) => return vec![fail(image, why)],
        };
        let stem = name_of(image);
        let stem = stem
            .rsplit_once('.')
            .map_or(stem.as_str(), |(stem, _)| stem)
            .to_owned();
        let title = self.title_for(inspected.sfo.as_ref().and_then(Sfo::title), &stem);
        if !inspected.encrypted {
            return self.decrypted(image, image, None, &title, id.as_deref(), "");
        }
        let Some(key) = key_beside(image).or_else(|| match keys {
            [only] => Some(only.clone()),
            _ => None,
        }) else {
            return vec![fail(
                image,
                "it is encrypted and no .dkey was found: put the Redump .dkey beside it, named after it",
            )];
        };
        let hex = match dkey::read(&key) {
            Ok(hex) => hex,
            Err(why) => {
                return vec![
                    fail(&key, why),
                    fail(
                        image,
                        format!("its key {} is not a disc key", name_of(&key)),
                    ),
                ];
            }
        };
        let lacks = match rpcs3.lacks(Ability::BootsEncryptedIso) {
            Ok(Some(lacks)) => lacks,
            Ok(None) => {
                return self.place_image(
                    image,
                    Some(&key),
                    &title,
                    id.as_deref(),
                    " (encrypted, with its key)",
                );
            }
            Err(err) => return vec![fail(image, err.to_string())],
        };
        let program = match &self.importer.options.ps3dec {
            Ok(program) => program.clone(),
            Err(missing) => {
                return vec![fail(
                    image,
                    format!("{missing}: it is encrypted and {lacks}, so it has to be decrypted"),
                )];
            }
        };
        let folder = image.parent().unwrap_or(self.tree);
        let scratch = match tempfile::Builder::new()
            .prefix(SCRATCH_PREFIX)
            .tempdir_in(folder)
        {
            Ok(scratch) => scratch,
            Err(err) => {
                return vec![fail(
                    image,
                    format!(
                        "a scratch folder cannot be made in {}: {err}",
                        folder.display()
                    ),
                )];
            }
        };
        let out = scratch.path().join(format!("{stem}.iso"));
        let mut command = Command::new(&program);
        command.arg("d").arg("key").arg(&hex).arg(image).arg(&out);
        let failed = |why: String| {
            let reason = format!("decryption with {} failed: {why}", name_of(&key));
            vec![fail(image, reason.clone()), fail(&key, reason)]
        };
        match tool::run(
            command,
            "PS3Dec",
            self.importer.options.waits.image,
            self.interrupted,
        ) {
            Ran::Done => {}
            Ran::Interrupted => return vec![Found::Interrupted],
            Ran::Failed(why) => return failed(why),
        }
        match inspect(&out) {
            Ok(made) if !made.encrypted => {}
            Ok(_) => {
                return failed("the image it made is still encrypted (a wrong key?)".to_owned());
            }
            Err(why) => return failed(format!("the image it made cannot be read: {why}")),
        }
        let how = format!(" (decrypted with PS3Dec because {lacks})");
        self.decrypted(&out, image, Some(&scratch), &title, id.as_deref(), &how)
    }

    /// A decrypted image at `image`, which is `source` or what was made from it in `scratch`.
    fn decrypted(
        &self,
        image: &Path,
        source: &Path,
        scratch: Option<&tempfile::TempDir>,
        title: &str,
        id: Option<&str>,
        how: &str,
    ) -> Vec<Found> {
        let Ok(rpcs3) = self.rpcs3() else {
            return vec![fail(source, "RPCS3 was not found")];
        };
        let lacks = match rpcs3.lacks(Ability::BootsIso) {
            Ok(Some(lacks)) => lacks,
            Ok(None) => return self.place_image_from(image, source, None, title, id, how),
            Err(err) => return vec![fail(source, err.to_string())],
        };
        let Some(program) = &self.importer.options.seven_zip else {
            return vec![fail(
                source,
                format!("7z is not on PATH: {lacks}, so the image has to be extracted"),
            )];
        };
        let folder = image.parent().unwrap_or(self.tree);
        let made;
        let into = match scratch {
            Some(scratch) => scratch.path().join("extracted"),
            None => {
                made = match tempfile::Builder::new()
                    .prefix(SCRATCH_PREFIX)
                    .tempdir_in(folder)
                {
                    Ok(made) => made,
                    Err(err) => {
                        return vec![fail(
                            source,
                            format!(
                                "a scratch folder cannot be made in {}: {err}",
                                folder.display()
                            ),
                        )];
                    }
                };
                made.path().join("extracted")
            }
        };
        let mut command = Command::new(program);
        command
            .arg("x")
            .arg("-y")
            .arg(format!("-o{}", into.display()))
            .arg(image);
        match tool::run(
            command,
            "7z",
            self.importer.options.waits.image,
            self.interrupted,
        ) {
            Ran::Done => {}
            Ran::Interrupted => return vec![Found::Interrupted],
            Ran::Failed(why) => return vec![fail(source, format!("7z cannot extract it: {why}"))],
        }
        if !super::found::is_disc_folder(&into) {
            return vec![fail(
                source,
                "the extracted image holds no PS3_GAME/PARAM.SFO",
            )];
        }
        let how = format!("{how} (extracted because {lacks})");
        match self.place_disc_folder(&into, Some((source, &how))) {
            Ok(found) | Err(found) => found,
        }
    }

    /// Places `image` (and `key` beside it) in ES-DE's `ps3` folder and lists it.
    fn place_image(
        &self,
        image: &Path,
        key: Option<&Path>,
        title: &str,
        id: Option<&str>,
        how: &str,
    ) -> Vec<Found> {
        self.place_image_from(image, image, key, title, id, how)
    }

    fn place_image_from(
        &self,
        image: &Path,
        source: &Path,
        key: Option<&Path>,
        title: &str,
        id: Option<&str>,
        how: &str,
    ) -> Vec<Found> {
        let library = match self.library() {
            Ok(library) => library,
            Err(why) => return vec![fail(source, why)],
        };
        let extensions: &[&str] = if key.is_some() {
            &["iso", "dkey"]
        } else {
            &["iso"]
        };
        let stem = library.free_stem(title, extensions);
        let file = format!("{stem}.iso");
        let mut journal = Journal::default();
        let undo = |journal: Journal, reason: String| {
            let mut reason = reason;
            for problem in journal.undo() {
                reason.push_str("; ");
                reason.push_str(&problem);
            }
            vec![fail(source, reason)]
        };
        if let Some(key) = key {
            let placed = library.roms.join(format!("{stem}.dkey"));
            match move_file(key, &placed, &|| false) {
                Moved::Done => journal.moved(key.to_owned(), placed),
                Moved::Interrupted => return vec![Found::Interrupted],
                Moved::Failed(why) => return vec![fail(key, why)],
            }
        }
        let destination = library.roms.join(&file);
        match move_file(image, &destination, self.interrupted) {
            Moved::Done => journal.moved(image.to_owned(), destination),
            Moved::Interrupted => {
                let problems = journal.undo();
                if problems.is_empty() {
                    return vec![Found::Interrupted];
                }
                return vec![fail(
                    source,
                    format!("interrupted, and {}", problems.join("; ")),
                )];
            }
            Moved::Failed(why) => return undo(journal, why),
        }
        if let Err(why) = library.add_entry(&file, title, BY_IMAGE, &mut journal) {
            return undo(journal, why);
        }
        vec![Found::Imported(format!(
            "{title} ({}) placed as {file} in {}{how}",
            id.unwrap_or("no serial"),
            library.roms.display()
        ))]
    }
}
