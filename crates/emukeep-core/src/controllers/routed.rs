//! One enumerator for both kinds of library.

use super::{ConnectedPad, EnumerateError, Library, PadEnumerator, Setup};

/// Hands a file on the host to one enumerator and a copy in a Flatpak's sandbox to another.
pub struct Routed<'a> {
    pub host: &'a dyn PadEnumerator,
    pub sandbox: &'a dyn PadEnumerator,
}

impl PadEnumerator for Routed<'_> {
    fn enumerate(
        &self,
        library: &Library,
        setup: &Setup,
    ) -> Result<Vec<ConnectedPad>, EnumerateError> {
        match library {
            Library::File(_) => self.host.enumerate(library, setup),
            Library::Sandbox { .. } => self.sandbox.enumerate(library, setup),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    struct Says(&'static str);

    impl PadEnumerator for Says {
        fn enumerate(&self, _: &Library, _: &Setup) -> Result<Vec<ConnectedPad>, EnumerateError> {
            Err(EnumerateError::new(self.0))
        }
    }

    #[test]
    fn each_kind_of_library_goes_to_its_own_enumerator() {
        let routed = Routed {
            host: &Says("host"),
            sandbox: &Says("sandbox"),
        };
        let file = Library::File(PathBuf::from("/usr/lib/libSDL3.so"));
        let sandbox = Library::Sandbox {
            app_id: "org.example.App".to_owned(),
            libraries: Vec::new(),
        };

        let setup = Setup::default();
        assert_eq!(
            routed.enumerate(&file, &setup).expect_err("fake").message,
            "host"
        );
        assert_eq!(
            routed
                .enumerate(&sandbox, &setup)
                .expect_err("fake")
                .message,
            "sandbox"
        );
    }
}
