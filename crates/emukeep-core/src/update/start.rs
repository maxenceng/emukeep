//! How a probed build is started: its own command, the recipe's arguments, and a home and XDG
//! folders that are the scratch's, with a Flatpak's sandbox asked, before the emulator starts,
//! whether the redirect holds.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::check::Request;
use super::ports::{Display, Launch};
use super::run::Ports;
use super::scratch::Layout;
use crate::adapters::{
    Build, BuildRun, Install, InstallKind, ProbeRecipe, StartCommand, StartMode,
};

/// The environment variables a probe redirects into the scratch.
const REDIRECTED: [&str; 4] = [
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_CACHE_HOME",
    "XDG_STATE_HOME",
];

/// The user's folders a scratch config may name: where the build keeps its config, data, cache
/// and state.
pub(super) fn roots(
    install: &Install,
    home: &Path,
    env: &dyn Fn(&str) -> Option<OsString>,
) -> Vec<(&'static str, PathBuf)> {
    if let (InstallKind::Flatpak, Some(StartCommand::Flatpak { app_id, .. })) =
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

/// What the build is started with: its own command, the recipe's arguments and a home and XDG
/// folders that are the scratch's.
///
/// A program is given an XDG folder only where the user has one set: one the user has not set is
/// removed, so the build works out its folders under the scratch's home as the install does under
/// the user's. DuckStation's data root is `$XDG_CONFIG_HOME/duckstation` when it is set and
/// `~/.local/share/duckstation` when not, so setting it moves the config away from the copy. A
/// Flatpak is given all of them, as Flatpak itself sets them.
pub(super) fn launch_for(
    build: &Build,
    recipe: &ProbeRecipe,
    runtime: Option<&str>,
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
            ..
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
            if let Some(branch) = runtime {
                args.insert(2, format!("--runtime-version={branch}"));
            }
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
pub(super) fn prove_redirect(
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
