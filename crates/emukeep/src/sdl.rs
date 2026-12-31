//! Whether each emulator's SDL3 loads, found with the `controllers` context and handed to `doctor`
//! as a value.
//!
//! `controllers` lists the pads and `adapters` say which SDL an install reads input through;
//! neither reads the other nor `doctor`, so this crate, which holds them all, joins them.

use std::io::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use emukeep_core::adapters::{Adapter, Host, Install};
use emukeep_core::controllers::{
    Cache, FlatpakEnumerator, PadEnumerator, Refused, Resolver, Routed, Sdl3, Setup, Tried, Used,
    cache_dir, serve, system_libraries,
};
use emukeep_core::doctor::{SdlFinding, SdlInstall, SdlResult};

/// Where the kernel lists its devices.
const SYS: &str = "/sys";

/// Where a distribution keeps its libSDL3.
const SYSTEM_DIRS: [&str; 6] = [
    "/usr/lib",
    "/usr/lib64",
    "/usr/lib/x86_64-linux-gnu",
    "/usr/local/lib",
    "/lib",
    "/lib64",
];

/// What loading `adapter`'s SDL3 found, on this machine.
pub fn this_machine(host: &Host, adapter: &dyn Adapter) -> SdlFinding {
    on_this_machine(host, |resolver| finding(host, adapter, resolver))
}

/// Runs `use_it` with the resolver of this machine: it enumerates on the host, and inside a
/// Flatpak's sandbox where the emulator's own libSDL3 does not load on the host.
pub fn on_this_machine<T>(host: &Host, use_it: impl FnOnce(&Resolver<'_>) -> T) -> T {
    within(host, None, use_it)
}

/// [`on_this_machine`], giving up on a sandbox that has not listed the pads within `timeout`:
/// a launch has a time budget, and a pad it cannot list costs only the steps that need it.
pub fn within<T>(
    host: &Host,
    timeout: Option<Duration>,
    use_it: impl FnOnce(&Resolver<'_>) -> T,
) -> T {
    let sandbox = match timeout {
        Some(timeout) => FlatpakEnumerator::system_within(timeout),
        None => FlatpakEnumerator::system(),
    };
    let unavailable = Unavailable;
    let sandbox: &dyn PadEnumerator = match &sandbox {
        Ok(enumerator) => enumerator,
        Err(_) => &unavailable,
    };
    let routed = Routed {
        host: &Sdl3,
        sandbox,
    };
    use_it(&resolver(host, &routed))
}

/// The resolver for this machine, which keeps what it enumerates in the user's cache.
pub fn resolver<'a>(host: &Host, enumerator: &'a dyn PadEnumerator) -> Resolver<'a> {
    let mut dirs: Vec<PathBuf> = host
        .env
        .get("LD_LIBRARY_PATH")
        .map(|paths| std::env::split_paths(paths).collect())
        .unwrap_or_default();
    dirs.extend(SYSTEM_DIRS.map(PathBuf::from));
    Resolver::new(enumerator, system_libraries(&dirs))
        .with_cache(Cache::at(cache_dir(host)), PathBuf::from(SYS))
}

/// The SDL environment of the host: the launch environment `pads` enumerates under.
pub fn setup(host: &Host, hints: Vec<(String, String)>) -> Setup {
    Setup::new(
        hints,
        host.env
            .iter()
            .filter_map(|(name, value)| Some((name.clone(), value.to_str()?.to_owned()))),
    )
}

/// What loading the SDL3 of each of `adapter`'s installs found, with `resolver`.
pub fn finding(host: &Host, adapter: &dyn Adapter, resolver: &Resolver<'_>) -> SdlFinding {
    let mut sources = Vec::new();
    for install in &adapter.installs() {
        match adapter.sdl_source(install) {
            Ok(source) => sources.extend(source.map(|source| (install.clone(), source))),
            Err(err) => return SdlFinding::Unknown(err.to_string()),
        }
    }
    let found: Vec<SdlInstall> = sources
        .iter()
        .map(|(install, source)| {
            let result = match resolver.enumerate(source, &setup(host, source.hints.clone())) {
                Ok(listed) => match listed.library {
                    Used::Own(path) => SdlResult::OwnCopy {
                        library: path.display().to_string(),
                    },
                    Used::InSandbox { app_id } => SdlResult::InSandbox { app_id },
                    Used::Host {
                        library,
                        own_failed,
                    } => SdlResult::HostCopy {
                        library: library.display().to_string(),
                        own_failed: own_failed.iter().map(tried).collect(),
                    },
                },
                Err(Refused::NoLibrary { tried: all }) => SdlResult::NoCopy {
                    tried: all.iter().map(tried).collect(),
                },
            };
            SdlInstall {
                label: label(adapter, install),
                emulator_sdl_major: source.major,
                result,
            }
        })
        .collect();
    if found.is_empty() {
        SdlFinding::NotApplicable
    } else {
        SdlFinding::Installs(found)
    }
}

fn tried(tried: &Tried) -> String {
    format!("{}: {}", tried.library, tried.reason)
}

/// `Flatpak 1.4.0`: the kind and, when it is known, the version.
fn label(adapter: &dyn Adapter, install: &Install) -> String {
    let kind = format!("{:?}", install.kind);
    match (&install.version, adapter.version_scheme()) {
        (Some(version), Some(scheme)) => format!("{kind} {}", scheme.format(version)),
        _ => kind,
    }
}

/// `emukeep sdl-enumerate`: the first of `libraries` that loads here lists the pads, printed as
/// JSON for the emukeep outside the sandbox to read. Run inside a Flatpak's sandbox, where the
/// emulator's own libSDL3 loads.
pub fn enumerate_here(libraries: &[PathBuf], hints: &[String], env: &[String]) -> ExitCode {
    let pairs = |list: &[String]| -> Vec<(String, String)> {
        list.iter()
            .filter_map(|item| item.split_once('='))
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .collect()
    };
    let setup = Setup::new(pairs(hints), pairs(env));
    match serve(&Sdl3, libraries, &setup) {
        Ok(out) => {
            // A closed stdout still ends the command; what could not be said is the reader's.
            let _ = std::io::stdout().write_all(out.as_bytes());
            ExitCode::SUCCESS
        }
        Err(err) => {
            let _ = writeln!(std::io::stderr(), "{err}");
            ExitCode::FAILURE
        }
    }
}

/// What stands in for the sandbox runner when emukeep cannot find its own binary to run in one.
struct Unavailable;

impl PadEnumerator for Unavailable {
    fn enumerate(
        &self,
        _: &emukeep_core::controllers::Library,
        _: &Setup,
    ) -> Result<
        Vec<emukeep_core::controllers::ConnectedPad>,
        emukeep_core::controllers::EnumerateError,
    > {
        Err(emukeep_core::controllers::EnumerateError::new(
            "emukeep cannot find its own binary to run in the sandbox",
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use emukeep_core::adapters::{EmuDeckAdapter, RyubingAdapter};
    use emukeep_core::controllers::{ConnectedPad, EnumerateError, Library};

    use super::*;

    /// Loads the files it is told to, and lists no pad.
    struct Loads(Vec<Library>);

    impl PadEnumerator for Loads {
        fn enumerate(
            &self,
            library: &Library,
            _: &Setup,
        ) -> Result<Vec<ConnectedPad>, EnumerateError> {
            if self.0.contains(library) {
                Ok(Vec::new())
            } else {
                Err(EnumerateError::new("cannot open shared object file"))
            }
        }
    }

    /// A home with Ryubing's tarball and a copy of libSDL3 beside it.
    fn home_with_tarball() -> (tempfile::TempDir, PathBuf) {
        let home = tempfile::tempdir().expect("temp dir");
        let publish = home.path().join("Applications/publish");
        fs::create_dir_all(&publish).expect("create the tarball");
        fs::write(publish.join("Ryujinx"), "not a program").expect("write the executable");
        fs::write(publish.join("libSDL3.so"), "not a library").expect("write the library");
        let own = publish.join("libSDL3.so");
        (home, own)
    }

    fn host(home: &Path) -> Host {
        Host {
            flatpak_system: None,
            ..Host::at(home)
        }
    }

    fn found(home: &Path, loads: &Loads, system: Vec<PathBuf>) -> SdlFinding {
        let adapter = RyubingAdapter::new("ryubing", host(home));
        let resolver = Resolver::new(loads, system);
        finding(&host(home), &adapter, &resolver)
    }

    fn only(found: SdlFinding) -> SdlInstall {
        let SdlFinding::Installs(mut installs) = found else {
            panic!("{found:?}");
        };
        assert_eq!(installs.len(), 1);
        installs.remove(0)
    }

    #[test]
    fn an_install_whose_own_copy_loads_says_which() {
        let (home, own) = home_with_tarball();

        let install = only(found(
            home.path(),
            &Loads(vec![Library::File(own.clone())]),
            Vec::new(),
        ));

        assert_eq!(install.label, "Tarball");
        assert_eq!(install.emulator_sdl_major, 3);
        assert_eq!(
            install.result,
            SdlResult::OwnCopy {
                library: own.display().to_string()
            }
        );
    }

    #[test]
    fn an_own_copy_that_fails_leaves_the_hosts_with_the_reason() {
        let (home, own) = home_with_tarball();
        let system = PathBuf::from("/usr/lib/libSDL3.so.0");

        let install = only(found(
            home.path(),
            &Loads(vec![Library::File(system.clone())]),
            vec![system.clone()],
        ));

        let SdlResult::HostCopy {
            library,
            own_failed,
        } = install.result
        else {
            panic!("{:?}", install.result);
        };
        assert_eq!(library, system.display().to_string());
        assert_eq!(
            own_failed,
            [format!("{}: cannot open shared object file", own.display())]
        );
    }

    #[test]
    fn no_copy_that_loads_names_every_path_tried() {
        let (home, own) = home_with_tarball();

        let install = only(found(home.path(), &Loads(Vec::new()), Vec::new()));

        let SdlResult::NoCopy { tried } = install.result else {
            panic!("{:?}", install.result);
        };
        assert_eq!(tried.len(), 3, "{tried:?}");
        assert!(tried[0].starts_with(&own.display().to_string()));
        assert!(tried[1].starts_with("libSDL3.so.0"));
    }

    #[test]
    fn a_target_with_no_install_or_no_sdl_source_is_not_applicable() {
        let home = tempfile::tempdir().expect("temp dir");
        let loads = Loads(Vec::new());
        let resolver = Resolver::new(&loads, Vec::new());
        let host = host(home.path());

        let ryubing = RyubingAdapter::new("ryubing", host.clone());
        let emudeck = EmuDeckAdapter::new("emudeck", host.clone());

        assert_eq!(
            finding(&host, &ryubing, &resolver),
            SdlFinding::NotApplicable
        );
        assert_eq!(
            finding(&host, &emudeck, &resolver),
            SdlFinding::NotApplicable
        );
    }

    #[test]
    fn the_setup_is_the_emulators_hints_and_the_hosts_sdl_environment() {
        let mut host = Host::at(Path::new("/home/user"));
        host.env.insert("PATH".to_owned(), "/usr/bin".into());
        host.env.insert(
            "SDL_GAMECONTROLLER_IGNORE_DEVICES".to_owned(),
            "0x28de/0x11ff".into(),
        );

        let setup = setup(
            &host,
            vec![("SDL_JOYSTICK_HIDAPI_JOY_CONS".into(), "1".into())],
        );

        assert_eq!(setup.hints().len(), 1);
        assert_eq!(
            setup.env(),
            [(
                "SDL_GAMECONTROLLER_IGNORE_DEVICES".to_owned(),
                "0x28de/0x11ff".to_owned()
            )]
        );
    }
}
