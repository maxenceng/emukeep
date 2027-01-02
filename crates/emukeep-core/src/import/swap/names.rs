use std::path::{Path, PathBuf};

const STAGED: &str = ".emukeep-new";
const REPLACED: &str = " (replaced ";

pub(super) fn staged(name: &str) -> String {
    format!(".{name}{STAGED}")
}

pub(super) fn free_set_aside(folder: &Path, name: &str, old: &str) -> PathBuf {
    let wanted = format!("{name}{REPLACED}{old})");
    let mut path = folder.join(&wanted);
    let mut attempt = 1;
    while path.symlink_metadata().is_ok() {
        attempt += 1;
        path = folder.join(format!("{wanted} ({attempt})"));
    }
    path
}

pub(super) fn without_number(name: &str) -> &str {
    name.strip_suffix(')')
        .and_then(|open| open.rsplit_once(" ("))
        .filter(|(_, number)| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
        .map_or(name, |(stem, _)| stem)
}

pub(super) fn staged_for(entry: &str) -> Option<&str> {
    entry.strip_prefix('.')?.strip_suffix(STAGED)
}

pub(super) fn set_aside(entry: &str) -> Option<(&str, &str)> {
    without_number(entry)
        .strip_suffix(')')?
        .rsplit_once(REPLACED)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_staged_and_a_set_aside_folder_are_told_by_their_names_numbered_or_not() {
        assert_eq!(staged_for(".A-UPDATE.emukeep-new"), Some("A-UPDATE"));
        assert_eq!(
            staged_for(".A-UPDATE (2).emukeep-new"),
            Some("A-UPDATE (2)")
        );
        assert_eq!(without_number("A-UPDATE (2)"), "A-UPDATE");
        assert_eq!(staged_for("A-UPDATE.emukeep-new"), None);
        assert_eq!(
            set_aside("A-UPDATE (replaced 01.09)"),
            Some(("A-UPDATE", "01.09"))
        );
        assert_eq!(
            set_aside("10101c00 (replaced v16) (3)"),
            Some(("10101c00", "v16"))
        );
        assert_eq!(set_aside("Game (2)"), None);
    }

    #[test]
    fn a_taken_set_aside_name_is_numbered_after_the_version() {
        let dir = tempfile::tempdir().expect("dir");
        let first = free_set_aside(dir.path(), "A", "01.09");
        assert_eq!(first, dir.path().join("A (replaced 01.09)"));
        std::fs::create_dir(&first).expect("dir");

        assert_eq!(
            free_set_aside(dir.path(), "A", "01.09"),
            dir.path().join("A (replaced 01.09) (2)")
        );
    }
}
