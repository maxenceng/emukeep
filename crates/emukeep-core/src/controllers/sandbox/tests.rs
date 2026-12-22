use std::cell::RefCell;

use super::*;
use crate::controllers::{PadType, SdlGuid};

/// What the runner was asked, and the answer it gives.
struct FakeRunner {
    asked: RefCell<Vec<(String, Vec<String>)>>,
    answer: Result<Output, String>,
}

impl FakeRunner {
    fn answering(answer: Result<Output, String>) -> Self {
        Self {
            asked: RefCell::new(Vec::new()),
            answer,
        }
    }

    fn args(&self) -> Vec<String> {
        self.asked.borrow()[0].1.clone()
    }
}

impl Runner for FakeRunner {
    fn run(&self, program: &str, args: &[String]) -> Result<Output, String> {
        self.asked
            .borrow_mut()
            .push((program.to_owned(), args.to_vec()));
        self.answer.clone()
    }
}

fn ds4() -> ConnectedPad {
    ConnectedPad {
        order: 0,
        guid: SdlGuid::parse("030000004c050000cc09000000006800").expect("a GUID"),
        vendor: 0x054c,
        product: 0x09cc,
        serial: None,
        name: "Wireless Controller".to_owned(),
        kind: PadType::Ps4,
        details: Default::default(),
    }
}

fn ok(stdout: String) -> Result<Output, String> {
    Ok(Output {
        success: true,
        stdout,
        stderr: String::new(),
    })
}

fn sandbox() -> Library {
    Library::Sandbox {
        app_id: "io.github.ryubing.Ryujinx".to_owned(),
        libraries: vec![
            PathBuf::from("/app/lib/libSDL3.so.0"),
            PathBuf::from("/app/ryujinx/libSDL3.so"),
        ],
    }
}

fn setup() -> Setup {
    Setup::new(
        vec![
            ("SDL_JOYSTICK_HIDAPI_JOY_CONS".to_owned(), "1".to_owned()),
            ("SDL_X".to_owned(), "a=b".to_owned()),
        ],
        [(
            "SDL_GAMECONTROLLER_IGNORE_DEVICES".to_owned(),
            "0x28de/0x11ff".to_owned(),
        )],
    )
}

fn enumerator(runner: FakeRunner) -> FlatpakEnumerator<FakeRunner> {
    FlatpakEnumerator::new(runner, PathBuf::from("/opt/emukeep/bin/emukeep"))
}

#[test]
fn flatpak_runs_emukeeps_own_mode_instead_of_the_emulator_with_the_binary_exposed_read_only() {
    let runner = FakeRunner::answering(ok(wire::output("/app/lib/libSDL3.so.0", &[ds4()])));
    let enumerator = enumerator(runner);

    let pads = enumerator.enumerate(&sandbox(), &setup()).expect("pads");

    assert_eq!(pads, [ds4()]);
    assert_eq!(enumerator.runner.asked.borrow()[0].0, "flatpak");
    assert_eq!(
        enumerator.runner.args(),
        [
            "run",
            "--command=/opt/emukeep/bin/emukeep",
            "--filesystem=/opt/emukeep/bin/emukeep:ro",
            "--env=SDL_GAMECONTROLLER_IGNORE_DEVICES=0x28de/0x11ff",
            "io.github.ryubing.Ryujinx",
            "sdl-enumerate",
            "--library=/app/lib/libSDL3.so.0",
            "--library=/app/ryujinx/libSDL3.so",
            "--library=/usr/lib/x86_64-linux-gnu/libSDL3.so.0",
            "--library=/usr/lib/libSDL3.so.0",
            "--library=/usr/lib64/libSDL3.so.0",
            "--hint=SDL_JOYSTICK_HIDAPI_JOY_CONS=1",
            "--hint=SDL_X=a=b",
            "--env=SDL_GAMECONTROLLER_IGNORE_DEVICES=0x28de/0x11ff",
        ]
    );
}

#[test]
fn a_flatpak_that_exits_with_an_error_is_a_failure_with_what_it_said() {
    let runner = FakeRunner::answering(Ok(Output {
        success: false,
        stdout: String::new(),
        stderr: "error: app/io.github.ryubing.Ryujinx not installed\nmore\n".to_owned(),
    }));

    let err = enumerator(runner)
        .enumerate(&sandbox(), &setup())
        .expect_err("a failure");

    assert!(err.message.contains("not installed"), "{err}");
}

#[test]
fn flatpak_that_cannot_be_started_is_a_failure_with_why() {
    let runner = FakeRunner::answering(Err("No such file or directory".to_owned()));

    let err = enumerator(runner)
        .enumerate(&sandbox(), &setup())
        .expect_err("a failure");

    assert!(err.message.contains("No such file"), "{err}");
}

#[test]
fn output_that_is_not_what_the_mode_prints_is_a_failure() {
    let runner = FakeRunner::answering(ok("Gtk-Message: no display\n".to_owned()));

    let err = enumerator(runner)
        .enumerate(&sandbox(), &setup())
        .expect_err("a failure");

    assert!(err.message.contains("could not be read"), "{err}");
}

#[test]
fn a_binary_whose_path_has_a_colon_cannot_be_exposed_and_is_not_run() {
    let enumerator = FlatpakEnumerator::new(
        FakeRunner::answering(ok(String::new())),
        PathBuf::from("/opt/a:b/emukeep"),
    );

    let err = enumerator
        .enumerate(&sandbox(), &setup())
        .expect_err("a refusal");

    assert!(err.message.contains("':'"), "{err}");
    assert!(enumerator.runner.asked.borrow().is_empty());
}

#[test]
fn a_library_on_the_host_is_not_for_the_sandbox_runner() {
    let enumerator = enumerator(FakeRunner::answering(ok(String::new())));

    let err = enumerator
        .enumerate(
            &Library::File(PathBuf::from("/usr/lib/libSDL3.so")),
            &setup(),
        )
        .expect_err("a refusal");

    assert!(err.message.contains("sandbox"), "{err}");
    assert!(enumerator.runner.asked.borrow().is_empty());
}

/// An enumerator in the sandbox: loads the files it is told load.
struct Loads(Vec<PathBuf>);

impl PadEnumerator for Loads {
    fn enumerate(&self, library: &Library, _: &Setup) -> Result<Vec<ConnectedPad>, EnumerateError> {
        match library {
            Library::File(path) if self.0.contains(path) => Ok(vec![ds4()]),
            _ => Err(EnumerateError::new("cannot open shared object file")),
        }
    }
}

#[test]
fn the_mode_prints_what_the_first_library_that_loads_listed() {
    let loads = Loads(vec![PathBuf::from("/app/ryujinx/libSDL3.so")]);
    let libraries = [
        PathBuf::from("/app/lib/libSDL3.so.0"),
        PathBuf::from("/app/ryujinx/libSDL3.so"),
    ];

    let printed = serve(&loads, &libraries, &setup()).expect("output");

    let (library, pads) = wire::read_output(&printed).expect("what it printed reads back");
    assert_eq!(library, "/app/ryujinx/libSDL3.so");
    assert_eq!(pads, [ds4()]);
}

#[test]
fn the_mode_fails_naming_every_library_when_none_loads() {
    let libraries = [
        PathBuf::from("/app/lib/libSDL3.so.0"),
        PathBuf::from("/usr/lib/x86_64-linux-gnu/libSDL3.so.0"),
    ];

    let err = serve(&Loads(Vec::new()), &libraries, &setup()).expect_err("none loads");

    for library in libraries {
        assert!(
            err.message.contains(&library.display().to_string()),
            "{err}"
        );
    }
}

#[test]
fn the_sandboxs_runtime_copy_is_tried_after_the_apps() {
    let libraries = sandbox_candidates(&[PathBuf::from("/app/lib/libSDL3.so.0")]);

    assert_eq!(libraries[0], PathBuf::from("/app/lib/libSDL3.so.0"));
    assert!(libraries.len() > 1);
    assert!(libraries.iter().all(|path| path.is_absolute()));
}
