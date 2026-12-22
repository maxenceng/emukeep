//! SDL3 itself: loads a copy of libSDL3 and lists the pads it sees.
//!
//! This is the one place emukeep calls into C, so the one place allowed `unsafe`
//! (`#[allow(unsafe_code)]` on [`ffi`] alone; the rest of the crate denies it). Nothing is linked:
//! the library is opened at run time, because the copy that matters is the one an emulator ships.

use super::{ConnectedPad, EnumerateError, Library, PadEnumerator, Setup};

#[allow(unsafe_code)]
mod ffi;

/// The [`PadEnumerator`] that loads a [`Library::File`] into this process.
#[derive(Debug, Clone, Copy, Default)]
pub struct Sdl3;

impl PadEnumerator for Sdl3 {
    fn enumerate(
        &self,
        library: &Library,
        setup: &Setup,
    ) -> Result<Vec<ConnectedPad>, EnumerateError> {
        match library {
            Library::File(path) => ffi::enumerate(path, setup),
            Library::Sandbox { app_id, .. } => Err(EnumerateError::new(format!(
                "the copy in {app_id}'s sandbox cannot be loaded on the host"
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn a_file_that_is_not_there_is_a_failure_naming_it_and_not_a_crash() {
        let path = PathBuf::from("/nonexistent/emukeep-test/libSDL3.so");

        let err = Sdl3
            .enumerate(&Library::File(path.clone()), &Setup::default())
            .expect_err("it does not load");

        assert!(err.message.contains(&path.display().to_string()), "{err}");
    }

    #[test]
    fn a_file_that_is_not_a_library_is_a_failure_and_not_a_crash() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("libSDL3.so");
        std::fs::write(&path, "not an ELF file").expect("write a file");

        let err = Sdl3
            .enumerate(&Library::File(path), &Setup::default())
            .expect_err("it does not load");

        assert!(err.message.contains("libSDL3.so"), "{err}");
    }

    #[test]
    fn a_library_that_is_loadable_but_is_not_sdl3_is_refused_naming_the_missing_function() {
        // libc loads everywhere and has no `SDL_Init`.
        let libc = ["libc.so.6", "libc.dylib"]
            .into_iter()
            .map(PathBuf::from)
            .find(|name| {
                Sdl3.enumerate(&Library::File(name.clone()), &Setup::default())
                    .is_err_and(|err| err.message.contains("SDL_"))
            });

        assert!(libc.is_some(), "a loadable library that is not SDL3");
    }

    #[test]
    fn a_copy_in_a_sandbox_is_not_loaded_here() {
        let library = Library::Sandbox {
            app_id: "org.example.App".to_owned(),
            libraries: Vec::new(),
        };

        let err = Sdl3
            .enumerate(&library, &Setup::default())
            .expect_err("refused");

        assert!(err.message.contains("org.example.App"), "{err}");
    }
}
