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

    /// The path of the libc this process has loaded, as `/proc/self/maps` lists it.
    fn loaded_libc() -> Option<PathBuf> {
        let maps = std::fs::read_to_string("/proc/self/maps").ok()?;
        maps.lines()
            .filter_map(|line| line.split_whitespace().nth(5))
            .find(|path| path.contains("/libc.so"))
            .map(PathBuf::from)
    }

    #[test]
    fn a_library_that_is_loadable_but_is_not_sdl3_is_refused_naming_the_missing_function() {
        // libc loads everywhere and has no `SDL_Init`.
        let libc = loaded_libc().expect("this process has a libc");

        let err = Sdl3
            .enumerate(&Library::File(libc), &Setup::default())
            .expect_err("it is not SDL3");

        assert!(err.message.contains("SDL_"), "{err}");
    }

    #[test]
    fn a_bare_name_a_library_loaded_earlier_answers_to_is_refused_and_not_loaded() {
        // libc is loaded, not found by this name through the loader's search: as an emulator's
        // libSDL3 loaded by its path answers to `libSDL3.so.0`.
        let err = Sdl3
            .enumerate(
                &Library::File(PathBuf::from("libc.so.6")),
                &Setup::default(),
            )
            .expect_err("refused");

        assert!(err.message.contains("loaded earlier"), "{err}");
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
