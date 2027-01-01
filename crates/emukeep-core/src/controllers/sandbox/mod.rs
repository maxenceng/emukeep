use std::path::PathBuf;

use super::wire;
use super::{ConnectedPad, EnumerateError, Library, PadEnumerator, Setup};

mod system;

pub use system::SystemRunner;

pub const MODE: &str = "sdl-enumerate";

const RUNTIME_LIBRARIES: [&str; 3] = [
    "/usr/lib/x86_64-linux-gnu/libSDL3.so.0",
    "/usr/lib/libSDL3.so.0",
    "/usr/lib64/libSDL3.so.0",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

pub trait Runner {
    fn run(&self, program: &str, args: &[String]) -> Result<Output, String>;
}

pub struct FlatpakEnumerator<R> {
    runner: R,
    emukeep: PathBuf,
}

impl<R: Runner> FlatpakEnumerator<R> {
    pub fn new(runner: R, emukeep: PathBuf) -> Self {
        Self { runner, emukeep }
    }
}

impl FlatpakEnumerator<SystemRunner> {
    pub fn system() -> Result<Self, std::io::Error> {
        Ok(Self::new(SystemRunner::flatpak(), std::env::current_exe()?))
    }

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

fn sandbox_candidates(app: &[PathBuf]) -> Vec<PathBuf> {
    app.iter()
        .cloned()
        .chain(RUNTIME_LIBRARIES.map(PathBuf::from))
        .collect()
}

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
