//! In-sandbox enumeration: asking a Flatpak's own sandbox which pads its libSDL3 lists.
//!
//! A Flatpak's bundled libSDL3 is built for its runtime and may not load on the host. emukeep then
//! runs itself inside the sandbox, `flatpak run --command=<emukeep>` in place of the emulator, with
//! its own binary exposed read-only, in a mode (`sdl-enumerate`) that loads the sandbox's copy,
//! lists the pads and prints them as JSON, which is read back. The emulator is never started.

use std::path::PathBuf;

use super::wire;
use super::{ConnectedPad, EnumerateError, Library, PadEnumerator, Setup};

mod system;

pub use system::SystemRunner;

/// The command that holds the in-sandbox mode.
pub const MODE: &str = "sdl-enumerate";

/// Where a Flatpak runtime keeps libSDL3, after the app's own copies.
const RUNTIME_LIBRARIES: [&str; 3] = [
    "/usr/lib/x86_64-linux-gnu/libSDL3.so.0",
    "/usr/lib/libSDL3.so.0",
    "/usr/lib64/libSDL3.so.0",
];

/// What a command printed and how it ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

/// What runs a command, so no test starts `flatpak`.
pub trait Runner {
    /// Runs `program` with `args` to the end and returns what it printed, or why it did not run.
    fn run(&self, program: &str, args: &[String]) -> Result<Output, String>;
}

/// Enumerates a [`Library::Sandbox`] by running emukeep inside the Flatpak.
pub struct FlatpakEnumerator<R> {
    runner: R,
    /// This binary, as the host sees it; the sandbox sees it at the same path.
    emukeep: PathBuf,
}

impl<R: Runner> FlatpakEnumerator<R> {
    pub fn new(runner: R, emukeep: PathBuf) -> Self {
        Self { runner, emukeep }
    }
}

impl FlatpakEnumerator<SystemRunner> {
    /// The enumerator that runs `flatpak` and this binary.
    pub fn system() -> Result<Self, std::io::Error> {
        Ok(Self::new(SystemRunner::flatpak(), std::env::current_exe()?))
    }

    /// The same, giving up on a sandbox that has not printed the pads within `timeout`.
    pub fn system_within(timeout: std::time::Duration) -> Result<Self, std::io::Error> {
        Ok(Self::new(
            SystemRunner::with_timeout(timeout),
            std::env::current_exe()?,
        ))
    }
}

impl<R: Runner> PadEnumerator for FlatpakEnumerator<R> {
    fn enumerate(
        &self,
        library: &Library,
        setup: &Setup,
    ) -> Result<Vec<ConnectedPad>, EnumerateError> {
        let Library::Sandbox { app_id, libraries } = library else {
            return Err(EnumerateError::new(
                "only a copy of libSDL3 in a Flatpak's sandbox is enumerated there",
            ));
        };
        let exe = self.emukeep.to_str().filter(|exe| !exe.contains(':')).ok_or_else(|| {
            EnumerateError::new(format!(
                "emukeep at {} cannot be exposed to a sandbox: its path is not text or holds a ':'",
                self.emukeep.display()
            ))
        })?;
        let mut args = vec![
            "run".to_owned(),
            format!("--command={exe}"),
            format!("--filesystem={exe}:ro"),
        ];
        args.extend(setup.env().iter().map(|(n, v)| format!("--env={n}={v}")));
        args.extend([app_id.clone(), MODE.to_owned()]);
        args.extend(
            sandbox_candidates(libraries)
                .iter()
                .map(|p| format!("--library={}", p.display())),
        );
        args.extend(setup.hints().iter().map(|(n, v)| format!("--hint={n}={v}")));
        args.extend(setup.env().iter().map(|(n, v)| format!("--env={n}={v}")));

        let output = self
            .runner
            .run("flatpak", &args)
            .map_err(|why| EnumerateError::new(format!("flatpak could not be run: {why}")))?;
        if !output.success {
            let said = output.stderr.lines().next().unwrap_or("it printed nothing");
            return Err(EnumerateError::new(format!(
                "flatpak run in {app_id}'s sandbox failed: {said}"
            )));
        }
        wire::read_output(&output.stdout)
            .map(|(_, pads)| pads)
            .map_err(|why| {
                EnumerateError::new(format!(
                    "what {app_id}'s sandbox printed could not be read: {why}"
                ))
            })
    }
}

/// The libraries the mode is asked to try: the app's own, then the runtime's.
fn sandbox_candidates(app: &[PathBuf]) -> Vec<PathBuf> {
    app.iter()
        .cloned()
        .chain(RUNTIME_LIBRARIES.map(PathBuf::from))
        .collect()
}

/// The in-sandbox mode: the first of `libraries` that `enumerator` can use, printed as the JSON
/// [`FlatpakEnumerator`] reads back. Fails naming every library when none loads.
pub fn serve(
    enumerator: &dyn PadEnumerator,
    libraries: &[PathBuf],
    setup: &Setup,
) -> Result<String, EnumerateError> {
    let mut failed = Vec::new();
    for path in libraries {
        match enumerator.enumerate(&Library::File(path.clone()), setup) {
            Ok(pads) => return Ok(wire::output(&path.display().to_string(), &pads)),
            Err(err) => failed.push(format!("{}: {err}", path.display())),
        }
    }
    Err(EnumerateError::new(format!(
        "no libSDL3 loads here; tried {}",
        failed.join("; ")
    )))
}

#[cfg(test)]
mod tests;
