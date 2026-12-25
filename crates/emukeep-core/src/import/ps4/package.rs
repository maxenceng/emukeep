//! `.pkg` packages, extracted by the user's `ps4-pkg-tool <package> <scratch>` into a scratch
//! folder beside the package.
//!
//! The tool's exit is not trusted: a truncated package makes it exit 0 having printed
//! `Extraction complete` and left a folder named with spaces, and a file with no PKG header makes
//! it exit 1 printing an empty `Failed to open PKG:`. A package was extracted only when the tool
//! exited 0 and exactly one folder holding `sce_sys/param.sfo` is left; anything else fails with
//! the tool's last line, and the scratch folder goes.

use std::fs::{self, File};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::found::is_extracted;
use super::place::Unit;
use super::{Job, fail};
use crate::import::pass::{Found, SCRATCH_PREFIX};
use crate::import::tool::{self, Ran};

/// Free space an extraction needs on top of 1.1 times the package: a gibibyte.
const SPARE: u128 = 1 << 30;

/// How deep below the scratch folder a folder holding `sce_sys/param.sfo` is looked for.
const DEPTH: usize = 4;

/// The bytes an extraction of a package of `size` bytes needs free: 1.1 times it and a gibibyte.
pub(super) fn space_needed(size: u64) -> u128 {
    (u128::from(size) * 11).div_ceil(10) + SPARE
}

/// Whether the file at `path` is a PS4 package: it starts `\x7FCNT`. A PS3 package says so.
fn check_header(path: &Path) -> Result<(), String> {
    let mut magic = [0u8; 4];
    let mut file = File::open(path).map_err(|err| format!("it cannot be read: {err}"))?;
    let read = file
        .read(&mut magic)
        .map_err(|err| format!("it cannot be read: {err}"))?;
    match magic.get(..read) {
        Some(b"\x7FCNT") if read == 4 => Ok(()),
        Some(b"\x7FPKG") if read == 4 => Err("this is a PS3 package, not PS4".to_owned()),
        _ => Err("not a PS4 package (no \\x7FCNT header)".to_owned()),
    }
}

impl Job<'_> {
    /// Extracts `package` into a scratch folder: the folder it holds, or the failure.
    pub(super) fn extract(&self, package: &Path) -> Result<Unit, Vec<Found>> {
        let failed = |reason: String| Err(vec![fail(package, reason)]);
        if let Err(why) = check_header(package) {
            return failed(why);
        }
        let options = &self.importer.options;
        let tool = match &options.ps4_pkg_tool {
            Ok(tool) => tool,
            Err(why) => return failed(why.clone()),
        };
        let size = match fs::metadata(package) {
            Ok(meta) => meta.len(),
            Err(err) => return failed(format!("it cannot be read: {err}")),
        };
        let beside = package.parent().unwrap_or(Path::new("."));
        let scratch = match tempfile::Builder::new()
            .prefix(SCRATCH_PREFIX)
            .tempdir_in(beside)
        {
            Ok(scratch) => scratch,
            Err(why) => {
                return failed(format!(
                    "a scratch folder cannot be made in {}: {why}",
                    beside.display()
                ));
            }
        };
        if let Err(why) = self.room_for(size, scratch.path()) {
            return failed(why);
        }
        let mut command = Command::new(tool);
        command.arg(package).arg(scratch.path());
        let printed = match tool::output(
            command,
            "ps4-pkg-tool",
            options.extraction,
            self.interrupted,
        ) {
            Ok(printed) => printed,
            Err(Ran::Interrupted) => return Err(vec![Found::Interrupted]),
            Err(Ran::Failed(why)) => return failed(why),
            Err(Ran::Done) => return failed("ps4-pkg-tool was stopped".to_owned()),
        };
        let said = printed.last.clone();
        if printed.code != Some(0) {
            return failed(said.unwrap_or_else(|| match printed.code {
                Some(code) => format!("ps4-pkg-tool exited with {code}"),
                None => "ps4-pkg-tool was ended by a signal".to_owned(),
            }));
        }
        let held = match extracted_in(scratch.path()) {
            Ok(held) => held,
            Err(why) => return failed(why),
        };
        let [folder] = held.as_slice() else {
            let said = said.map_or_else(
                || "it printed nothing".to_owned(),
                |line| format!("its last line: {line}"),
            );
            return failed(format!(
                "ps4-pkg-tool left {} folders holding sce_sys/param.sfo instead of one ({said})",
                held.len()
            ));
        };
        let name = if folder == scratch.path() {
            package
                .file_stem()
                .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned())
        } else {
            super::name_of(folder)
        };
        Ok(Unit {
            folder: folder.clone(),
            blamed: package.to_owned(),
            name,
            _scratch: Some(scratch),
        })
    }

    /// Whether the filesystem of `scratch` has room for extracting a package of `size` bytes.
    fn room_for(&self, size: u64, scratch: &Path) -> Result<(), String> {
        let free = (self.importer.options.free_space)(scratch).map_err(|why| {
            format!("the free space for extracting cannot be read, so it is not started: {why}")
        })?;
        let needed = space_needed(size);
        if u128::from(free) < needed {
            return Err(format!(
                "not enough free space to extract it: it needs {needed} bytes (1.1 times its {size} bytes and 1 GiB) in {} and {free} are free",
                scratch.parent().unwrap_or(scratch).display()
            ));
        }
        Ok(())
    }
}

/// The folders under `scratch` (or `scratch` itself) that hold `sce_sys/param.sfo`, none of them
/// inside another.
fn extracted_in(scratch: &Path) -> Result<Vec<PathBuf>, String> {
    let mut found = Vec::new();
    let mut pending = vec![(scratch.to_owned(), 0)];
    while let Some((folder, depth)) = pending.pop() {
        if is_extracted(&folder) {
            found.push(folder);
            continue;
        }
        if depth == DEPTH {
            continue;
        }
        let unreadable =
            |err: std::io::Error| format!("{} cannot be read: {err}", folder.display());
        for entry in fs::read_dir(&folder).map_err(unreadable)? {
            let path = entry.map_err(unreadable)?.path();
            if path.is_dir() {
                pending.push((path, depth + 1));
            }
        }
    }
    found.sort();
    Ok(found)
}
