//! A probe, from the request to the report: choose the install to compare with, read the build,
//! stage the intent in a scratch copy, run the build on it, and judge each entry against what it
//! saved. Nothing here reaches the user's own files except to read them and to put them back.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::candidate::Candidate;
use super::judge::{Facts, ReadBack, judge};
use super::ports::{Display, Launch};
use super::report::{Added, Builds, Judged, Report};
use super::run::{Ports, execute};
use super::scratch::{Layout, Prepared, Snapshot, prepare};
use crate::adapters::codec::Codec;
use crate::adapters::version::Version;
use crate::adapters::{
    Adapter, Build, BuildRun, Install, InstallKind, ProbeRecipe, StartCommand, StartMode,
    WriteMoment, stage_for_probe,
};
use crate::intent::{Intent, NativeEntry, NativeKey, Value};

/// The environment variables a probe redirects into the scratch.
const REDIRECTED: [&str; 4] = [
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_CACHE_HOME",
    "XDG_STATE_HOME",
];

/// What the probe is asked.
pub struct Request<'a> {
    /// The emulator, as the intent names it.
    pub target: &'a str,
    /// The build to probe.
    pub candidate: &'a Candidate,
    pub timeout: Duration,
    /// The user's home and environment.
    pub home: &'a Path,
    pub env: &'a dyn Fn(&str) -> Option<OsString>,
    /// Where scratch folders are made, for a build that is not a Flatpak's: `~/.cache/emukeep/scratch`.
    pub scratch: &'a Path,
    /// The oldest Flatpak a probe may run, as the machine says it: `Err` with why, when it is too
    /// old or absent.
    pub flatpak: &'a dyn Fn() -> Result<(), String>,
}

/// Probes `request.candidate` against the intent's native entries for the target.
pub fn check(
    intent: &Intent,
    adapter: &dyn Adapter,
    request: &Request<'_>,
    ports: &Ports<'_>,
) -> Report {
    let target = request.target;
    let build = match adapter.read_build(&request.candidate.path) {
        Ok(build) => build,
        Err(err) => return Report::refused(target, format!("not a build of {target}: {err}")),
    };
    let install = match choose(adapter, &build) {
        Ok(install) => install,
        Err(why) => return Report::refused(target, why),
    };
    let recipe = match adapter.probe_recipe(&install) {
        Ok(recipe) => recipe,
        Err(unsupported) => {
            return Report::refused(target, format!("{target} cannot be probed: {unsupported}"));
        }
    };
    if matches!(build.run, BuildRun::Flatpak { .. })
        && let Err(why) = (request.flatpak)()
    {
        return Report::refused(target, why);
    }
    let scheme = adapter.version_scheme();
    let mut build = build;
    if build.version.is_none() {
        build.version = request
            .candidate
            .tag
            .as_deref()
            .zip(scheme)
            .and_then(|(tag, scheme)| scheme.parse(tag));
    }
    let text = |version: Option<&Version>| match (version, scheme) {
        (Some(version), Some(scheme)) => scheme.format(version),
        _ => "unknown".to_owned(),
    };
    let builds = Builds {
        installed: install.version.as_ref().map(|v| text(Some(v))),
        candidate: build.version.as_ref().map(|v| text(Some(v))),
        source: request.candidate.source.clone(),
    };
    if let (Some(installed), Some(candidate)) = (&install.version, &build.version)
        && candidate < installed
    {
        return Report::refused(
            target,
            format!(
                "the build is {}, older than the installed {}: a downgrade is not probed",
                text(Some(candidate)),
                text(Some(installed))
            ),
        )
        .about(builds);
    }
    let Some(candidate_version) = build.version.clone() else {
        return Report::inconclusive(target, "the build's version cannot be read").about(builds);
    };
    let entries: Vec<&NativeEntry> = intent.entries_of(target);
    // Intact, not refused: with no entry to judge, the update loses nothing of the intent, and a
    // timer reading 0 as go is right. Recorded in ADR 0001.
    if entries.is_empty() {
        return Report::judged(target, builds, Vec::new()).noting(
            "the intent has no native entries for this emulator: there is nothing an update could \
             lose, so no build was started",
        );
    }
    let mut notes = Vec::new();
    if intent.entries().iter().any(|entry| {
        entry.target == target && matches!(entry.scope, crate::intent::Scope::Profile(_))
    }) {
        notes.push(
            "entries scoped to a display profile are machine-specific and not probed".to_owned(),
        );
    }
    let staged = match stage_for_probe(adapter, &install, &entries) {
        Ok(staged) => staged,
        Err(why) => {
            return Report::inconclusive(target, format!("the intent could not be staged: {why}"))
                .about(builds);
        }
    };
    notes.extend(staged.warnings.clone());
    let report = probe(
        adapter,
        &install,
        &build,
        &recipe,
        staged,
        &Facts {
            tables: adapter.version_tables(),
            installed: install.version.as_ref(),
            candidate: &candidate_version,
        },
        request,
        ports,
    );
    match report {
        Ok(mut done) => {
            done.target = target.to_owned();
            done.builds = builds;
            done.notes.splice(0..0, notes);
            done
        }
        Err(why) => {
            let mut report = Report::inconclusive(target, why).about(builds);
            report.notes = notes;
            report
        }
    }
}

/// The install the build is compared with: one of its own kind, or the only one.
fn choose(adapter: &dyn Adapter, build: &Build) -> Result<Install, String> {
    let installs = adapter.installs();
    let name = adapter.target();
    let same: Vec<&Install> = installs
        .iter()
        .filter(|install| install.kind == build.kind)
        .collect();
    let pool: Vec<&Install> = if same.is_empty() {
        installs.iter().collect()
    } else {
        same
    };
    match pool.as_slice() {
        [] => Err(format!(
            "{name} has no install here to compare the build with"
        )),
        [only] => Ok((*only).clone()),
        [first, rest @ ..] if rest.iter().all(|other| other.files == first.files) => {
            Ok((*first).clone())
        }
        _ => Err(format!(
            "{name} has several installs with different configs: the probe cannot tell which to compare with"
        )),
    }
}

struct Saved(BTreeMap<(String, Option<String>), Box<dyn Codec>>);

impl ReadBack for Saved {
    fn get(
        &self,
        file: &str,
        game: Option<&str>,
        key: &NativeKey,
    ) -> Result<Option<Value>, String> {
        Ok(self.saved(file, game, key)?.0)
    }

    fn at_default(&self, file: &str, game: Option<&str>, key: &NativeKey) -> Result<bool, String> {
        Ok(self.saved(file, game, key)?.1)
    }
}

impl Saved {
    fn saved(
        &self,
        file: &str,
        game: Option<&str>,
        key: &NativeKey,
    ) -> Result<(Option<Value>, bool), String> {
        let codec = self
            .0
            .get(&(file.to_owned(), game.map(str::to_owned)))
            .ok_or_else(|| format!("{file} was not read back"))?;
        codec.get_saved(key).map_err(|err| err.to_string())
    }
}

/// The user's folders a scratch config may name: where the build keeps its config, data, cache
/// and state.
fn roots(
    install: &Install,
    home: &Path,
    env: &dyn Fn(&str) -> Option<OsString>,
) -> Vec<(&'static str, PathBuf)> {
    if let (InstallKind::Flatpak, Some(StartCommand::Flatpak { app_id })) =
        (install.kind, &install.start)
    {
        let own = home.join(".var/app").join(app_id);
        return vec![
            ("XDG_CONFIG_HOME", own.join("config")),
            ("XDG_DATA_HOME", own.join("data")),
            ("XDG_CACHE_HOME", own.join("cache")),
            ("XDG_STATE_HOME", own.join(".local/state")),
        ];
    }
    let of = |name: &str, default: &str| {
        env(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .unwrap_or_else(|| home.join(default))
    };
    vec![
        ("XDG_CONFIG_HOME", of("XDG_CONFIG_HOME", ".config")),
        ("XDG_DATA_HOME", of("XDG_DATA_HOME", ".local/share")),
        ("XDG_CACHE_HOME", of("XDG_CACHE_HOME", ".cache")),
        ("XDG_STATE_HOME", of("XDG_STATE_HOME", ".local/state")),
    ]
}

#[allow(clippy::too_many_arguments)]
fn probe(
    adapter: &dyn Adapter,
    install: &Install,
    build: &Build,
    recipe: &ProbeRecipe,
    staged: crate::adapters::StagedProbe,
    facts: &Facts<'_>,
    request: &Request<'_>,
    ports: &Ports<'_>,
) -> Result<Report, String> {
    let target = request.target;
    let home = request.home;
    let roots = roots(install, home, request.env);
    let flatpak = match &build.run {
        BuildRun::Flatpak { app_id, .. } => Some(app_id.clone()),
        BuildRun::Program(_) => None,
    };
    let scratch_root = match &flatpak {
        Some(id) => home.join(".var/app").join(id).join("emukeep-scratch"),
        None => request.scratch.to_owned(),
    };
    let dir = scratch_root.join(format!("{target}-{}", std::process::id()));
    // A scratch left by an earlier probe of this pid is not handed to the build.
    match fs::remove_dir_all(&dir) {
        Ok(()) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => {
            return Err(format!(
                "the old scratch {} cannot be removed: {err}",
                dir.display()
            ));
        }
    }
    let all_roots: Vec<PathBuf> = roots.iter().map(|(_, path)| path.clone()).collect();
    let layout = Layout::new(&dir, home, &all_roots);

    // The user's files, as they are before anything runs.
    let mut guarded: Vec<PathBuf> = install.files.values().cloned().collect();
    guarded.extend(staged.files.iter().map(|file| file.open.path.clone()));
    guarded.extend(recipe.link.iter().map(|link| link.from.clone()));
    let snapshot = Snapshot::take(&guarded)?;

    let result = run_in(
        adapter, install, build, recipe, staged, facts, request, ports, &layout, &roots,
    );
    let left = fs::remove_dir_all(&dir)
        .err()
        .map(|err| format!("the scratch {} was left behind: {err}", dir.display()));
    // The folder of scratches goes with its last one, so a probe leaves nothing in an app's folder;
    // another probe's scratch still in it keeps it.
    let _ = fs::remove_dir(&scratch_root);
    let restored = snapshot.restore();
    let result = match (result, left) {
        (Ok(mut report), Some(left)) => {
            report.notes.push(left);
            Ok(report)
        }
        (Err(why), Some(left)) => Err(format!("{why}; {left}")),
        (result, None) => result,
    };
    match (result, restored) {
        (_, Err(why)) => Err(format!("the build changed your real files and they {why}")),
        (_, Ok(changed)) if !changed.is_empty() => Err(format!(
            "the build wrote to your real config ({}) and it was restored: the scratch did not hold",
            changed
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )),
        (result, Ok(_)) => result,
    }
}

#[allow(clippy::too_many_arguments)]
fn run_in(
    adapter: &dyn Adapter,
    install: &Install,
    build: &Build,
    recipe: &ProbeRecipe,
    staged: crate::adapters::StagedProbe,
    facts: &Facts<'_>,
    request: &Request<'_>,
    ports: &Ports<'_>,
    layout: &Layout,
    roots: &[(&'static str, PathBuf)],
) -> Result<Report, String> {
    let target = request.target;
    let prepared = prepare(adapter, install, recipe, staged, layout)?;
    let launch = launch_for(build, recipe, layout, roots, request);
    if launch.flatpak_app.is_some() {
        prove_redirect(&launch, layout, roots, ports)?;
    }
    let ran = execute(&launch, recipe, &prepared.watched, ports, request.timeout)?;
    // A build that writes only when it migrates and wrote nothing found nothing to migrate: the
    // config it was given stands, and each entry is judged against it.
    let nothing_to_migrate = !ran.wrote && recipe.writes == WriteMoment::AtStartWhenMigrating;
    if !ran.wrote && !nothing_to_migrate {
        return Err("the build ran and closed but wrote no config in the scratch".to_owned());
    }
    let mut report = judge_all(target, &prepared, facts, layout)?;
    if nothing_to_migrate {
        report
            .notes
            .push("the build found nothing to migrate and wrote no config: it was closed, and each entry is kept as the build was given it".to_owned());
    } else {
        report.notes.extend(prepared.unsaved());
    }
    Ok(report)
}

/// What the build is started with: its own command, the recipe's arguments and a home and XDG
/// folders that are the scratch's.
///
/// A program is given an XDG folder only where the user has one set: one the user has not set is
/// removed, so the build works out its folders under the scratch's home as the install does under
/// the user's. DuckStation's data root is `$XDG_CONFIG_HOME/duckstation` when it is set and
/// `~/.local/share/duckstation` when not, so setting it moves the config away from the copy. A
/// Flatpak is given all of them, as Flatpak itself sets them.
fn launch_for(
    build: &Build,
    recipe: &ProbeRecipe,
    layout: &Layout,
    roots: &[(&'static str, PathBuf)],
    request: &Request<'_>,
) -> Launch {
    let home = request.home;
    let flatpak = matches!(build.run, BuildRun::Flatpak { .. });
    let mut unset = vec!["DBUS_SESSION_BUS_ADDRESS".to_owned()];
    let mut env: Vec<(String, String)> = Vec::new();
    for (name, path) in roots {
        let set = (request.env)(name).is_some_and(|value| Path::new(&value).is_absolute());
        if flatpak || set {
            env.push(((*name).to_owned(), layout.of(path).display().to_string()));
        } else {
            unset.push((*name).to_owned());
        }
    }
    env.extend(recipe.env.iter().cloned());
    let nested = recipe.start == StartMode::NestedDisplay;
    if nested {
        env.push(("QT_QPA_PLATFORM".to_owned(), "xcb".to_owned()));
    }
    let display = if nested {
        Display::Nested
    } else {
        Display::None
    };
    match &build.run {
        BuildRun::Program(program) => {
            env.push(("HOME".to_owned(), layout.home().display().to_string()));
            Launch {
                program: program.clone(),
                args: recipe.args.clone(),
                env,
                unset,
                dir: layout.home(),
                display,
                flatpak_app: None,
            }
        }
        BuildRun::Flatpak {
            app_id,
            app_path,
            command,
        } => {
            unset.push("XDG_RUNTIME_DIR_OVERRIDE".to_owned());
            // Flatpak sets the XDG folders after it applies `--env`, so `--env=XDG_CONFIG_HOME=`
            // is lost; `env` inside the sandbox sets them before the app's own command runs.
            let mut args = vec![
                "run".to_owned(),
                format!("--app-path={}", app_path.display()),
                "--nofilesystem=host".to_owned(),
                "--nofilesystem=home".to_owned(),
                "--command=env".to_owned(),
                app_id.clone(),
            ];
            args.extend(env.iter().map(|(name, value)| format!("{name}={value}")));
            args.push(command.clone());
            args.extend(recipe.args.iter().cloned());
            Launch {
                program: PathBuf::from("flatpak"),
                args,
                env: Vec::new(),
                unset: Vec::new(),
                dir: home.to_owned(),
                display,
                flatpak_app: Some(app_id.clone()),
            }
        }
    }
}

/// Starts nothing of the emulator's: asks the sandbox what it sees, and refuses to go on when a
/// redirected folder is not the scratch's. A build that ignored the redirect would write the
/// user's real config.
fn prove_redirect(
    launch: &Launch,
    layout: &Layout,
    roots: &[(&'static str, PathBuf)],
    ports: &Ports<'_>,
) -> Result<(), String> {
    let seen = ports.launcher.sandbox_env(launch, &REDIRECTED)?;
    for ((name, real), value) in roots.iter().zip(seen) {
        let want = layout.of(real);
        if value.as_deref() != want.to_str() {
            return Err(format!(
                "the sandbox does not redirect {name} into the scratch (it sees {}), so the build was not started",
                value.as_deref().unwrap_or("nothing")
            ));
        }
    }
    Ok(())
}

fn judge_all(
    target: &str,
    prepared: &Prepared,
    facts: &Facts<'_>,
    layout: &Layout,
) -> Result<Report, String> {
    let _ = (target, layout);
    let mut saved = BTreeMap::new();
    let mut added = Vec::new();
    for copy in &prepared.copies {
        let text = fs::read_to_string(&copy.scratch).map_err(|err| {
            format!(
                "the config the build saved ({}) cannot be read back: {err}",
                copy.scratch.display()
            )
        })?;
        let after = copy
            .given
            .reopen(&text)
            .map_err(|err| format!("{} cannot be read back: {err}", copy.file))?;
        if copy.game.is_none() {
            let had = copy.given.keys();
            added.extend(
                after
                    .keys()
                    .into_iter()
                    .filter(|key| !had.contains(key))
                    .map(|mut key| {
                        key.file.clone_from(&copy.file);
                        Added {
                            file: copy.file.clone(),
                            key,
                        }
                    }),
            );
        }
        saved.insert((copy.file.clone(), copy.game.clone()), after);
    }
    let saved = Saved(saved);
    let mut judged = Vec::new();
    for probed in &prepared.entries {
        let copy = prepared
            .copies
            .iter()
            .find(|copy| copy.file == probed.file && copy.game == probed.game)
            .ok_or_else(|| format!("{} was not staged", probed.file))?;
        let held = copy
            .given
            .get(&probed.written_key)
            .map_err(|err| err.to_string())?;
        let class = judge(probed, held.as_ref(), facts, &saved)?;
        judged.push(Judged {
            entry: probed.entry.clone(),
            game: probed.game.clone(),
            class,
        });
    }
    let mut report = Report::judged(target, Builds::default(), judged);
    report.added = added;
    report.notes.extend(prepared.masked.iter().cloned());
    Ok(report)
}
