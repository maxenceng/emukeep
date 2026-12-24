use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use sha2::{Digest, Sha256};

use super::*;
use crate::intent::UpdateChannel;

type Headers = Vec<(String, String)>;

/// A server with a few URLs, and the files it serves.
#[derive(Default)]
struct Server {
    replies: BTreeMap<String, Reply>,
    files: BTreeMap<String, Vec<u8>>,
    asked: RefCell<Vec<(String, Headers)>>,
    downloads: RefCell<u32>,
}

impl Http for Server {
    fn get(&self, url: &str, headers: &[(String, String)]) -> Result<Reply, String> {
        self.asked
            .borrow_mut()
            .push((url.to_owned(), headers.to_vec()));
        self.replies
            .get(url)
            .cloned()
            .ok_or_else(|| format!("no route to {url}"))
    }

    fn download(&self, url: &str, to: &Path, _limit: u64) -> Result<(), String> {
        *self.downloads.borrow_mut() += 1;
        let bytes = self.files.get(url).ok_or_else(|| format!("404 {url}"))?;
        fs::write(to, bytes).map_err(|err| err.to_string())
    }
}

fn reply(status: u16, headers: &[(&str, &str)], body: &str) -> Reply {
    Reply {
        status,
        headers: headers
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
        body: body.as_bytes().to_vec(),
    }
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

const CEMU_LATEST: &str = "https://api.github.com/repos/cemu-project/Cemu/releases/latest";
const APPIMAGE: &str = "https://example.test/Cemu-2.6-x86_64.AppImage";

fn cemu_release(bytes: &[u8], digest: &str) -> String {
    format!(
        r#"{{"tag_name":"v2.6","assets":[
        {{"name":"cemu-2.6-windows-x64.zip","size":1,"digest":null,"browser_download_url":"https://example.test/w"}},
        {{"name":"Cemu-2.6-x86_64.AppImage","size":{},"digest":"sha256:{digest}","browser_download_url":"{APPIMAGE}"}}]}}"#,
        bytes.len()
    )
}

fn cemu_server(bytes: &[u8], published: &str) -> Server {
    let mut server = Server::default();
    server.replies.insert(
        CEMU_LATEST.to_owned(),
        reply(200, &[("etag", "\"e1\"")], &cemu_release(bytes, published)),
    );
    server.files.insert(APPIMAGE.to_owned(), bytes.to_vec());
    server
}

fn settings<'a>(
    emulator: &'a str,
    channel: &'a UpdateChannel,
    cache: &'a Path,
    free: &'a dyn Fn(&Path) -> Result<u64, String>,
) -> Settings<'a> {
    Settings {
        emulator,
        channel,
        cache,
        token: None,
        free,
    }
}

fn plenty(_: &Path) -> Result<u64, String> {
    Ok(u64::MAX)
}

fn stable() -> UpdateChannel {
    UpdateChannel {
        name: "stable".to_owned(),
        pin: None,
        named: true,
    }
}

#[test]
fn the_stable_channel_downloads_the_appimage_into_the_cache_and_says_it_was_verified_by_digest() {
    let cache = tempfile::tempdir().expect("dir");
    let bytes = b"an appimage";
    let server = cemu_server(bytes, &hex(bytes));

    let fetched =
        fetch(&settings("cemu", &stable(), cache.path(), &plenty), &server).expect("fetched");

    assert_eq!(
        fetched.path,
        cache.path().join("cemu/2.6/Cemu-2.6-x86_64.AppImage")
    );
    assert_eq!(fs::read(&fetched.path).expect("read"), bytes);
    assert_eq!(
        fetched.tag, "v2.6",
        "the release tag is what the probe takes as the version"
    );
    assert!(fetched.source.contains("sha256"), "{}", fetched.source);
    use std::os::unix::fs::PermissionsExt as _;
    assert_eq!(
        fs::metadata(&fetched.path)
            .expect("meta")
            .permissions()
            .mode()
            & 0o111,
        0o111
    );
}

#[test]
fn a_download_that_does_not_match_the_published_digest_is_deleted_and_refused() {
    let cache = tempfile::tempdir().expect("dir");
    let server = cemu_server(b"tampered...", &hex(b"another thing"));

    let failure = fetch(&settings("cemu", &stable(), cache.path(), &plenty), &server)
        .expect_err("a mismatch");

    let Failure::Refused(reason) = failure else {
        panic!("a mismatch is refused");
    };
    assert!(
        reason.contains("deleted") && reason.contains("sha256"),
        "{reason}"
    );
    assert!(!cache.path().join("cemu/2.6").exists(), "nothing is left");
}

#[test]
fn a_verified_download_in_the_cache_is_not_downloaded_again() {
    let cache = tempfile::tempdir().expect("dir");
    let bytes = b"an appimage";
    let server = cemu_server(bytes, &hex(bytes));
    let channel = stable();
    fetch(&settings("cemu", &channel, cache.path(), &plenty), &server).expect("first");

    fetch(&settings("cemu", &channel, cache.path(), &plenty), &server).expect("second");

    assert_eq!(*server.downloads.borrow(), 1);
}

#[test]
fn the_release_is_asked_again_with_its_etag_and_a_not_modified_answer_uses_the_cached_one() {
    let cache = tempfile::tempdir().expect("dir");
    let bytes = b"an appimage";
    let mut server = cemu_server(bytes, &hex(bytes));
    let channel = stable();
    fetch(&settings("cemu", &channel, cache.path(), &plenty), &server).expect("first");
    server
        .replies
        .insert(CEMU_LATEST.to_owned(), reply(304, &[], ""));

    fetch(&settings("cemu", &channel, cache.path(), &plenty), &server).expect("second");

    let asked = server.asked.borrow();
    let (_, headers) = asked.last().expect("asked");
    assert!(headers.contains(&("If-None-Match".to_owned(), "\"e1\"".to_owned())));
}

#[test]
fn an_exhausted_rate_limit_is_reported_with_its_reset_time_and_asked_once() {
    let cache = tempfile::tempdir().expect("dir");
    let mut server = Server::default();
    server.replies.insert(
        CEMU_LATEST.to_owned(),
        reply(
            403,
            &[
                ("x-ratelimit-remaining", "0"),
                ("x-ratelimit-reset", "1782000000"),
            ],
            "{}",
        ),
    );

    let failure = fetch(&settings("cemu", &stable(), cache.path(), &plenty), &server)
        .expect_err("rate limited");

    let Failure::Unavailable(reason) = failure else {
        panic!("a rate limit is not a refusal");
    };
    assert!(
        reason.contains("2026-06-21 00:00:00 UTC") && reason.contains("GITHUB_TOKEN"),
        "{reason}"
    );
    assert_eq!(server.asked.borrow().len(), 1, "never retried");
}

#[test]
fn the_token_is_sent_to_github_and_not_to_a_forgejo() {
    let cache = tempfile::tempdir().expect("dir");
    let server = Server::default();
    let channel = stable();
    for emulator in ["cemu", "ryubing"] {
        let mut with_token = settings(emulator, &channel, cache.path(), &plenty);
        with_token.token = Some("secret");
        let _ = fetch(&with_token, &server);
    }

    let asked = server.asked.borrow();
    let sent = |at: usize| asked[at].1.iter().any(|(name, _)| name == "Authorization");
    assert!(sent(0));
    assert!(!sent(1));
}

#[test]
fn ryubing_is_verified_by_size_only_and_the_report_says_so() {
    let cache = tempfile::tempdir().expect("dir");
    let bytes = b"ryubing";
    let mut server = Server::default();
    server.replies.insert(
        "https://git.ryujinx.app/api/v1/repos/projects/Ryubing/releases/latest".to_owned(),
        reply(
            200,
            &[],
            &format!(
                r#"{{"tag_name":"1.4.0","assets":[{{"name":"ryujinx-1.4.0-x64.AppImage","size":{},"browser_download_url":"https://example.test/r"}}]}}"#,
                bytes.len()
            ),
        ),
    );
    server
        .files
        .insert("https://example.test/r".to_owned(), bytes.to_vec());

    let fetched = fetch(
        &settings("ryubing", &stable(), cache.path(), &plenty),
        &server,
    )
    .expect("fetched");

    assert!(fetched.source.contains("size only"), "{}", fetched.source);
}

#[test]
fn an_emulator_with_no_non_flatpak_source_refuses_and_says_to_use_build() {
    let cache = tempfile::tempdir().expect("dir");
    let server = Server::default();

    let failure =
        fetch(&settings("eden", &stable(), cache.path(), &plenty), &server).expect_err("no source");

    assert!(
        matches!(&failure, Failure::Refused(why) if why.contains("--build")),
        "{failure:?}"
    );
    assert!(server.asked.borrow().is_empty());
}

#[test]
fn a_pin_asks_for_that_tag_and_a_missing_one_is_refused() {
    let cache = tempfile::tempdir().expect("dir");
    let mut server = Server::default();
    server.replies.insert(
        "https://api.github.com/repos/cemu-project/Cemu/releases/tags/v2.5".to_owned(),
        reply(404, &[], "{}"),
    );
    let channel = UpdateChannel {
        name: "stable".to_owned(),
        pin: Some("v2.5".to_owned()),
        named: true,
    };

    let failure = fetch(&settings("cemu", &channel, cache.path(), &plenty), &server)
        .expect_err("no such release");

    assert!(
        matches!(&failure, Failure::Refused(why) if why.contains("v2.5")),
        "{failure:?}"
    );
}

#[test]
fn a_download_that_does_not_fit_the_free_space_is_refused_before_it_starts() {
    let cache = tempfile::tempdir().expect("dir");
    let bytes = b"an appimage";
    let server = cemu_server(bytes, &hex(bytes));

    let failure = fetch(
        &settings("cemu", &stable(), cache.path(), &|_: &Path| Ok(5)),
        &server,
    )
    .expect_err("no room");

    assert!(
        matches!(&failure, Failure::Refused(why) if why.contains("free")),
        "{failure:?}"
    );
    assert_eq!(*server.downloads.borrow(), 0);
}
