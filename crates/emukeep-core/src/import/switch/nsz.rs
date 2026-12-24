//! Decompressing with the user's `nsz`: `nsz -D -o <scratch> --keys <Eden's keys> <file>`, into a
//! scratch folder beside the file, and the `.nsp` or `.xci` it makes is what is imported.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use super::library::extension_of;
use crate::import::tool::{self, Ran};

/// What decompressing one file came to.
pub(super) enum Decompressed {
    /// The file `nsz` made. The scratch folder it is in goes when this does.
    Made {
        file: PathBuf,
        _scratch: tempfile::TempDir,
    },
    Failed(String),
    Interrupted,
}

/// What marks a scratch folder as this importer's own, the same as the pass's, so a run that was
/// killed has it removed by the next one when it is in a watch folder.
const SCRATCH_PREFIX: &str = ".emukeep-import-";

/// How long `nsz` may take on one file.
const LIMIT: Duration = Duration::from_secs(2 * 3600);

/// Runs `program` on `file`. `keys` is Eden's keys folder, when there is an Eden.
pub(super) fn decompress(
    program: &Path,
    keys: Option<&Path>,
    file: &Path,
    interrupted: &dyn Fn() -> bool,
) -> Decompressed {
    let Some(folder) = file.parent() else {
        return Decompressed::Failed("nsz has nowhere to write".to_owned());
    };
    let scratch = match tempfile::Builder::new()
        .prefix(SCRATCH_PREFIX)
        .tempdir_in(folder)
    {
        Ok(scratch) => scratch,
        Err(why) => {
            return Decompressed::Failed(format!(
                "a scratch folder for nsz cannot be made in {}: {why}",
                folder.display()
            ));
        }
    };
    let mut command = Command::new(program);
    command.arg("-D").arg("-o").arg(scratch.path());
    if let Some(keys) = keys {
        command.arg("--keys").arg(keys);
    }
    command.arg(file);
    match tool::run(command, "nsz", LIMIT, interrupted) {
        Ran::Interrupted => return Decompressed::Interrupted,
        Ran::Failed(why) => return Decompressed::Failed(format!("nsz failed: {why}")),
        Ran::Done => {}
    }
    match made_in(scratch.path()) {
        Some(file) => Decompressed::Made {
            file,
            _scratch: scratch,
        },
        None => Decompressed::Failed("nsz produced no .nsp or .xci file".to_owned()),
    }
}

/// The `.nsp` or `.xci` in `folder`, wherever nsz put it.
fn made_in(folder: &Path) -> Option<PathBuf> {
    let mut pending = vec![folder.to_owned()];
    while let Some(next) = pending.pop() {
        for entry in std::fs::read_dir(&next).ok()?.filter_map(Result::ok) {
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(path);
            } else if matches!(extension_of(&path).as_deref(), Some("nsp" | "xci")) {
                return Some(path);
            }
        }
    }
    None
}
