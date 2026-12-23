//! The candidate a probe runs: a build the user has is taken as it is, and a channel's candidate
//! that cannot be fetched is already the probe's verdict, refused or inconclusive.

use std::fs;
use std::path::Path;

use emukeep_core::adapters::{AdapterRegistry, Host};
use emukeep_core::intent;
use emukeep_core::update::{Candidate, Fetcher, Http, Reply, Verdict};

/// A network that answers nothing.
struct Offline;

impl Http for Offline {
    fn get(&self, url: &str, _: &[(String, String)]) -> Result<Reply, String> {
        Err(format!("no route to {url}"))
    }

    fn download(&self, url: &str, _: &Path, _: u64) -> Result<(), String> {
        Err(format!("no route to {url}"))
    }
}

fn intent(dir: &Path, emulator: &str, toml: &str) -> intent::Intent {
    fs::create_dir_all(dir.join("emulators")).expect("mkdir");
    fs::write(dir.join(format!("emulators/{emulator}.toml")), toml).expect("write");
    intent::load(dir, &AdapterRegistry::on(Host::at(dir))).expect("the intent loads")
}

fn from_channel(
    intent: &intent::Intent,
    emulator: &str,
    cache: &Path,
) -> Result<Candidate, Verdict> {
    let free = |_: &Path| Ok(u64::MAX);
    Candidate::from_channel(
        intent,
        emulator,
        &Fetcher {
            cache,
            token: None,
            free: &free,
            http: &Offline,
        },
    )
    .map_err(|report| report.verdict)
}

#[test]
fn a_build_given_with_build_is_taken_as_it_is_with_no_tag() {
    let candidate = Candidate::local(Path::new("/builds/Cemu.AppImage"));

    assert_eq!(candidate.path, Path::new("/builds/Cemu.AppImage"));
    assert_eq!(candidate.tag, None);
    assert!(candidate.source.contains("--build"), "{}", candidate.source);
}

#[test]
fn an_emulator_with_no_download_is_refused_and_one_that_cannot_be_reached_is_inconclusive() {
    let dir = tempfile::tempdir().expect("dir");
    let cache = dir.path().join("cache");
    let eden = intent(
        &dir.path().join("eden"),
        "eden",
        "[\"qt-config.ini\".Renderer]\nresolution_setup = \"2x\"\n",
    );
    let cemu = intent(
        &dir.path().join("cemu"),
        "cemu",
        "[\"settings.xml\".content]\ncheck_update = false\n",
    );

    let refused = from_channel(&eden, "eden", &cache).expect_err("eden has no download");
    let offline = from_channel(&cemu, "cemu", &cache).expect_err("nothing answers");

    assert!(matches!(refused, Verdict::Refused(_)), "{refused:?}");
    assert!(matches!(offline, Verdict::Inconclusive(_)), "{offline:?}");
}
