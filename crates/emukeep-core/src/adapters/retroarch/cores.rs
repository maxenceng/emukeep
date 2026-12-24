//! Which cores RetroArch knows, so a typo in a file's name is refused and not written to a
//! folder no core reads.
//!
//! A core is known when it has a folder under the config folder (RetroArch made it for the core's
//! own files) or an info file that names it: `corename = "<Core>"` in a `.info` file of the
//! folders RetroArch reads them from, `libretro_info_path` and what the install ships. A core
//! that is installed but never ran has the info only; one removed after it ran has the folder
//! only. Neither is the name of a core RetroArch's folders are named after when the two differ
//! (`library_name`, which the info calls `corename` for the cores read), so the folder is
//! also accepted.

use std::fs;
use std::path::{Path, PathBuf};

/// Whether `core` is a folder of `config` or the `corename` of an info file in `info`.
pub(super) fn known(core: &str, config: &Path, info: &[PathBuf]) -> bool {
    config.join(core).is_dir() || info.iter().any(|dir| names(dir, core))
}

fn names(dir: &Path, core: &str) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "info"))
        .filter_map(|path| fs::read(path).ok())
        .any(|bytes| corename(&String::from_utf8_lossy(&bytes)).is_some_and(|name| name == core))
}

/// The `corename` of the core whose file is `<stem>.so`, from its info file in the first of `info`
/// that has one: the name RetroArch calls the core's library, which its folders are named after.
pub(super) fn library_name(stem: &str, info: &[PathBuf]) -> Option<String> {
    info.iter().find_map(|dir| {
        let bytes = fs::read(dir.join(format!("{stem}.info"))).ok()?;
        corename(&String::from_utf8_lossy(&bytes))
    })
}

/// The `corename` an info file holds.
fn corename(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "corename").then(|| value.trim().trim_matches('"').to_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_corename_of_an_info_file_is_read_with_or_without_quotes() {
        assert_eq!(
            corename("display_name = \"Sony - PlayStation\"\ncorename = \"Beetle PSX HW\"\n"),
            Some("Beetle PSX HW".to_owned())
        );
        assert_eq!(corename("corename = Flycast\n"), Some("Flycast".to_owned()));
        assert_eq!(corename("display_name = \"x\"\n"), None);
    }
}
