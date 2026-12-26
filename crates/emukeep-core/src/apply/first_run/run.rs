//! Making the first runs of a target: the folders and seeds before the start, the seeds removed
//! after it, and everything the run made removed when it did not finish.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::need::{Pending, lacking, there};
use super::{FirstRun, Start, how};
use crate::adapters::{Adapter, ProbeRecipe, StartCommand, describe};
use crate::intent::NativeKey;

/// Starts each of `pending`. Nothing is started unless every one of them can be. The reason, when
/// one cannot or did not finish; what it made is removed.
pub(crate) fn run(
    first_run: &dyn FirstRun,
    target: &str,
    adapter: &dyn Adapter,
    pending: &[Pending],
) -> Result<(), String> {
    let ways = pending
        .iter()
        .map(|one| how(adapter, &one.install))
        .collect::<Result<Vec<_>, _>>()?;
    for (one, (command, recipe)) in pending.iter().zip(&ways) {
        first_run.guarded(&mut || make(first_run, target, adapter, one, command, recipe))?;
    }
    Ok(())
}

fn make(
    first_run: &dyn FirstRun,
    target: &str,
    adapter: &dyn Adapter,
    pending: &Pending,
    command: &StartCommand,
    recipe: &ProbeRecipe,
) -> Result<(), String> {
    let written = pending.paths();
    // Taken before anything is made: what a run that fails may remove.
    let mut absent: Vec<PathBuf> = Vec::new();
    for path in pending.install.files.values().chain(&written) {
        if !there(path) && !absent.contains(path) {
            absent.push(path.clone());
        }
    }
    let mut made = Vec::new();
    let result = folders(recipe, &written, &mut made)
        .and_then(|()| seed(adapter, pending, recipe))
        .and_then(|seeded| {
            first_run.start(&Start {
                target,
                command,
                recipe,
                written: &written,
            })?;
            if first_run.interrupted() {
                return Err("the first run was interrupted".to_owned());
            }
            if let Some(path) = written.iter().find(|path| !path.is_file()) {
                return Err(format!("it was closed without writing {}", path.display()));
            }
            unseed(adapter, pending, &seeded)
        });
    result.map_err(|why| match remove(&absent, &made) {
        Ok(()) => why,
        Err(left) => format!("{why}; {left}"),
    })
}

/// Makes the folders the recipe asks for and those the config files are watched in, listing in
/// `made` the ones that were not there, the outermost first.
fn folders(
    recipe: &ProbeRecipe,
    written: &[PathBuf],
    made: &mut Vec<PathBuf>,
) -> Result<(), String> {
    let parents = written.iter().filter_map(|path| path.parent());
    for folder in recipe.folders.iter().map(PathBuf::as_path).chain(parents) {
        let mut missing: Vec<&Path> = folder
            .ancestors()
            .take_while(|folder| !there(folder))
            .collect();
        missing.reverse();
        made.extend(missing.into_iter().map(Path::to_path_buf));
        fs::create_dir_all(folder)
            .map_err(|err| format!("{} could not be made: {err}", folder.display()))?;
    }
    Ok(())
}

/// Writes the recipe's seeds into each file of theirs that is not there, and says which keys went
/// into which file.
fn seed(
    adapter: &dyn Adapter,
    pending: &Pending,
    recipe: &ProbeRecipe,
) -> Result<Vec<(String, Vec<NativeKey>)>, String> {
    let mut seeded: Vec<(String, Vec<NativeKey>)> = Vec::new();
    for (key, _) in &recipe.seed {
        if seeded.iter().any(|(file, _)| *file == key.file)
            || lacking(adapter, &pending.install, &key.file).is_none()
        {
            continue;
        }
        let mut open = adapter
            .new_config(&pending.install, &key.file)
            .map_err(describe)?;
        let mut keys = Vec::new();
        for (key, value) in recipe.seed.iter().filter(|(k, _)| k.file == key.file) {
            open.codec
                .set(key, value)
                .map_err(|err| describe(err.into()))?;
            keys.push(key.clone());
        }
        open.save().map_err(describe)?;
        seeded.push((key.file.clone(), keys));
    }
    Ok(seeded)
}

/// Removes the seeded keys from the config the target wrote.
fn unseed(
    adapter: &dyn Adapter,
    pending: &Pending,
    seeded: &[(String, Vec<NativeKey>)],
) -> Result<(), String> {
    for (file, keys) in seeded {
        let mut open = adapter.open(&pending.install, file).map_err(describe)?;
        for key in keys {
            open.codec.unset(key).map_err(|err| describe(err.into()))?;
        }
        if open.changed() {
            open.save().map_err(describe)?;
        }
    }
    Ok(())
}

/// Removes the files that were not there before the run, then each folder it made that is left
/// empty. What cannot be removed is said, as the next apply would take it for a config.
fn remove(files: &[PathBuf], folders: &[PathBuf]) -> Result<(), String> {
    let mut left = Vec::new();
    for file in files {
        match fs::remove_file(file) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => left.push(format!("{}: {err}", file.display())),
        }
    }
    for folder in folders.iter().rev() {
        // One that holds something else stays.
        let _ = fs::remove_dir(folder);
    }
    if left.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "what it left could not be removed, remove it by hand: {}",
            left.join(", ")
        ))
    }
}
