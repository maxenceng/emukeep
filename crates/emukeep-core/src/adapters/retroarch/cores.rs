use std::fs;
use std::path::{Path, PathBuf};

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

pub(super) fn library_name(stem: &str, info: &[PathBuf]) -> Option<String> {
    info.iter().find_map(|dir| {
        let bytes = fs::read(dir.join(format!("{stem}.info"))).ok()?;
        corename(&String::from_utf8_lossy(&bytes))
    })
}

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
