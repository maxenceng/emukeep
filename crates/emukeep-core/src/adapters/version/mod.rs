//! Versions of a target, as its adapter parses and compares them.

mod shipped;
mod tables;
#[cfg(test)]
mod tests;

pub use shipped::{SHIPPED, ShippedTable, eden};
pub use tables::{
    EnumTable, IdForm, KeyRename, Lookup, TableError, Translation, TranslationGap, VersionTables,
};

/// A target's version, comparable with others parsed by the same [`VersionScheme`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(Vec<u64>);

/// How an adapter's version strings parse and compare.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionScheme {
    /// Dotted numbers such as `2.6` or `2.6.1`; `2.6` and `2.6.0` are the same version.
    Dotted,
    /// `major.minor.patch`, optionally followed by `-rcN`, as Eden's release tags are written,
    /// with or without the tag's leading `v`. A release candidate comes before its release.
    DottedRc,
}

impl VersionScheme {
    /// `None` when `text` is not a version in this scheme.
    pub fn parse(self, text: &str) -> Option<Version> {
        match self {
            Self::DottedRc => {
                let text = text.strip_prefix('v').unwrap_or(text);
                let (release, candidate) = match text.split_once("-rc") {
                    Some((release, n)) => (release, Some(numbers(n).filter(|n| n.len() == 1)?[0])),
                    None => (text, None),
                };
                let mut parts = numbers(release).filter(|parts| parts.len() == 3)?;
                // Stage 0 is a release candidate, 1 the release, so a candidate sorts before it.
                match candidate {
                    Some(n) => parts.extend([0, n]),
                    None => parts.extend([1, 0]),
                }
                Some(Version(parts))
            }
            Self::Dotted => {
                let mut parts = numbers(text)?;
                while parts.last() == Some(&0) {
                    parts.pop();
                }
                Some(Version(parts))
            }
        }
    }

    /// `version` written as this scheme writes it, without a leading `v`. A dotted version keeps
    /// at least its major number.
    pub fn format(self, version: &Version) -> String {
        let dotted = |parts: &[u64]| {
            let parts: Vec<String> = parts.iter().map(u64::to_string).collect();
            if parts.is_empty() {
                "0".to_owned()
            } else {
                parts.join(".")
            }
        };
        match (self, version.0.as_slice()) {
            (Self::DottedRc, [release @ .., 0, n]) => format!("{}-rc{n}", dotted(release)),
            (Self::DottedRc, [release @ .., _, _]) => dotted(release),
            (_, parts) => dotted(parts),
        }
    }
}

/// The versions a table is valid for: from `from` up to, but not including, `until`.
/// A missing bound is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionRange {
    pub from: Option<Version>,
    pub until: Option<Version>,
}

impl VersionRange {
    /// Whether some version is in both ranges. Ranges that only touch, one ending where the
    /// other begins, do not overlap.
    pub fn overlaps(&self, other: &Self) -> bool {
        let starts_before_end = |a: &Self, b: &Self| match (&a.from, &b.until) {
            (Some(from), Some(until)) => from < until,
            _ => true,
        };
        starts_before_end(self, other) && starts_before_end(other, self)
    }

    pub fn contains(&self, version: &Version) -> bool {
        self.from.as_ref().is_none_or(|from| from <= version)
            && self.until.as_ref().is_none_or(|until| version < until)
    }
}

/// Dot-separated decimal numbers, at least one.
fn numbers(text: &str) -> Option<Vec<u64>> {
    text.split('.')
        .map(|part| {
            if !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()) {
                part.parse().ok()
            } else {
                None
            }
        })
        .collect()
}
