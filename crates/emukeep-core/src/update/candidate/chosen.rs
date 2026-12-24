//! The candidate: the build `check-update` probes, on disk, whichever way it was named. A build the
//! user has is taken as it is; the build of the emulator's channel is fetched and verified first,
//! and a fetch that fails is already the probe's verdict.

use std::path::{Path, PathBuf};

use super::fetch::{Failure, Settings, fetch};
use super::http::Http;
use crate::intent::Intent;
use crate::update::report::Report;

/// The build a probe runs, on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// What `read_build` reads: an AppImage, an unpacked folder or a Flatpak app folder.
    pub path: PathBuf,
    /// Where it is from and how it was checked, as the report says it.
    pub source: String,
    /// The tag of the release it was downloaded from. It is the candidate's version when the build
    /// itself cannot say one, so a fetched candidate is never inconclusive for want of a version
    /// and the downgrade guard applies to it.
    pub tag: Option<String>,
    /// The Flatpak commit it is, in full: a Flathub candidate has one.
    pub commit: Option<String>,
    /// The Flatpak installation a Flathub candidate was pulled into: the probe compares it with the
    /// install there, the one `launch` starts, and not with another the machine has.
    pub installation: Option<crate::adapters::Installation>,
}

/// What fetching a channel's candidate needs of the machine.
pub struct Fetcher<'a> {
    /// `~/.cache/emukeep/candidates`.
    pub cache: &'a Path,
    /// `GITHUB_TOKEN`, when it is set.
    pub token: Option<&'a str>,
    /// The bytes free where a path is.
    pub free: &'a dyn Fn(&Path) -> Result<u64, String>,
    pub http: &'a dyn Http,
}

impl Candidate {
    /// A build the user has, given with `--build`.
    pub fn local(path: &Path) -> Self {
        Self {
            path: path.to_owned(),
            source: "a build given with --build".to_owned(),
            tag: None,
            commit: None,
            installation: None,
        }
    }

    /// The build of the channel the intent names for `emulator`, fetched and verified. The report
    /// to give instead when there is none: refused when it cannot be had at all (no source, no
    /// such channel, a download that did not verify), inconclusive when it cannot be had now (no
    /// network, a rate limit).
    pub fn from_channel(
        intent: &Intent,
        emulator: &str,
        fetcher: &Fetcher<'_>,
    ) -> Result<Self, Box<Report>> {
        let channel = intent.update_channel(emulator);
        let settings = Settings {
            emulator,
            channel: &channel,
            cache: fetcher.cache,
            token: fetcher.token,
            free: fetcher.free,
        };
        match fetch(&settings, fetcher.http) {
            Ok(fetched) => Ok(Self {
                path: fetched.path,
                source: fetched.source,
                tag: Some(fetched.tag),
                commit: None,
                installation: None,
            }),
            Err(Failure::Refused(why)) => Err(Box::new(Report::refused(emulator, why))),
            Err(Failure::Unavailable(why)) => Err(Box::new(Report::inconclusive(
                emulator,
                format!("no candidate: {why}"),
            ))),
        }
    }
}
