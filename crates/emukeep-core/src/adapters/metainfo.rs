//! Reading the version of an install from the AppStream metainfo file it ships, which names each
//! release, without starting the emulator.

use std::ffi::OsStr;
use std::fs;
use std::path::Path;

use super::version::{Version, VersionScheme};

/// The newest release the metainfo file at `path` lists, read with `scheme`; `None` when the file
/// is not there or lists none the scheme reads.
pub(super) fn read(path: &Path, scheme: VersionScheme) -> Option<Version> {
    newest(&fs::read_to_string(path).ok()?, scheme)
}

/// The newest release the metainfo of the app `app_id` in `dir` lists. A metainfo file is named
/// after its app's id, and a native install shares the folder with every other app's, so only
/// `<app_id>.metainfo.xml` and `<app_id>.appdata.xml` are read.
pub(super) fn newest_for_app(dir: &Path, app_id: &str, scheme: VersionScheme) -> Option<Version> {
    fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(OsStr::to_str)
                .and_then(|name| name.strip_prefix(app_id))
                .is_some_and(|rest| matches!(rest, ".metainfo.xml" | ".appdata.xml"))
        })
        .filter_map(|path| read(&path, scheme))
        .max()
}

/// The newest release the metainfo file `xml` lists; `None` when it lists none `scheme` reads.
pub(super) fn newest(xml: &str, scheme: VersionScheme) -> Option<Version> {
    let mut releases = Vec::new();
    let mut rest = xml;
    while let Some(at) = rest.find("<release") {
        rest = &rest[at + "<release".len()..];
        // `<releases>` holds the list; a `<release ...>` tag is one release.
        if !rest.starts_with(|c: char| c.is_ascii_whitespace()) {
            continue;
        }
        let tag = &rest[..rest.find('>').unwrap_or(rest.len())];
        if let Some(version) = attribute(tag, "version").and_then(|v| scheme.parse(v)) {
            releases.push(version);
        }
    }
    releases.into_iter().max()
}

/// The value of attribute `name` in the text of a tag, quoted either way.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some(at) = rest.find(name) {
        let before_ok = rest[..at]
            .chars()
            .next_back()
            .is_none_or(|c| c.is_ascii_whitespace());
        let after = rest[at + name.len()..].trim_start();
        rest = &rest[at + name.len()..];
        if !before_ok {
            continue;
        }
        let Some(value) = after.strip_prefix('=').map(str::trim_start) else {
            continue;
        };
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let inner = &value[1..];
        return inner.split_once(quote).map(|(value, _)| value);
    }
    None
}
