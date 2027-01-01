//! Thin CLI entry: parses arguments, runs the checks a command needs, and calls into
//! `emukeep-core`.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use emukeep_core::adapters::{AdapterRegistry, Host, SystemProcesses};
use emukeep_core::apply::{self, Request};
use emukeep_core::doctor::{self, Feature, Machine, Report, SdlFinding, Targets};
use emukeep_core::intent;

mod automap;
mod display;
mod first_run;
mod gate;
mod import;
mod launch;
mod layouts;
mod merge_discs;
mod other_flatpaks;
mod pads;
mod paths;
mod promotion;
mod prune;
mod sdl;
mod update;

#[derive(Parser)]
#[command(
    about = "Keeps your emulator settings across frontend resets, updates and controller changes"
)]
#[command(version = emukeep_core::VERSION, subcommand_required = true, arg_required_else_help = true)]
struct Cli {
    #[arg(
        long,
        global = true,
        value_name = "DIR",
        help = "The intent dir. Otherwise EMUKEEP_INTENT, then $XDG_CONFIG_HOME/emukeep, then \
        ~/.config/emukeep"
    )]
    intent: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(
        about = "Report, per feature, whether it can be used here and what is missing. Changes nothing"
    )]
    Doctor {
        #[arg(
            long,
            value_name = "NAME",
            help = "Check as if this display profile were the one that matched. Otherwise \
            EMUKEEP_PROFILE"
        )]
        profile: Option<String>,
        #[arg(long, help = "Print the report as JSON")]
        json: bool,
    },
    #[command(
        about = "Write the intent into each target's own files. A target that runs, or whose checks fail, \
        is refused and left as it is; the others are still applied"
    )]
    Apply {
        #[arg(
            value_name = "TARGET",
            help = "The targets to apply; every target of the intent when none is named"
        )]
        targets: Vec<String>,
        #[arg(
            long,
            help = "List what would change, after the same checks, and write nothing"
        )]
        dry_run: bool,
        #[arg(
            long,
            help = "Write a target even when the running processes cannot be listed, so whether it runs \
            is not known. A target known to run is refused all the same"
        )]
        force: bool,
        #[arg(
            long,
            value_name = "NAME",
            help = "Write this display profile whatever the display matches. Otherwise EMUKEEP_PROFILE, \
            else the first profile that matches the display, else `default`"
        )]
        profile: Option<String>,
        #[arg(long, help = "Print the report as JSON")]
        json: bool,
    },
    #[command(
        about = "List the per-game settings that change nothing and the controller profiles a game names \
        that are not there, for Dolphin, PCSX2, DuckStation, Cemu, Eden, Azahar, Ryubing and \
        RetroArch. Writes nothing unless `--apply`, which backs up each file it changes first"
    )]
    Prune {
        #[arg(
            value_name = "TARGET",
            help = "The targets to look at; every target of the intent when none is named"
        )]
        targets: Vec<String>,
        #[arg(
            long,
            help = "Remove what is listed: keys that change nothing, references to missing profiles, and \
            files with nothing left. Each changed file is copied to the state folder first"
        )]
        apply: bool,
        #[arg(
            long,
            help = "Write a target even when the running processes cannot be listed, so whether it runs \
            is not known. A target known to run is refused all the same"
        )]
        force: bool,
        #[arg(long, help = "Print the report as JSON")]
        json: bool,
    },
    #[command(
        about = "Start an emulator the way the intent sets it up: refused when it runs, then a full apply \
        of that one target, the layouts, the drift fixes and the pre-launch hooks, then the \
        game's launch entries. A step that fails is logged to launch.log and the emulator starts \
        all the same. Exits with the emulator's code when it stays the parent (Cemu, Azahar)"
    )]
    Launch {
        #[arg(
            value_name = "EMULATOR",
            help = "The emulator to start, as the intent names it"
        )]
        emulator: String,
        #[arg(
            long,
            value_name = "NAME",
            help = "Write this display profile whatever the display matches. Otherwise EMUKEEP_PROFILE, \
            else the first profile that matches the display, else `default`"
        )]
        profile: Option<String>,
        #[arg(
            last = true,
            value_name = "EMULATOR ARGS",
            help = "The arguments the emulator is given, after `--`"
        )]
        args: Vec<String>,
    },
    #[command(
        about = "List every pad binding of the emulators, in their active configs and saved profiles, as \
        ok, drifted (the same pad on another connection), stale (no such pad is connected) or \
        unknown. With --fix, rewrite the drifted ones to the id the pad has now. Fails while a \
        stale binding remains, or when a fix was refused or failed"
    )]
    Pads {
        #[arg(
            value_name = "TARGET",
            help = "The targets to list; every emulator of the intent when none is named"
        )]
        targets: Vec<String>,
        #[arg(
            long,
            help = "Rewrite each drifted binding. A target that runs, or that EmuDeck's AutoMap rewrites \
            at each launch, is refused and left as it is; the others are still fixed"
        )]
        fix: bool,
        #[arg(
            long,
            requires = "fix",
            help = "With --fix, also point each stale binding of an active config at the connected pad \
            of the same family in its player slot. A saved profile's stale binding is only \
            reported"
        )]
        yes: bool,
        #[arg(
            long,
            help = "Write a target even when the running processes cannot be listed, so whether it runs \
            is not known. A target known to run is refused all the same"
        )]
        force: bool,
    },
    #[command(
        name = "check-update",
        about = "Start a build of an emulator on a scratch copy of your config, and say what becomes of \
        each entry of your intent: kept, renamed (with a hint), dropped, reset or meaning \
        changed. Your own files are not touched. Exits 0 when every entry is kept, 1 when any is \
        not, 2 when the probe could not tell, 3 when nothing was probed"
    )]
    CheckUpdate {
        #[arg(
            value_name = "EMULATOR",
            help = "The emulator to probe, as the intent names it"
        )]
        emulator: String,
        #[arg(
            long,
            value_name = "PATH",
            help = "A build you have: an AppImage, an unpacked folder or a Flatpak app folder"
        )]
        build: Option<PathBuf>,
        #[arg(
            long,
            help = "Fetch the build of the install that `launch` starts and probe that: for a program, \
            the release of the channel the intent's `[update.<emulator>]` names (`stable` unless \
            it says otherwise); for a Flatpak, a Flathub commit of its installed ref, pulled \
            without deploying it"
        )]
        candidate: bool,
        #[arg(
            long,
            help = "Do not install a runtime branch the candidate needs: the probe is inconclusive \
            instead, naming the branch and its size"
        )]
        no_runtime_install: bool,
        #[arg(long, help = "Print the report as JSON")]
        json: bool,
        #[arg(long, value_name = "SECS", default_value_t = update::DEFAULT_TIMEOUT, help = "Kill the probed build after this many seconds")]
        timeout: u64,
    },
    #[command(
        about = "Update each emulator to the build of its channel, never through EmuDeck: fetch and \
        verify the candidate, probe it with check-update, back up the config, put the new build \
        in place, apply the intent and record what is installed. A candidate check-update finds \
        would lose an entry is held back and notified. An emulator that runs is skipped; while \
        ES-DE runs nothing is done. Exits 1 when an emulator failed; whatever a failure changed \
        is put back"
    )]
    Update {
        #[arg(
            value_name = "EMULATOR",
            help = "The emulators to update; every one the intent names when none is named. Only \
            AppImage installs of emulators that publish releases, and Flathub installs, are \
            updated; the others are listed as not updated by emukeep, as is every other \
            installed Flatpak app when none is named"
        )]
        emulators: Vec<String>,
        #[arg(
            long,
            help = "Also update when check-update cannot tell whether the candidate keeps the intent"
        )]
        accept_inconclusive: bool,
        #[arg(
            long,
            help = "Install a candidate older than the installed build, and restore the config backup \
            taken while the emulator had that version; refused when there is none"
        )]
        allow_downgrade: bool,
        #[arg(long, conflicts_with_all = ["emulators", "scheduled"], help = "Install and enable a systemd user timer that runs `update --scheduled` daily, and \
            update nothing now")]
        install_timer: bool,
        #[arg(long, conflicts_with_all = ["emulators", "install_timer", "scheduled"], help = "Print the installed Flatpak apps your own timer may update, one `user <ref>` or \
            `system <ref>` per line: all but those of an emulator the intent names and emukeep \
            can test. Fetch, update and write nothing")]
        list_other_flatpaks: bool,
        #[arg(
            long,
            hide = true,
            help = "Update only when the last good run is 7 days old or more: what the timer runs"
        )]
        scheduled: bool,
        #[arg(long, value_name = "SECS", default_value_t = update::DEFAULT_TIMEOUT, help = "Kill each probed build after this many seconds")]
        timeout: u64,
    },
    #[command(
        about = "Put back the build an emulator had before its last update, with the config backup taken \
        then. Refused, changing nothing, when the emulator runs or no previous build is kept"
    )]
    Rollback {
        #[arg(value_name = "EMULATOR", help = "The emulator, as the intent names it")]
        emulator: String,
    },
    #[command(
        name = "merge-discs",
        about = "Put the discs of each multi-disc game into one `Game.m3u/` folder ES-DE shows as one \
        game, on the systems whose ES-DE extension list holds `.m3u` and whose active emulator \
        reads it; the others are skipped with the reason. Moves the first disc's game and media \
        to the folder, renames RetroArch's saves after a backup, and puts right what \
        `m3u_merge.py` left. Refused while ES-DE runs. Exits 1 for a refusal or a set that was \
        put back"
    )]
    MergeDiscs {
        #[arg(
            long,
            help = "List every merge, uncertain set, skipped system, repair and rename, and write \
            nothing"
        )]
        dry_run: bool,
        #[arg(
            long,
            help = "Go on when the running processes cannot be listed, so whether ES-DE or an emulator \
            runs is not known. What is known to run is refused all the same"
        )]
        force: bool,
    },
    #[command(
        about = "Import games downloaded into the watch folders of `[import.watch]` \
        (`~/Downloads/switch`, `ps3`, `ps4` and `wiiu` by default): wait for each download to \
        settle, extract archives with your `7z`, hand the files to the system's importer, send \
        what was consumed to the Trash and what failed to \
        `~/Downloads/emu-import-failed/<system>/`, and tell you once. Then runs merge-discs. A \
        system with no importer yet has its folder left as it is. An item that fails is reported \
        and still exits 0; a refusal exits 1"
    )]
    Import {
        #[arg(
            value_name = "PATH",
            conflicts_with = "install_watch",
            help = "Import these now, without the wait to settle, in the system of the watch folder each \
            is in. With none, every watch folder is passed over"
        )]
        paths: Vec<PathBuf>,
        #[arg(
            long,
            value_name = "SYSTEM",
            requires = "paths",
            help = "The system of the paths, when they are in no watch folder"
        )]
        system: Option<String>,
        #[arg(
            long,
            help = "Write and enable the systemd user units that run `import` when a watch folder \
            changes, and every 15 minutes. Refused while emuscripts' emu-import units are \
            enabled"
        )]
        install_watch: bool,
    },
    #[command(
        name = "sdl-enumerate",
        hide = true,
        about = "Lists the pads a copy of libSDL3 sees, as JSON. emukeep runs this itself inside a \
        Flatpak's sandbox, where its own libSDL3 loads; it is not for people"
    )]
    SdlEnumerate {
        #[arg(
            long = "library",
            value_name = "PATH",
            help = "A libSDL3 to try, in order; the first that loads is used"
        )]
        libraries: Vec<PathBuf>,
        #[arg(
            long = "hint",
            value_name = "NAME=VALUE",
            help = "An SDL hint, as NAME=VALUE"
        )]
        hints: Vec<String>,
        #[arg(
            long = "env",
            value_name = "NAME=VALUE",
            help = "A variable of the launch environment, as NAME=VALUE"
        )]
        env: Vec<String>,
    },
}

/// clap's own exit for a usage error, except under `check-update`, whose exit 2 means
/// inconclusive: there bad arguments are a refusal, exit 3, reported as any other.
fn usage_error(err: &clap::Error) -> ExitCode {
    use clap::error::ErrorKind;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let shown = matches!(
        err.kind(),
        ErrorKind::DisplayHelp
            | ErrorKind::DisplayVersion
            | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
    );
    match args.iter().position(|arg| arg == "check-update") {
        Some(at) if !shown => update::refuse_arguments(&args[at + 1..], &err.to_string()),
        _ => err.exit(),
    }
}

fn main() -> ExitCode {
    let began = std::time::Instant::now();
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) => return usage_error(&err),
    };
    match cli.command {
        Command::Launch {
            emulator,
            profile,
            args,
        } => {
            let registry = launch::registry();
            let report = examine_with(
                &registry,
                cli.intent.as_deref(),
                Look::NOTHING,
                profile.as_deref(),
            );
            launch::run(
                &report,
                registry,
                &launch::Args {
                    emulator: &emulator,
                    args: &args,
                    profile: profile.as_deref(),
                },
                began,
            )
        }
        Command::SdlEnumerate {
            libraries,
            hints,
            env,
        } => sdl::enumerate_here(&libraries, &hints, &env),
        Command::CheckUpdate {
            emulator,
            build,
            candidate,
            no_runtime_install,
            json,
            timeout,
        } => {
            let registry = registry();
            let report = examine_with(&registry, cli.intent.as_deref(), Look::UPDATE, None);
            update::run(
                &report,
                &registry,
                &host().home,
                &update::Args {
                    emulator: &emulator,
                    build: build.as_deref(),
                    candidate,
                    install_runtimes: !no_runtime_install,
                    json,
                    timeout: std::time::Duration::from_secs(timeout),
                },
            )
        }
        Command::Update {
            emulators,
            accept_inconclusive,
            allow_downgrade,
            install_timer,
            list_other_flatpaks,
            scheduled,
            timeout,
        } => {
            let registry = registry();
            if list_other_flatpaks {
                return other_flatpaks::run(&registry, cli.intent.as_deref());
            }
            promotion::run(
                &host(),
                &registry,
                || examine_with(&registry, cli.intent.as_deref(), Look::UPDATE, None),
                &promotion::Args {
                    emulators: &emulators,
                    accept_inconclusive,
                    allow_downgrade,
                    install_timer,
                    scheduled,
                    timeout: std::time::Duration::from_secs(timeout),
                },
            )
        }
        Command::MergeDiscs { dry_run, force } => {
            let registry = registry();
            let report = examine_with(&registry, cli.intent.as_deref(), Look::NOTHING, None);
            merge_discs::run(
                &report,
                &registry,
                &host(),
                &merge_discs::Args { dry_run, force },
            )
        }
        Command::Import {
            paths,
            system,
            install_watch,
        } => {
            let registry = registry();
            let report = examine_with(&registry, cli.intent.as_deref(), Look::NOTHING, None);
            import::run(
                &report,
                &registry,
                &host(),
                &import::Args {
                    paths: &paths,
                    system: system.as_deref(),
                    install_watch,
                },
            )
        }
        Command::Rollback { emulator } => {
            let registry = registry();
            let report = examine_with(&registry, cli.intent.as_deref(), Look::NOTHING, None);
            promotion::rollback(&host(), &registry, &report, &emulator)
        }
        Command::Doctor { profile, json } => {
            let report = examine(cli.intent.as_deref(), Look::EVERYTHING, profile.as_deref());
            let out = if json {
                doctor::json(&report)
            } else {
                doctor::text(&report)
            };
            // A closed stdout (`emukeep doctor | head`) still exits with the report's code.
            let _ = std::io::stdout().write_all(out.as_bytes());
            if report.is_ready() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Command::Pads {
            targets,
            fix,
            yes,
            force,
        } => pads(
            &examine(cli.intent.as_deref(), Look::SDL, None),
            &pads::Request {
                targets: &targets,
                fix,
                yes,
                force,
            },
        ),
        Command::Prune {
            targets,
            apply,
            force,
            json,
        } => prune::run(
            &examine(cli.intent.as_deref(), Look::NOTHING, None),
            &prune::Args {
                targets: &targets,
                apply,
                force,
                json,
            },
        ),
        Command::Apply {
            targets,
            dry_run,
            force,
            profile,
            json,
        } => apply(
            &examine(cli.intent.as_deref(), Look::NOTHING, profile.as_deref()),
            &ApplyArgs {
                targets: &targets,
                dry_run,
                force,
                profile: profile.as_deref(),
                json,
            },
        ),
    }
}

/// Which of the costly checks a command wants made.
#[derive(Clone, Copy)]
struct Look {
    sdl: bool,
    update: bool,
}

impl Look {
    const NOTHING: Self = Self {
        sdl: false,
        update: false,
    };
    const SDL: Self = Self {
        sdl: true,
        update: false,
    };
    const UPDATE: Self = Self {
        sdl: false,
        update: true,
    };
    const EVERYTHING: Self = Self {
        sdl: true,
        update: true,
    };
}

/// This machine, as the adapters and the SDL check read it.
fn host() -> Host {
    // Without HOME a `~` path expands to a relative one, which the files check refuses.
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    Host::from_env(&home, std::env::vars_os(), &display::sysfs())
}

/// The adapters of this machine.
fn registry() -> AdapterRegistry {
    AdapterRegistry::on(host())
}

/// Every check, on this machine. What costs something is looked into only when `look` says so:
/// SDL3 loads libraries and may start a Flatpak's sandbox, and the tools of a probe run programs
/// and ask GitHub. `profile` is
/// what `--profile` forced.
fn examine(intent_flag: Option<&Path>, look: Look, profile: Option<&str>) -> Report {
    examine_with(&registry(), intent_flag, look, profile)
}

/// [`examine`], reading the targets' installs through `registry`.
fn examine_with(
    registry: &AdapterRegistry,
    intent_flag: Option<&Path>,
    look: Look,
    profile: Option<&str>,
) -> Report {
    let env = |name: &str| std::env::var_os(name);
    let forced = display::forced(profile, &env);
    let host = host();
    let detection = display::detection(host.is_steam_deck());
    let matched = |intent: &intent::Intent| display::matched(intent, &detection, &forced);
    let sdl = |_: &str, adapter: &dyn emukeep_core::adapters::Adapter| {
        if look.sdl {
            sdl::this_machine(&host, adapter)
        } else {
            SdlFinding::NotChecked
        }
    };
    doctor::examine(&Machine {
        intent_flag,
        env: &env,
        adapters: registry,
        processes: &SystemProcesses::new(),
        automap: automap::finding(&registry.emudeck()),
        sdl: &sdl,
        display: &matched,
        update: &update::SystemTools { asked: look.update },
        import: &import::SystemTools,
    })
}

/// What `apply` was asked on the command line.
struct ApplyArgs<'a> {
    targets: &'a [String],
    dry_run: bool,
    force: bool,
    profile: Option<&'a str>,
    json: bool,
}

/// `apply`, once the intent loads: each target is gated on its own, so one with no install does
/// not stop the others.
fn apply(report: &Report, args: &ApplyArgs<'_>) -> ExitCode {
    let adapters = registry();
    let host = host();
    let processes = SystemProcesses::new();
    let gate = |name: &str| report.admission(name);
    let automap = automap::view(&adapters.emudeck());
    let env = |name: &str| std::env::var_os(name);
    let forced = display::forced(args.profile, &env);
    let detection = display::detection(host.is_steam_deck());
    let first_run = first_run::Runner::new(&host.home);
    let ran = gate::gated(
        report,
        Feature::Apply,
        Targets::Each,
        &mut std::io::stderr(),
        |intent| {
            // A name the intent lacks is refused before anything is written. With no profile and
            // none forced there is nothing to choose: nothing is written for the display.
            let matched = display::matched(intent, &detection, &forced)?;
            let request = Request {
                targets: args.targets,
                dry_run: args.dry_run,
                force: args.force,
                display: matched.as_ref(),
            };
            Ok::<_, String>(sdl::on_this_machine(&host, |resolver| {
                let composed = layouts::Composed {
                    host: &host,
                    resolver,
                    automap: &automap,
                    // With nothing matched, or a device too unknown to say, the Switch's
                    // controller type stays undocked, as before the display chose it.
                    docked: matched
                        .as_ref()
                        .is_some_and(|matched| matched.docked().unwrap_or(false)),
                };
                let machine = apply::Machine {
                    adapters: &adapters,
                    processes: &processes,
                    gate: &gate,
                    layouts: &composed,
                    first_run: &first_run,
                };
                apply::run(intent, &machine, &request)
            }))
        },
    );
    let result = match ran {
        Some(Ok(result)) => result,
        Some(Err(reason)) => {
            eprintln!("{reason}");
            return ExitCode::FAILURE;
        }
        None => return ExitCode::FAILURE,
    };
    let out = if args.json {
        apply::json(&result)
    } else {
        apply::text(&result)
    };
    let _ = std::io::stdout().write_all(out.as_bytes());
    if result.succeeded() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// `pads`, once the intent loads and the checks of its feature pass: each target is gated on its
/// own, so one whose SDL3 does not load does not stop the others.
fn pads(report: &Report, request: &pads::Request<'_>) -> ExitCode {
    let registry = registry();
    let host = host();
    let processes = SystemProcesses::new();
    let automap = automap::view(&registry.emudeck());
    let gate = |name: &str| pads::gate(report, name);
    let ran = gate::gated(
        report,
        Feature::Pads,
        Targets::Each,
        &mut std::io::stderr(),
        |intent| {
            sdl::on_this_machine(&host, |resolver| {
                pads::run(
                    intent.targets(),
                    &pads::Machine {
                        registry: &registry,
                        host: &host,
                        resolver,
                        processes: &processes,
                        automap: &automap,
                        gate: &gate,
                    },
                    request,
                )
            })
        },
    );
    let Some(result) = ran else {
        return ExitCode::FAILURE;
    };
    let _ = std::io::stdout().write_all(pads::text(&result).as_bytes());
    if result.succeeded() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
