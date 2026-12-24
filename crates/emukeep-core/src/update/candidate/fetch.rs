//! Resolving a channel to a release, downloading its AppImage and verifying it.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::http::{Http, Reply};
use super::release::{Asset, Release, read};
use super::source::{Api, Channel, Pick, of};
use super::time::utc;
use crate::intent::UpdateChannel;

/// A candidate on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
    /// The build, which `read_build` reads.
    pub path: PathBuf,
    /// Where it is from and how it was verified, as the report says it.
    pub source: String,
    /// The tag of the release it is from.
    pub tag: String,
}

/// Why there is no candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// A candidate that cannot be had at all: no source, no such channel, a download that did not
    /// verify. Nothing is probed.
    Refused(String),
    /// A candidate that could not be got now: no network, a rate limit.
    Unavailable(String),
}

/// What a fetch is given.
pub struct Settings<'a> {
    pub emulator: &'a str,
    pub channel: &'a UpdateChannel,
    /// `~/.cache/emukeep/candidates`.
    pub cache: &'a Path,
    /// `GITHUB_TOKEN`, when it is set.
    pub token: Option<&'a str>,
    /// The bytes free where `cache` is.
    pub free: &'a dyn Fn(&Path) -> Result<u64, String>,
}

/// Fetches the candidate of the emulator's channel, from the cache when it is there and verifies.
pub fn fetch(settings: &Settings<'_>, http: &dyn Http) -> Result<Fetched, Failure> {
    let emulator = settings.emulator;
    let Some(source) = of(emulator) else {
        return Err(Failure::Refused(format!(
            "{emulator} has no release to download for a program install (only its Flatpak has a source, on Flathub): use --build"
        )));
    };
    let channel = source
        .channel(&settings.channel.name)
        .map_err(Failure::Refused)?;
    let folder = settings.cache.join(emulator);
    let body = release_json(settings, channel, &folder, http)?;
    let release = read(&body).map_err(Failure::Unavailable)?;
    let asset = release
        .assets
        .iter()
        .find(|asset| (source.wanted)(&asset.name))
        .ok_or_else(|| {
            Failure::Refused(format!(
                "release {} of {emulator} has no x86_64 AppImage to probe",
                release.tag
            ))
        })?;
    let digest = match (&asset.sha256, source.digests) {
        (Some(digest), _) => Some(digest.clone()),
        (None, true) => {
            return Err(Failure::Refused(format!(
                "release {} publishes no sha256 for {}, so the download could not be verified",
                release.tag, asset.name
            )));
        }
        (None, false) => None,
    };
    let version = version_of(channel, &release, digest.as_deref());
    let dir = folder.join(&version);
    let path = dir.join(&asset.name);
    let how = match &digest {
        Some(_) => "verified by the sha256 the release publishes".to_owned(),
        None => "verified by size only: the release publishes no digest".to_owned(),
    };
    let from = match channel.api {
        Api::GitHub => format!("GitHub release {} of {}", release.tag, channel.repo),
        Api::Forgejo(host) => format!("{host} release {} of {}", release.tag, channel.repo),
    };
    let fetched = Fetched {
        path: path.clone(),
        source: format!("{from}, {how}"),
        tag: release.tag.clone(),
    };
    if path.is_file() && verify(&path, asset, digest.as_deref()).is_ok() {
        return Ok(fetched);
    }
    let free = (settings.free)(settings.cache).or_else(|_| {
        fs::create_dir_all(settings.cache).map_err(|err| err.to_string())?;
        (settings.free)(settings.cache)
    });
    if let Ok(free) = free
        && free < asset.size.saturating_mul(2)
    {
        return Err(Failure::Refused(format!(
            "{} is {} MB and {} MB are free where candidates are kept",
            asset.name,
            asset.size / 1_000_000,
            free / 1_000_000
        )));
    }
    fs::create_dir_all(&dir)
        .map_err(|err| Failure::Unavailable(format!("{}: {err}", dir.display())))?;
    let part = dir.join(format!("{}.part", asset.name));
    http.download(&asset.url, &part, asset.size)
        .map_err(|why| {
            let _ = fs::remove_file(&part);
            Failure::Unavailable(format!("{} could not be downloaded: {why}", asset.name))
        })?;
    if let Err(why) = verify(&part, asset, digest.as_deref()) {
        let _ = fs::remove_dir_all(&dir);
        return Err(Failure::Refused(format!(
            "the download of {} is not what the release published and was deleted: {why}",
            asset.name
        )));
    }
    fs::rename(&part, &path)
        .map_err(|err| Failure::Unavailable(format!("{}: {err}", path.display())))?;
    make_executable(&path)?;
    Ok(fetched)
}

fn make_executable(path: &Path) -> Result<(), Failure> {
    use std::os::unix::fs::PermissionsExt as _;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
        .map_err(|err| Failure::Unavailable(format!("{}: {err}", path.display())))
}

/// The folder name of a release: its tag, and for a tag the project republishes, the start of the
/// digest, so a new build under the same tag is a new candidate.
fn version_of(channel: &Channel, release: &Release, digest: Option<&str>) -> String {
    let tag = release.tag.trim_start_matches('v');
    match (channel.pick, digest) {
        (Pick::Tag(_), Some(digest)) => format!("{tag}-{}", &digest[..digest.len().min(12)]),
        _ => tag.to_owned(),
    }
}

fn verify(path: &Path, asset: &Asset, digest: Option<&str>) -> Result<(), String> {
    let bytes = fs::read(path).map_err(|err| err.to_string())?;
    if bytes.len() as u64 != asset.size {
        return Err(format!(
            "it is {} bytes and the release says {}",
            bytes.len(),
            asset.size
        ));
    }
    let Some(digest) = digest else {
        return Ok(());
    };
    let mut hex = String::new();
    for byte in Sha256::digest(&bytes) {
        let _ = write!(hex, "{byte:02x}");
    }
    if hex.eq_ignore_ascii_case(digest) {
        Ok(())
    } else {
        Err(format!("its sha256 is {hex} and the release says {digest}"))
    }
}

/// The release's JSON: fresh, or from the cache when the server says it has not changed.
fn release_json(
    settings: &Settings<'_>,
    channel: &Channel,
    folder: &Path,
    http: &dyn Http,
) -> Result<String, Failure> {
    let url = release_url(channel, settings.channel.pin.as_deref());
    let cached = folder.join(format!(
        "release-{}-{}.json",
        channel.name,
        settings
            .channel
            .pin
            .as_deref()
            .unwrap_or("latest")
            .replace('/', "_")
    ));
    let held = fs::read_to_string(&cached).ok().and_then(|text| {
        text.split_once('\n')
            .map(|(tag, body)| (tag.to_owned(), body.to_owned()))
    });
    let mut headers = vec![
        (
            "User-Agent".to_owned(),
            format!("emukeep/{}", crate::VERSION),
        ),
        ("Accept".to_owned(), "application/json".to_owned()),
    ];
    if matches!(channel.api, Api::GitHub) {
        if let Some(token) = settings.token {
            headers.push(("Authorization".to_owned(), format!("Bearer {token}")));
        }
        headers.push(("X-GitHub-Api-Version".to_owned(), "2022-11-28".to_owned()));
    }
    if let Some((etag, _)) = &held {
        headers.push(("If-None-Match".to_owned(), etag.clone()));
    }
    let reply = http
        .get(&url, &headers)
        .map_err(|why| Failure::Unavailable(format!("{url} could not be reached: {why}")))?;
    match reply.status {
        200 => {
            let body = String::from_utf8(reply.body.clone())
                .map_err(|_| Failure::Unavailable(format!("{url} answered with no text")))?;
            if let Some(etag) = reply.header("etag") {
                // A cache that cannot be written is only a slower next time.
                let _ = fs::create_dir_all(folder);
                let _ = fs::write(&cached, format!("{etag}\n{body}"));
            }
            Ok(body)
        }
        304 => held.map(|(_, body)| body).ok_or_else(|| {
            Failure::Unavailable(format!("{url} said nothing changed, and nothing is cached"))
        }),
        404 => Err(Failure::Refused(match &settings.channel.pin {
            Some(pin) => format!("{} has no release {pin}", channel.repo),
            None => format!(
                "{} has no release on the {} channel",
                channel.repo, channel.name
            ),
        })),
        _ => Err(Failure::Unavailable(
            rate_limited(&reply).unwrap_or_else(|| format!("{url} answered {}", reply.status)),
        )),
    }
}

/// What to tell when GitHub's rate limit is used up, with when it resets.
fn rate_limited(reply: &Reply) -> Option<String> {
    if !matches!(reply.status, 403 | 429) || reply.header("x-ratelimit-remaining") != Some("0") {
        return None;
    }
    let when = reply
        .header("x-ratelimit-reset")
        .and_then(|seconds| seconds.parse().ok())
        .map(utc);
    Some(match when {
        Some(when) => format!(
            "GitHub's rate limit is used up and resets at {when}; set GITHUB_TOKEN for a higher one"
        ),
        None => "GitHub's rate limit is used up; set GITHUB_TOKEN for a higher one".to_owned(),
    })
}

fn release_url(channel: &Channel, pin: Option<&str>) -> String {
    let base = match channel.api {
        Api::GitHub => format!("https://api.github.com/repos/{}/releases", channel.repo),
        Api::Forgejo(host) => format!("https://{host}/api/v1/repos/{}/releases", channel.repo),
    };
    match (pin, channel.pick) {
        (Some(pin), _) | (None, Pick::Tag(pin)) => format!("{base}/tags/{pin}"),
        (None, Pick::Latest) => format!("{base}/latest"),
        (None, Pick::Newest) => format!("{base}?per_page=1&limit=1"),
    }
}
