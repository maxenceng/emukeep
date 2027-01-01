use std::ffi::OsStr;
use std::fs;
use std::path::Path;

use super::version::{Version, VersionScheme};

pub(super) fn read(path: &Path, scheme: VersionScheme) -> Option<Version> {
    newest(&fs::read_to_string(path).ok()?, scheme)
}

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

pub(super) fn newest(xml: &str, scheme: VersionScheme) -> Option<Version> {
    let mut releases = Vec::new();
    let mut rest = xml;
    while let Some(at) = rest.find("<release") {
        rest = &rest[at + "<release".len()..];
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
