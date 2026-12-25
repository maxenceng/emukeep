//! `emukeep import`: the `import` context settles, extracts and imports each item; this crate gates
//! it on the doctor's checks, hands it the interruption, the state paths, the Trash and the tools
//! of the machine, and installs the units that start it.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use emukeep_core::adapters::{AdapterRegistry, Host, SystemProcesses};
use emukeep_core::doctor::{Feature, Report, Targets};
use emukeep_core::import::pass::{
    self, Importers, Limits, Merge, Paths, Request, Selection, SystemClock,
};
use emukeep_core::import::ps3::{self, Ps3Importer, Waits};
use emukeep_core::import::ps4::{self, Ps4Importer};
use emukeep_core::import::switch::{self, Options, SwitchImporter};
use emukeep_core::import::trash::{self, Trash};
use emukeep_core::import::wiiu::{self, WiiuImporter};
use emukeep_core::import::{self, install_watch};
use emukeep_core::notify::{self, SystemNotifier};
use emukeep_core::systemd::SystemSystemctl;
use emukeep_core::update::Interrupt;

use crate::gate;
use crate::paths::{state_root, user_units};

/// What `import` was asked.
pub struct Args<'a> {
    pub paths: &'a [PathBuf],
    pub system: Option<&'a str>,
    pub install_watch: bool,
}

/// The systems [`importers`] has one for: what the doctor lists as supported. A test holds the
/// two to the same systems.
const IMPORT_SYSTEMS_WITH_IMPORTERS: [&str; 4] =
    [switch::SYSTEM, ps3::SYSTEM, ps4::SYSTEM, wiiu::SYSTEM];

/// The tools `import` uses, as the doctor asks about them.
pub struct SystemTools;

/// The program `name` in a folder of `PATH`.
pub fn on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

impl emukeep_core::doctor::ImportTools for SystemTools {
    fn importers(&self) -> Vec<String> {
        IMPORT_SYSTEMS_WITH_IMPORTERS
            .iter()
            .map(|system| (*system).to_owned())
            .collect()
    }

    fn seven_zip(&self) -> Result<(), String> {
        on_path("7z")
            .map(|_| ())
            .ok_or_else(|| "7z is not on PATH".to_owned())
    }

    fn notify_send(&self) -> Result<(), String> {
        notify::notify_send_available()
    }

    fn nsz(&self, configured: Option<&Path>) -> Result<PathBuf, String> {
        find_tool("nsz", configured)
    }

    fn ps4_pkg_tool(&self, configured: Option<&Path>) -> Result<PathBuf, String> {
        find_tool("ps4-pkg-tool", configured)
    }

    fn ps3dec(&self) -> Result<PathBuf, String> {
        find_ps3dec()
    }

    fn rpcs3_version(
        &self,
        install: &emukeep_core::adapters::Rpcs3Install,
    ) -> Result<emukeep_core::adapters::version::Version, String> {
        emukeep_core::import::ps3::read_version(install)
    }
}

/// PS3Dec on `PATH`, under the name its package installs it as.
fn find_ps3dec() -> Result<PathBuf, String> {
    on_path("PS3Dec").ok_or_else(|| "PS3Dec is not on PATH".to_owned())
}

/// The program `name`: the one the intent names (`[import.tools] <name>`), which must be there,
/// else the one on `PATH`.
fn find_tool(name: &str, configured: Option<&Path>) -> Result<PathBuf, String> {
    match configured {
        Some(path) if path.is_file() => Ok(path.to_owned()),
        Some(path) => Err(format!(
            "{name} was not found at {} ([import.tools] {name})",
            path.display()
        )),
        None => on_path(name).ok_or_else(|| format!("{name} is not on PATH")),
    }
}

/// The importers there are: one for each system, as each arrives. Each is asked, as it imports,
/// where ES-DE and its emulator keep their folders.
fn importers(
    intent: &emukeep_core::intent::Intent,
    registry: &AdapterRegistry,
    home: &Path,
) -> Importers {
    let nsz = find_tool("nsz", intent.nsz_program(home).as_deref());
    let ps4_pkg_tool = find_tool("ps4-pkg-tool", intent.ps4_pkg_tool_program(home).as_deref());
    Importers::none()
        .with(
            switch::SYSTEM,
            SwitchImporter::new(
                registry.clone(),
                Options {
                    keep_old_updates: intent.keep_old_updates(),
                    nsz,
                },
            ),
        )
        .with(
            ps3::SYSTEM,
            Ps3Importer::new(
                registry.clone(),
                Box::new(SystemProcesses::new()),
                ps3::Options {
                    ps3dec: find_ps3dec(),
                    seven_zip: on_path("7z"),
                    waits: Waits::default(),
                },
            ),
        )
        .with(
            ps4::SYSTEM,
            Ps4Importer::new(
                registry.clone(),
                Box::new(SystemProcesses::new()),
                ps4::Options::new(ps4_pkg_tool, emukeep_core::update::free_space),
            ),
        )
        .with(
            wiiu::SYSTEM,
            WiiuImporter::new(registry.clone(), Box::new(SystemProcesses::new())),
        )
}

pub fn run(report: &Report, registry: &AdapterRegistry, host: &Host, args: &Args<'_>) -> ExitCode {
    let ran = gate::gated(
        report,
        Feature::Import,
        Targets::All,
        &mut std::io::stderr(),
        |intent| {
            if args.install_watch {
                return install(intent, &host.home);
            }
            pass_over(intent, registry, host, args)
        },
    );
    ran.unwrap_or(ExitCode::FAILURE)
}

fn install(intent: &emukeep_core::intent::Intent, home: &Path) -> ExitCode {
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(err) => {
            eprintln!("the path of emukeep cannot be read: {err}");
            return ExitCode::FAILURE;
        }
    };
    let folders: Vec<PathBuf> = intent
        .watch_folders()
        .into_iter()
        .map(|watch| watch.path(home))
        .collect();
    let systemctl = SystemSystemctl::new();
    match install_watch(&user_units(home), &exe, &folders, &|args| {
        systemctl.run(args)
    }) {
        Ok(done) => {
            println!("{done}");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

fn pass_over(
    intent: &emukeep_core::intent::Intent,
    registry: &AdapterRegistry,
    host: &Host,
    args: &Args<'_>,
) -> ExitCode {
    let interrupt = match Interrupt::catch() {
        Ok(interrupt) => interrupt,
        Err(why) => {
            eprintln!("{why}");
            return ExitCode::FAILURE;
        }
    };
    let interrupted = || interrupt.came();
    let home = &host.home;
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".local/share"));
    let now = SystemTime::now;
    let trash = Trash::at(
        &data.join("Trash"),
        trash::current_uid(),
        &trash::device_of_path,
        &now,
    );
    let importers = importers(intent, registry, home);
    let extractor = on_path("7z");
    let notifier = notify::notify_send_available()
        .ok()
        .map(|()| SystemNotifier::new().named("Emulation", "applications-games"));
    let processes = SystemProcesses::new();
    let state = state_root(home);
    let began = now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let backups = state.join("backups/merge-discs").join(began.to_string());
    let merge_machine = import::Machine {
        registry,
        processes: &processes,
        interrupted: &interrupted,
    };
    let merge_request = import::Request {
        dry_run: false,
        force: false,
        backups: &backups,
    };
    // Without ES-DE there is nothing to merge: a run does not say so every time.
    let merge = registry.esde().library().is_ok().then_some(Merge {
        machine: &merge_machine,
        request: &merge_request,
    });
    let (lock, log) = (state.join("import.lock"), state.join("import.log"));
    let result = pass::run(
        intent,
        &pass::Machine {
            importers: &importers,
            clock: &SystemClock,
            trash: &trash,
            extractor: extractor.as_deref(),
            notify: notifier
                .as_ref()
                .map(|n| n as &dyn emukeep_core::notify::Notify),
            interrupted: &interrupted,
            merge,
            limits: Limits::default(),
        },
        &Request {
            paths: Paths {
                home,
                lock: &lock,
                log: &log,
            },
            selection: if args.paths.is_empty() {
                Selection::Watching
            } else {
                Selection::Items {
                    paths: args.paths,
                    system: args.system,
                }
            },
        },
    );
    let _ = std::io::stdout().write_all(pass::text(&result).as_bytes());
    if result.succeeded() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_the_intent_names_must_be_there_and_none_named_is_looked_for_on_path() {
        let dir = tempfile::tempdir().expect("temp dir");
        let tool = dir.path().join("ps4-pkg-tool");
        std::fs::write(&tool, "").expect("a file");

        assert_eq!(find_tool("ps4-pkg-tool", Some(&tool)), Ok(tool.clone()));
        let why =
            find_tool("ps4-pkg-tool", Some(&dir.path().join("nowhere"))).expect_err("not there");
        assert!(why.contains("[import.tools] ps4-pkg-tool"), "{why}");
        let why = find_tool("a-tool-nobody-installs", None).expect_err("not on PATH");
        assert_eq!(why, "a-tool-nobody-installs is not on PATH");
    }

    #[test]
    fn the_doctor_lists_exactly_the_systems_an_importer_is_registered_for() {
        let home = tempfile::tempdir().expect("temp home");
        let dir = home.path().join("intent");
        std::fs::create_dir(&dir).expect("intent dir");
        std::fs::write(dir.join("emukeep.toml"), "").expect("emukeep.toml");
        let registry = AdapterRegistry::new(home.path());
        let intent = emukeep_core::intent::load(&dir, &registry).expect("an empty intent loads");

        let registration = importers(&intent, &registry, home.path());
        let mut registered: Vec<&str> = registration.systems().collect();
        registered.sort_unstable();
        let mut listed = IMPORT_SYSTEMS_WITH_IMPORTERS.to_vec();
        listed.sort_unstable();

        assert_eq!(registered, listed);
    }
}
