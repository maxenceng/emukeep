//! No fixture may carry a personal path: the repository is public.

mod support;

use std::fs;

#[test]
fn no_fixture_holds_a_personal_path() {
    let files = support::files_under(&support::fixtures());
    assert!(files.len() > 50, "found only {} fixture files", files.len());
    for path in files {
        let text = String::from_utf8_lossy(&fs::read(&path).unwrap()).into_owned();
        for marker in ["/home/", "/Users/", "C:\\Users\\", "/root/"] {
            assert!(
                !text.contains(marker),
                "{} holds `{marker}`: use a placeholder such as /path/to/...",
                path.display()
            );
        }
    }
}
