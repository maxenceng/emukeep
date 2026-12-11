//! Reading the version of a Dolphin install from the metainfo file it ships, which names each
//! release, without starting Dolphin.

use crate::adapters::version::{Version, VersionScheme};

/// The newest release the metainfo file `xml` lists; `None` when it lists none Dolphin's scheme
/// reads.
pub(super) fn newest(xml: &str) -> Option<Version> {
    let mut releases = Vec::new();
    let mut rest = xml;
    while let Some(at) = rest.find("<release") {
        rest = &rest[at + "<release".len()..];
        // `<releases>` holds the list; a `<release ...>` tag is one release.
        if !rest.starts_with(|c: char| c.is_ascii_whitespace()) {
            continue;
        }
        let tag = &rest[..rest.find('>').unwrap_or(rest.len())];
        if let Some(version) =
            attribute(tag, "version").and_then(|v| VersionScheme::YearMonth.parse(v))
        {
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
