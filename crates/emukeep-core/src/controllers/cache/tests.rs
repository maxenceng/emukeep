use std::fs;
use std::path::Path;

use super::*;
use crate::adapters::Host;
use crate::controllers::{PadType, SdlGuid};

fn pads() -> Vec<ConnectedPad> {
    vec![ConnectedPad {
        order: 0,
        guid: SdlGuid::parse("030000004c050000cc09000000006800").expect("a GUID"),
        vendor: 0x054c,
        product: 0x09cc,
        serial: Some("aa:bb".to_owned()),
        name: "Wireless Controller".to_owned(),
        kind: PadType::Ps4,
        details: Default::default(),
    }]
}

fn key(text: &str) -> CacheKey {
    CacheKey::new("/lib/libSDL3.so", text)
}

fn cache(dir: &Path) -> Cache {
    Cache::at(dir.join("emukeep"))
}

#[test]
fn the_dir_is_xdg_cache_home_when_it_is_absolute_else_dot_cache_in_the_home() {
    let home = Path::new("/home/user");
    let with = |value: Option<&str>| {
        let mut host = Host::at(home);
        if let Some(value) = value {
            host.env.insert("XDG_CACHE_HOME".to_owned(), value.into());
        }
        cache_dir(&host)
    };

    assert_eq!(with(Some("/cache")), Path::new("/cache/emukeep"));
    assert_eq!(with(None), Path::new("/home/user/.cache/emukeep"));
    assert_eq!(
        with(Some("relative")),
        Path::new("/home/user/.cache/emukeep")
    );
    assert_eq!(with(Some("")), Path::new("/home/user/.cache/emukeep"));
}

#[test]
fn what_was_stored_for_the_same_key_is_found() {
    let dir = tempfile::tempdir().expect("temp dir");
    let cache = cache(dir.path());

    cache.store(&key("devices"), &pads()).expect("stored");

    assert_eq!(cache.load(&key("devices")), Some(pads()));
}

#[test]
fn another_key_for_the_same_library_enumerates_again_and_replaces_the_entry() {
    let dir = tempfile::tempdir().expect("temp dir");
    let cache = cache(dir.path());
    cache.store(&key("one pad"), &pads()).expect("stored");

    assert_eq!(cache.load(&key("two pads")), None);
    cache.store(&key("two pads"), &[]).expect("stored");

    assert_eq!(cache.load(&key("two pads")), Some(Vec::new()));
    assert_eq!(cache.load(&key("one pad")), None);
}

#[test]
fn a_key_that_differs_in_the_library_has_its_own_entry() {
    let dir = tempfile::tempdir().expect("temp dir");
    let cache = cache(dir.path());
    let own = CacheKey::new("/app/libSDL3.so", "same");
    let host = CacheKey::new("/usr/lib/libSDL3.so", "same");

    cache.store(&own, &pads()).expect("stored");
    cache.store(&host, &[]).expect("stored");

    assert_eq!(cache.load(&own), Some(pads()));
    assert_eq!(cache.load(&host), Some(Vec::new()));
}

#[test]
fn a_cache_that_is_not_there_enumerates_again() {
    let dir = tempfile::tempdir().expect("temp dir");

    assert_eq!(cache(dir.path()).load(&key("x")), None);
}

#[test]
fn a_corrupt_cache_enumerates_again_instead_of_failing() {
    let dir = tempfile::tempdir().expect("temp dir");
    let cache = cache(dir.path());
    cache.store(&key("x"), &pads()).expect("stored");
    let file = fs::read_dir(dir.path().join("emukeep"))
        .expect("the cache dir")
        .next()
        .expect("an entry")
        .expect("an entry")
        .path();

    for garbage in [
        "",
        "not json",
        "{\"key\":\"x\"}",
        "{\"key\":1,\"pads\":[]}",
        "[]",
    ] {
        fs::write(&file, garbage).expect("corrupt it");

        assert_eq!(cache.load(&key("x")), None, "{garbage:?}");
    }
}

#[test]
fn an_entry_whose_pads_are_wrong_enumerates_again() {
    let dir = tempfile::tempdir().expect("temp dir");
    let cache = cache(dir.path());
    cache.store(&key("x"), &pads()).expect("stored");
    let file = fs::read_dir(dir.path().join("emukeep"))
        .expect("the cache dir")
        .next()
        .expect("an entry")
        .expect("an entry")
        .path();
    let text = fs::read_to_string(&file).expect("read it");

    fs::write(&file, text.replace("\"ps4\"", "\"unheard-of\"")).expect("corrupt it");

    assert_eq!(cache.load(&key("x")), None);
}

#[test]
fn a_cache_that_cannot_be_read_enumerates_again() {
    let dir = tempfile::tempdir().expect("temp dir");
    let cache = cache(dir.path());
    cache.store(&key("x"), &pads()).expect("stored");
    let file = fs::read_dir(dir.path().join("emukeep"))
        .expect("the cache dir")
        .next()
        .expect("an entry")
        .expect("an entry")
        .path();
    // A folder where the file was: it cannot be read as one.
    fs::remove_file(&file).expect("remove it");
    fs::create_dir(&file).expect("a folder in its place");

    assert_eq!(cache.load(&key("x")), None);
}

#[test]
fn a_cache_that_cannot_be_written_says_so_and_does_not_panic() {
    let dir = tempfile::tempdir().expect("temp dir");
    // A file where the cache's folder should be.
    fs::write(dir.path().join("emukeep"), "in the way").expect("a file");

    assert!(cache(dir.path()).store(&key("x"), &pads()).is_err());
}

#[test]
fn storing_leaves_no_scratch_file_beside_the_entry() {
    let dir = tempfile::tempdir().expect("temp dir");
    let cache = cache(dir.path());

    cache.store(&key("x"), &pads()).expect("stored");
    cache.store(&key("y"), &pads()).expect("stored");

    let names: Vec<_> = fs::read_dir(dir.path().join("emukeep"))
        .expect("the cache dir")
        .map(|e| e.expect("entry").file_name())
        .collect();
    assert_eq!(names.len(), 1, "{names:?}");
}
