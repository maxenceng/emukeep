//! Choosing the copy of libSDL3 to enumerate with and keeping what it listed, with a fake in
//! place of SDL: no test here loads a library or needs a pad.

mod support;

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use emukeep_core::adapters::{SandboxSource, SdlSource};
use emukeep_core::controllers::{
    Cache, ConnectedPad, EnumerateError, Library, PadEnumerator, PadType, Refused, Resolver,
    SdlGuid, Setup, Used,
};

/// A fake SDL: what each library does when it is asked, and what it was asked.
struct Fake {
    works: Vec<Library>,
    asked: RefCell<Vec<(Library, Setup)>>,
}

impl Fake {
    fn that_loads(works: Vec<Library>) -> Self {
        Self {
            works,
            asked: RefCell::new(Vec::new()),
        }
    }

    fn calls(&self) -> usize {
        self.asked.borrow().len()
    }
}

impl PadEnumerator for Fake {
    fn enumerate(
        &self,
        library: &Library,
        setup: &Setup,
    ) -> Result<Vec<ConnectedPad>, EnumerateError> {
        self.asked
            .borrow_mut()
            .push((library.clone(), setup.clone()));
        if self.works.contains(library) {
            Ok(vec![ds4()])
        } else {
            Err(EnumerateError::new("cannot open shared object file"))
        }
    }
}

fn ds4() -> ConnectedPad {
    ConnectedPad {
        order: 0,
        guid: SdlGuid::parse("030000004c050000cc09000000006800").expect("a GUID"),
        vendor: 0x054c,
        product: 0x09cc,
        serial: Some("aa:bb".to_owned()),
        name: "Wireless Controller".to_owned(),
        kind: PadType::Ps4,
        details: Default::default(),
    }
}

fn file(path: &Path) -> PathBuf {
    fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
    fs::write(path, b"not a library").expect("write a file");
    path.to_owned()
}

fn file_lib(path: &Path) -> Library {
    Library::File(path.to_owned())
}

fn source(major: u8, bundled: Vec<PathBuf>) -> SdlSource {
    SdlSource {
        major,
        bundled,
        sandbox: None,
        hints: vec![("SDL_JOYSTICK_HIDAPI_JOY_CONS".to_owned(), "1".to_owned())],
    }
}

fn setup() -> Setup {
    Setup::new(
        vec![("SDL_JOYSTICK_HIDAPI_JOY_CONS".to_owned(), "1".to_owned())],
        [(
            "SDL_GAMECONTROLLER_IGNORE_DEVICES".to_owned(),
            "0x28de/0x11ff".to_owned(),
        )],
    )
}

fn resolver(fake: &Fake, system: Vec<PathBuf>) -> Resolver<'_> {
    Resolver::new(fake, system)
}

#[test]
fn the_emulators_own_copy_is_used_when_it_loads() {
    let dir = tempfile::tempdir().expect("temp dir");
    let own = file(&dir.path().join("publish/libSDL3.so"));
    let system = file(&dir.path().join("usr/lib/libSDL3.so.0"));
    let fake = Fake::that_loads(vec![file_lib(&own), file_lib(&system)]);

    let found = resolver(&fake, vec![system])
        .enumerate(&source(3, vec![own.clone()]), &setup())
        .expect("pads");

    assert_eq!(found.library, Used::Own(own));
    assert!(!found.is_host_copy());
    assert_eq!(found.pads, [ds4()]);
    assert_eq!(fake.calls(), 1, "the host's copy is not touched");
}

#[test]
fn the_hints_and_the_launch_environment_reach_the_enumeration() {
    let dir = tempfile::tempdir().expect("temp dir");
    let own = file(&dir.path().join("libSDL3.so"));
    let fake = Fake::that_loads(vec![file_lib(&own)]);

    resolver(&fake, Vec::new())
        .enumerate(&source(3, vec![own]), &setup())
        .expect("pads");

    let asked = fake.asked.borrow();
    assert_eq!(asked[0].1, setup());
    assert_eq!(
        asked[0].1.hints(),
        [("SDL_JOYSTICK_HIDAPI_JOY_CONS".to_owned(), "1".to_owned())]
    );
    assert_eq!(
        asked[0].1.env(),
        [(
            "SDL_GAMECONTROLLER_IGNORE_DEVICES".to_owned(),
            "0x28de/0x11ff".to_owned()
        )]
    );
}

#[test]
fn the_host_copy_is_used_flagged_when_the_install_ships_none() {
    let dir = tempfile::tempdir().expect("temp dir");
    let system = file(&dir.path().join("usr/lib/libSDL3.so.0"));
    let fake = Fake::that_loads(vec![file_lib(&system)]);

    let found = resolver(&fake, vec![system.clone()])
        .enumerate(&source(3, Vec::new()), &setup())
        .expect("pads");

    assert!(found.is_host_copy());
    assert_eq!(
        found.library,
        Used::Host {
            library: system,
            own_failed: Vec::new()
        }
    );
}

#[test]
fn the_host_copy_is_used_flagged_when_the_emulators_own_does_not_load_and_says_why() {
    let dir = tempfile::tempdir().expect("temp dir");
    let own = file(&dir.path().join("publish/libSDL3.so"));
    let system = file(&dir.path().join("usr/lib/libSDL3.so.0"));
    let fake = Fake::that_loads(vec![file_lib(&system)]);

    let found = resolver(&fake, vec![system.clone()])
        .enumerate(&source(3, vec![own.clone()]), &setup())
        .expect("pads");

    let Used::Host {
        library,
        own_failed,
    } = found.library
    else {
        panic!("{:?}", found.library);
    };
    assert_eq!(library, system);
    assert_eq!(own_failed.len(), 1);
    assert_eq!(own_failed[0].library, own.display().to_string());
    assert!(own_failed[0].reason.contains("cannot open shared object"));
}

#[test]
fn the_loader_is_asked_for_the_system_library_by_name_when_no_file_is_known() {
    let fake = Fake::that_loads(vec![file_lib(Path::new("libSDL3.so.0"))]);

    let found = resolver(&fake, Vec::new())
        .enumerate(&source(3, Vec::new()), &setup())
        .expect("pads");

    assert!(found.is_host_copy());
    assert_eq!(
        found.library,
        Used::Host {
            library: PathBuf::from("libSDL3.so.0"),
            own_failed: Vec::new()
        }
    );
}

#[test]
fn when_no_copy_loads_the_command_is_refused_naming_every_path_tried() {
    let dir = tempfile::tempdir().expect("temp dir");
    let own = file(&dir.path().join("publish/libSDL3.so"));
    let system = file(&dir.path().join("usr/lib/libSDL3.so.0"));
    let fake = Fake::that_loads(Vec::new());

    let refused = resolver(&fake, vec![system.clone()])
        .enumerate(&source(3, vec![own.clone()]), &setup())
        .expect_err("nothing loads");

    let said = refused.to_string();
    for path in [own, system] {
        assert!(said.contains(&path.display().to_string()), "{said}");
    }
    assert!(said.contains("libSDL3.so.0"), "{said}");
    assert!(said.contains("cannot open shared object file"), "{said}");
    let Refused::NoLibrary { tried } = refused;
    assert_eq!(
        tried.len(),
        4,
        "own, the system's file, and its two names: {tried:?}"
    );
}

fn flatpak(bundled: &Path) -> SdlSource {
    SdlSource {
        sandbox: Some(SandboxSource {
            app_id: "io.github.ryubing.Ryujinx".to_owned(),
            libraries: vec![PathBuf::from("/app/lib/libSDL3.so.0")],
        }),
        ..source(3, vec![bundled.to_owned()])
    }
}

fn sandbox_lib() -> Library {
    Library::Sandbox {
        app_id: "io.github.ryubing.Ryujinx".to_owned(),
        libraries: vec![PathBuf::from("/app/lib/libSDL3.so.0")],
    }
}

#[test]
fn a_flatpaks_copy_that_does_not_load_on_the_host_is_enumerated_inside_its_sandbox() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bundled = file(&dir.path().join("files/lib/libSDL3.so.0"));
    let system = file(&dir.path().join("usr/lib/libSDL3.so.0"));
    let fake = Fake::that_loads(vec![sandbox_lib(), file_lib(&system)]);

    let found = resolver(&fake, vec![system])
        .enumerate(&flatpak(&bundled), &setup())
        .expect("pads");

    assert_eq!(
        found.library,
        Used::InSandbox {
            app_id: "io.github.ryubing.Ryujinx".to_owned()
        }
    );
    assert!(!found.is_host_copy());
    assert_eq!(found.pads, [ds4()]);
    assert_eq!(
        fake.calls(),
        2,
        "the host load, then the sandbox, and no more"
    );
}

#[test]
fn a_flatpaks_copy_that_loads_on_the_host_is_not_run_in_the_sandbox() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bundled = file(&dir.path().join("files/lib/libSDL3.so.0"));
    let fake = Fake::that_loads(vec![file_lib(&bundled), sandbox_lib()]);

    let found = resolver(&fake, Vec::new())
        .enumerate(&flatpak(&bundled), &setup())
        .expect("pads");

    assert_eq!(found.library, Used::Own(bundled));
    assert_eq!(fake.calls(), 1);
}

#[test]
fn the_host_copy_is_used_flagged_only_when_the_sandbox_fails_too() {
    let dir = tempfile::tempdir().expect("temp dir");
    let bundled = file(&dir.path().join("files/lib/libSDL3.so.0"));
    let system = file(&dir.path().join("usr/lib/libSDL3.so.0"));
    let fake = Fake::that_loads(vec![file_lib(&system)]);

    let found = resolver(&fake, vec![system.clone()])
        .enumerate(&flatpak(&bundled), &setup())
        .expect("pads");

    let Used::Host {
        library,
        own_failed,
    } = found.library
    else {
        panic!("{:?}", found.library);
    };
    assert_eq!(library, system);
    assert_eq!(
        own_failed.len(),
        2,
        "the host load and the sandbox: {own_failed:?}"
    );
    assert!(own_failed[1].library.contains("io.github.ryubing.Ryujinx"));
}

#[test]
fn an_sdl2_emulator_is_enumerated_with_sdl3_and_marked_so() {
    let dir = tempfile::tempdir().expect("temp dir");
    let system = file(&dir.path().join("usr/lib/libSDL3.so.0"));
    let fake = Fake::that_loads(vec![file_lib(&system)]);

    let sdl2 = resolver(&fake, vec![system.clone()])
        .enumerate(&source(2, Vec::new()), &setup())
        .expect("pads");
    let sdl3 = resolver(&fake, vec![system])
        .enumerate(&source(3, Vec::new()), &setup())
        .expect("pads");

    assert!(sdl2.is_sdl3_for_sdl2_emulator());
    assert!(!sdl3.is_sdl3_for_sdl2_emulator());
}

/// A resolver with a cache in a scratch dir and a fixture sysfs.
struct Cached {
    dir: tempfile::TempDir,
    fake: Fake,
    own: PathBuf,
}

impl Cached {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        let own = file(&dir.path().join("publish/libSDL3.so"));
        let sys = dir.path().join("sys");
        fs::create_dir_all(sys.join("class/input")).expect("create sysfs");
        Self {
            fake: Fake::that_loads(vec![file_lib(&own)]),
            own,
            dir,
        }
    }

    fn cache(&self) -> Cache {
        Cache::at(self.dir.path().join("cache/emukeep"))
    }

    fn run(&self, setup: &Setup) -> emukeep_core::controllers::Enumeration {
        Resolver::new(&self.fake, Vec::new())
            .with_cache(self.cache(), self.dir.path().join("sys"))
            .enumerate(&source(3, vec![self.own.clone()]), setup)
            .expect("pads")
    }

    fn plug(&self, number: u32, serial: &str) {
        let device = self
            .dir
            .path()
            .join(format!("sys/class/input/input{number}"));
        fs::create_dir_all(device.join("id")).expect("create the device");
        fs::create_dir_all(device.join("capabilities")).expect("create capabilities");
        fs::write(device.join("capabilities/key"), "1000000000000 0 0 0 0\n").expect("keys");
        fs::write(device.join("uniq"), serial).expect("serial");
        fs::write(device.join("name"), "Wireless Controller").expect("name");
    }
}

#[test]
fn the_second_enumeration_comes_from_the_cache_when_nothing_changed() {
    let t = Cached::new();
    t.plug(7, "aa");

    let first = t.run(&setup());
    let second = t.run(&setup());

    assert!(!first.cached);
    assert!(second.cached);
    assert_eq!(second.pads, first.pads);
    assert_eq!(second.library, first.library);
    assert_eq!(t.fake.calls(), 1);
}

#[test]
fn a_change_of_the_connected_devices_enumerates_again() {
    let t = Cached::new();
    t.plug(7, "aa");
    t.run(&setup());

    t.plug(8, "bb");
    let again = t.run(&setup());

    assert!(!again.cached);
    assert_eq!(t.fake.calls(), 2);
}

#[test]
fn a_change_of_the_librarys_modification_time_enumerates_again() {
    let t = Cached::new();
    t.plug(7, "aa");
    t.run(&setup());

    let later = SystemTime::now() + Duration::from_secs(3600);
    fs::File::options()
        .write(true)
        .open(&t.own)
        .expect("open the library")
        .set_modified(later)
        .expect("touch it");
    let again = t.run(&setup());

    assert!(!again.cached);
    assert_eq!(t.fake.calls(), 2);
}

#[test]
fn a_change_of_a_hint_or_of_the_environment_enumerates_again() {
    let t = Cached::new();
    t.plug(7, "aa");
    t.run(&setup());

    let hint = Setup::new(
        vec![("SDL_JOYSTICK_HIDAPI_JOY_CONS".to_owned(), "0".to_owned())],
        [(
            "SDL_GAMECONTROLLER_IGNORE_DEVICES".to_owned(),
            "0x28de/0x11ff".to_owned(),
        )],
    );
    let env = Setup::new(
        vec![("SDL_JOYSTICK_HIDAPI_JOY_CONS".to_owned(), "1".to_owned())],
        Vec::new(),
    );

    assert!(!t.run(&hint).cached);
    assert!(!t.run(&env).cached);
    assert_eq!(t.fake.calls(), 3);
}

#[test]
fn a_corrupt_cache_enumerates_again_instead_of_failing() {
    let t = Cached::new();
    t.plug(7, "aa");
    t.run(&setup());
    for entry in fs::read_dir(t.dir.path().join("cache/emukeep")).expect("the cache") {
        fs::write(entry.expect("entry").path(), "{ this is not the cache").expect("corrupt");
    }

    let again = t.run(&setup());

    assert!(!again.cached);
    assert_eq!(again.pads, [ds4()]);
}

#[test]
fn a_cache_that_cannot_be_written_does_not_fail_the_enumeration() {
    let t = Cached::new();
    t.plug(7, "aa");
    // A file where the cache's folder should be.
    fs::create_dir_all(t.dir.path().join("cache")).expect("create cache");
    fs::write(t.dir.path().join("cache/emukeep"), "in the way").expect("a file");

    let found = t.run(&setup());

    assert_eq!(found.pads, [ds4()]);
    assert!(!found.cached);
}

#[test]
fn without_a_readable_sysfs_nothing_is_cached() {
    let t = Cached::new();
    fs::remove_dir_all(t.dir.path().join("sys")).expect("remove sysfs");

    t.run(&setup());
    let again = t.run(&setup());

    assert!(!again.cached);
    assert_eq!(t.fake.calls(), 2);
}

#[test]
fn a_failed_enumeration_is_not_kept() {
    let t = Cached::new();
    t.plug(7, "aa");
    let broken = Fake::that_loads(Vec::new());
    let refused = Resolver::new(&broken, Vec::new())
        .with_cache(t.cache(), t.dir.path().join("sys"))
        .enumerate(&source(3, vec![t.own.clone()]), &setup());

    assert!(refused.is_err());
    assert!(!t.run(&setup()).cached);
}
