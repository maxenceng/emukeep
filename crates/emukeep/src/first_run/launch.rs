//! What a first run starts: the install's own command and the recipe's arguments, on the user's
//! real home, with no XDG or HOME redirect.

use std::path::{Path, PathBuf};

use emukeep_core::adapters::{ProbeRecipe, StartCommand, StartMode};
use emukeep_core::update::{Display, Launch};

/// A Wayland socket that does not exist. With the variable only unset, libwayland tries `wayland-0`,
/// which is the session's own on most desktops.
const NO_WAYLAND: &str = "WAYLAND_DISPLAY=emukeep-no-wayland";

pub fn of(command: &StartCommand, recipe: &ProbeRecipe, home: &Path) -> Launch {
    let nested = recipe.start == StartMode::NestedDisplay;
    let mut env = recipe.env.clone();
    // No window may reach the user's desktop, so the child is told of no Wayland session and
    // the toolkits are kept to the nested display's X server.
    let mut unset = Vec::new();
    if nested {
        env.push(("QT_QPA_PLATFORM".to_owned(), "xcb".to_owned()));
        env.push(("GDK_BACKEND".to_owned(), "x11".to_owned()));
        unset.push("WAYLAND_DISPLAY".to_owned());
    }
    let display = if nested {
        Display::Nested
    } else {
        Display::None
    };
    match command {
        StartCommand::Program { program, args } => {
            // As a probe does: nothing it shows or asks goes out over the session's bus.
            unset.push("DBUS_SESSION_BUS_ADDRESS".to_owned());
            let own = args.iter().chain(&recipe.args).cloned();
            // Given by `env` inside the nested display: gamescope crashes when it is given it.
            let (program, args) = if nested {
                let shown = program.display().to_string();
                (
                    PathBuf::from("/usr/bin/env"),
                    [NO_WAYLAND.to_owned(), shown]
                        .into_iter()
                        .chain(own)
                        .collect(),
                )
            } else {
                (program.clone(), own.collect())
            };
            Launch {
                program,
                args,
                env,
                unset,
                dir: home.to_owned(),
                display,
                flatpak_app: None,
            }
        }
        StartCommand::Flatpak { app_id, .. } => {
            let mut args = vec!["run".to_owned()];
            // A sandbox finds the Wayland socket even with the variable unset.
            if nested {
                args.push("--nosocket=wayland".to_owned());
                args.push("--socket=x11".to_owned());
            }
            args.extend(
                env.iter()
                    .map(|(name, value)| format!("--env={name}={value}")),
            );
            args.push(app_id.clone());
            args.extend(recipe.args.iter().cloned());
            Launch {
                program: PathBuf::from("flatpak"),
                args,
                env: Vec::new(),
                unset,
                dir: home.to_owned(),
                display,
                flatpak_app: Some(app_id.clone()),
            }
        }
    }
}
