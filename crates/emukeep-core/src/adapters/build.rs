//! A build on disk that `check-update` may probe: an AppImage, an unpacked folder (a tarball's, or
//! a native prefix's), or a Flatpak app folder, as `flatpak build-export` and `ostree checkout`
//! leave it. Which of the three a path is, and how it is started, is the same for every adapter;
//! only reading the version of each is the adapter's, as it reads an install's.

use std::fs;
use std::path::{Path, PathBuf};

use super::adapter::{AdapterError, InstallKind};
use super::version::Version;

/// How a build is started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildRun {
    /// A program of its own: an AppImage, or the executable of an unpacked folder.
    Program(PathBuf),
    /// A Flatpak app folder, which `flatpak run --app-path=<app_path> <app_id>` runs: `app_path` is
    /// its `files` folder, which the sandbox mounts on `/app`, and `command` what its metadata
    /// says the app runs (`dolphin-emu-wrapper`), which a probe runs itself behind `env`.
    Flatpak {
        app_id: String,
        app_path: PathBuf,
        command: String,
        /// The runtime its metadata names (`org.kde.Platform/x86_64/6.11`), which a probe runs
        /// the app on when it is not the installed app's.
        runtime: Option<String>,
    },
}

/// A build at a path, as its adapter reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Build {
    pub kind: InstallKind,
    /// `None` when the build's version cannot be read: neither the downgrade guard nor the
    /// build's version tables can be applied then.
    pub version: Option<Version>,
    pub run: BuildRun,
}

/// What a path is, before its version is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Shape {
    AppImage(PathBuf),
    /// An unpacked folder: its executable, and the folder the executable is installed under
    /// (`bin` is not part of it).
    Folder {
        executable: PathBuf,
        prefix: PathBuf,
    },
    /// A Flatpak app folder: its `files` (the app's `/app`), and the app id and the command its
    /// `metadata` names.
    Flatpak {
        files: PathBuf,
        app_id: String,
        command: String,
        runtime: Option<String>,
    },
}

/// What the build at `path` is: an executable file is an AppImage, a folder with a `metadata` file
/// and `files` is a Flatpak app of one of `app_ids`, and any other folder holds one of `binaries`,
/// in itself, in its `bin` or in `usr/bin`.
pub(super) fn shape(
    path: &Path,
    binaries: &[&str],
    app_ids: &[&str],
) -> Result<Shape, AdapterError> {
    let refuse = |message: String| AdapterError::Io {
        path: path.to_owned(),
        message,
    };
    let meta = fs::metadata(path).map_err(|err| refuse(err.to_string()))?;
    if meta.is_file() {
        return if is_executable(&meta) {
            Ok(Shape::AppImage(path.to_owned()))
        } else {
            Err(refuse(
                "is a file that is not executable: an AppImage must be (unpack an archive and give its folder)"
                    .to_owned(),
            ))
        };
    }
    if path.join("files").is_dir() && path.join("metadata").is_file() {
        let metadata = fs::read_to_string(path.join("metadata"))
            .map_err(|err| refuse(format!("its metadata cannot be read: {err}")))?;
        let app_id = application(&metadata, "name")
            .ok_or_else(|| refuse("its metadata names no application".to_owned()))?;
        let command = application(&metadata, "command")
            .ok_or_else(|| refuse("its metadata names no command".to_owned()))?;
        if !app_ids.contains(&app_id.as_str()) {
            return Err(refuse(format!(
                "is the Flatpak app {app_id}, not {}",
                app_ids.join(" or ")
            )));
        }
        return Ok(Shape::Flatpak {
            files: path.join("files"),
            app_id,
            command,
            runtime: application(&metadata, "runtime"),
        });
    }
    for prefix in [path.to_owned(), path.join("usr")] {
        for folder in [prefix.clone(), prefix.join("bin")] {
            if let Some(executable) = binaries
                .iter()
                .map(|name| folder.join(name))
                .find(|candidate| candidate.is_file())
            {
                return Ok(Shape::Folder { executable, prefix });
            }
        }
    }
    Err(refuse(format!(
        "is no build: expected an AppImage, a Flatpak app folder, or a folder holding {}",
        binaries.join(" or ")
    )))
}

/// The value of `key` in the `[Application]` group of a Flatpak's `metadata` file: its `name`, the
/// app id, or its `command`.
pub(super) fn application(metadata: &str, key: &str) -> Option<String> {
    let mut in_application = false;
    for line in metadata.lines().map(str::trim) {
        if let Some(group) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            in_application = group == "Application";
        } else if in_application
            && let Some((name, value)) = line.split_once('=')
            && name.trim() == key
            && !value.trim().is_empty()
        {
            return Some(value.trim().to_owned());
        }
    }
    None
}

fn is_executable(meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    meta.permissions().mode() & 0o111 != 0
}

impl Shape {
    pub(super) fn kind(&self, folder: InstallKind) -> InstallKind {
        match self {
            Self::AppImage(_) => InstallKind::AppImage,
            Self::Folder { .. } => folder,
            Self::Flatpak { .. } => InstallKind::Flatpak,
        }
    }

    pub(super) fn run(&self) -> BuildRun {
        match self {
            Self::AppImage(image) => BuildRun::Program(image.clone()),
            Self::Folder { executable, .. } => BuildRun::Program(executable.clone()),
            Self::Flatpak {
                files,
                app_id,
                command,
                runtime,
            } => BuildRun::Flatpak {
                app_id: app_id.clone(),
                app_path: files.clone(),
                command: command.clone(),
                runtime: runtime.clone(),
            },
        }
    }

    /// The build, with the version `read` finds in this shape.
    pub(super) fn build(
        &self,
        folder: InstallKind,
        read: impl FnOnce(&Self) -> Option<Version>,
    ) -> Build {
        Build {
            kind: self.kind(folder),
            version: read(self),
            run: self.run(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_metadata_file_names_the_application_and_its_command_of_its_application_group_only() {
        let metadata = "[Runtime]\nname=org.kde.Platform\ncommand=sh\n[Application]\nname=dev.eden_emu.eden\nruntime=org.kde.Platform/x86_64/6.9\ncommand=eden-launcher\n";

        assert_eq!(
            application(metadata, "name").as_deref(),
            Some("dev.eden_emu.eden")
        );
        assert_eq!(
            application(metadata, "command").as_deref(),
            Some("eden-launcher")
        );
        assert_eq!(
            application("[Runtime]\nname=org.kde.Platform\n", "name"),
            None
        );
    }
}
