use std::path::{Path, PathBuf};

use super::fetch::{Failure, Settings, fetch};
use super::http::Http;
use crate::intent::Intent;
use crate::update::report::Report;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub path: PathBuf,
    pub source: String,
    pub tag: Option<String>,
    pub commit: Option<String>,
    pub installation: Option<crate::adapters::Installation>,
}

pub struct Fetcher<'a> {
    pub cache: &'a Path,
    pub token: Option<&'a str>,
    pub free: &'a dyn Fn(&Path) -> Result<u64, String>,
    pub http: &'a dyn Http,
}

impl Candidate {
    pub fn local(path: &Path) -> Self {
        Self {
            path: path.to_owned(),
            source: "a build given with --build".to_owned(),
            tag: None,
            commit: None,
            installation: None,
        }
    }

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
