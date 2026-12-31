//! Versions of a target, as its adapter parses and compares them.

mod shipped;
mod tables;
#[cfg(test)]
mod tests;

pub use shipped::{
    AZAHAR, CEMU, DOLPHIN, DUCKSTATION, EDEN, EMUDECK, PCSX2, RETROARCH, RPCS3, RYUBING, SHIPPED,
    ShippedTable, azahar, cemu, dolphin, duckstation, eden, emudeck, pcsx2, retroarch, rpcs3,
    ryubing,
};
pub use tables::{
    Ability, DroppedKey, EnumTable, IdForm, KeyRename, Lookup, Mirror, Named, ScaleTable, SdlTable,
    TableError, Translation, TranslationGap, VersionTables, WordTable,
};

/// A target's version, comparable with others parsed by the same [`VersionScheme`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(Vec<u64>);

/// How an adapter's version strings parse and compare.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionScheme {
    /// Dotted numbers such as `2.6` or `2.6.1`; `2.6` and `2.6.0` are the same version.
    Dotted,
    /// Dotted numbers as a release tag writes them, with or without the tag's leading `v`
    /// (PCSX2's `v2.9.219`): `Dotted`, once the `v` is off.
    DottedTag,
    /// Up to three dotted numbers, optionally followed by `-alphaN`, `-betaN` or `-rcN`, as
    /// Azahar's tags are written (`2127.1.1`, `2128.0-alpha1`). A pre-release comes before its
    /// release, an alpha before a beta before a release candidate; `2127` and `2127.0` are the
    /// same version.
    DottedPre,
    /// `major.minor.patch`, optionally followed by `-rcN`, as Eden's release tags are written,
    /// with or without the tag's leading `v`. A release candidate comes before its release.
    DottedRc,
    /// Dolphin's `YYMM` releases (`2509`), the hotfix letter of a release (`2503a`) and a dev
    /// build's count of commits since the release (`2509-123`). A hotfix follows its release, and
    /// a dev build follows every release of its month, hotfixes included: it is built from master,
    /// which a hotfix branch does not hold.
    YearMonth,
    /// The commits since a tag, as `git describe` counts them (DuckStation's `0.1-13119`): the tag
    /// as dotted numbers, a dash and the count, with the tag's leading `v` and the `-g<hash>` of
    /// a build between tags both left out of what is compared. The count orders builds.
    CommitsSinceTag,
    /// A release and the build's number, as RPCS3 names a build (`0.0.42-19759-ffc50905`): the
    /// dotted release, a dash, the number of commits on master, and the commit's short hash, which
    /// is left out of what is compared. The number counts every commit, so it alone orders builds.
    NumberedBuild,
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
            Self::DottedPre => {
                let (release, stage) = match text.split_once('-') {
                    Some((release, pre)) => (release, Some(pre_release(pre)?)),
                    None => (text, None),
                };
                let mut parts = numbers(release).filter(|parts| parts.len() <= 3)?;
                parts.resize(3, 0);
                // A release is stage 3, after its alphas (0), betas (1) and candidates (2).
                parts.extend(stage.unwrap_or([3, 0]));
                Some(Version(parts))
            }
            Self::YearMonth => {
                let (release, commits) = match text.split_once('-') {
                    Some((release, n)) => (release, Some(plain_number(n)?)),
                    None => (text, None),
                };
                let year_month = plain_number(release.get(..4)?)?;
                if !(1..=12).contains(&(year_month % 100)) {
                    return None;
                }
                let hotfix = match release.get(4..)?.as_bytes() {
                    [] => 0,
                    [b @ b'a'..=b'z'] => u64::from(b - b'a') + 1,
                    _ => return None,
                };
                Some(Version(vec![
                    year_month,
                    u64::from(commits.is_some()),
                    hotfix,
                    commits.unwrap_or(0),
                ]))
            }
            Self::CommitsSinceTag => {
                let text = text.strip_prefix('v').unwrap_or(text);
                let (tag, count) = text.split_once('-')?;
                let (count, hash) = match count.split_once('-') {
                    Some((count, hash)) => (count, Some(hash)),
                    None => (count, None),
                };
                let is_hash = |hash: &str| {
                    hash.strip_prefix('g').is_some_and(|hex| {
                        !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit())
                    })
                };
                if !hash.is_none_or(is_hash) {
                    return None;
                }
                let mut parts = numbers(tag)?;
                parts.push(plain_number(count)?);
                Some(Version(parts))
            }
            Self::NumberedBuild => {
                let (release, rest) = text.split_once('-')?;
                let (number, commit) = match rest.split_once('-') {
                    Some((number, commit)) => (number, Some(commit)),
                    None => (rest, None),
                };
                let is_commit = |commit: &str| {
                    !commit.is_empty() && commit.bytes().all(|b| b.is_ascii_hexdigit())
                };
                if !commit.is_none_or(is_commit) {
                    return None;
                }
                let mut parts = vec![plain_number(number)?];
                parts.extend(numbers(release)?);
                Some(Version(parts))
            }
            Self::Dotted | Self::DottedTag => {
                let text = match self {
                    Self::DottedTag => text.strip_prefix('v').unwrap_or(text),
                    _ => text,
                };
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
            (Self::DottedPre, [major, minor, patch, stage, n]) => {
                let name = PRE_RELEASES.get(usize::try_from(*stage).unwrap_or(usize::MAX));
                // A pre-release keeps its minor number, as `2128.0-alpha1` is written. A tag with none,
                // `2124-rc1`, is the same version and comes out as `2124.0-rc1`.
                let kept = match (patch, minor, name) {
                    (0, 0, None) => 1,
                    (0, _, _) => 2,
                    _ => 3,
                };
                let release = dotted(&[*major, *minor, *patch][..kept]);
                match name {
                    Some(name) => format!("{release}-{name}{n}"),
                    None => release,
                }
            }
            (Self::DottedRc, [release @ .., 0, n]) => format!("{}-rc{n}", dotted(release)),
            (Self::DottedRc, [release @ .., _, _]) => dotted(release),
            (Self::YearMonth, [year_month, _, hotfix, commits]) => {
                let letter = u8::try_from(*hotfix)
                    .ok()
                    .filter(|h| (1..=26).contains(h))
                    .map(|h| char::from(b'a' + h - 1));
                let dev = if *commits > 0 {
                    format!("-{commits}")
                } else {
                    String::new()
                };
                format!(
                    "{year_month:04}{}{dev}",
                    letter.map(String::from).unwrap_or_default()
                )
            }
            (Self::CommitsSinceTag, [tag @ .., count]) => format!("{}-{count}", dotted(tag)),
            (Self::NumberedBuild, [number, release @ ..]) => {
                format!("{}-{number}", dotted(release))
            }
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

/// The words of a pre-release, by stage: an alpha comes first.
const PRE_RELEASES: [&str; 3] = ["alpha", "beta", "rc"];

/// The stage and number of a pre-release written `alpha1`, `beta2` or `rc3`.
fn pre_release(text: &str) -> Option<[u64; 2]> {
    PRE_RELEASES.iter().zip(0..).find_map(|(word, stage)| {
        let n = plain_number(text.strip_prefix(word)?)?;
        Some([stage, n])
    })
}

/// A number of decimal digits and nothing else.
fn plain_number(text: &str) -> Option<u64> {
    if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) {
        text.parse().ok()
    } else {
        None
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
