use std::path::PathBuf;

use super::adapter::{Install, InstallKind};
use super::appimage::AppImageRuntime;

pub(super) trait Located {
    fn kind(&self) -> InstallKind;

    fn settings(&self) -> (&'static str, PathBuf);

    fn install(&self, runtime: &dyn AppImageRuntime) -> Install;
}

pub(super) fn find<L: Located>(
    locations: Vec<L>,
    install: &Install,
    runtime: &dyn AppImageRuntime,
) -> Option<L> {
    let mut same: Vec<L> = locations
        .into_iter()
        .filter(|location| {
            let (name, path) = location.settings();
            location.kind() == install.kind && install.files.get(name) == Some(&path)
        })
        .collect();
    if same.len() > 1 {
        same.retain(|location| {
            let found = location.install(runtime);
            (found.version, found.start) == (install.version.clone(), install.start.clone())
        });
    }
    same.into_iter().next()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::adapters::{RunsImage, StartCommand};

    const CONFIG: &str = "settings.ini";

    #[derive(Debug, Clone)]
    struct Fake {
        root: &'static str,
        image: &'static str,
    }

    impl Located for Fake {
        fn kind(&self) -> InstallKind {
            InstallKind::AppImage
        }

        fn settings(&self) -> (&'static str, PathBuf) {
            (CONFIG, PathBuf::from(self.root).join(CONFIG))
        }

        fn install(&self, _: &dyn AppImageRuntime) -> Install {
            let (name, path) = self.settings();
            Install {
                kind: self.kind(),
                version: None,
                files: BTreeMap::from([(name.to_owned(), path)]),
                start: Some(StartCommand::program(self.image)),
            }
        }
    }

    fn found(locations: &[Fake], install: &Install) -> Option<&'static str> {
        find(locations.to_vec(), install, &RunsImage).map(|found| found.image)
    }

    const OLD: Fake = Fake {
        root: "/data",
        image: "/apps/old.AppImage",
    };
    const NEW: Fake = Fake {
        root: "/data",
        image: "/apps/new.AppImage",
    };
    const ELSEWHERE: Fake = Fake {
        root: "/other",
        image: "/apps/old.AppImage",
    };

    #[test]
    fn a_file_the_run_saved_beside_the_settings_leaves_the_install_found() {
        let mut install = NEW.install(&RunsImage);
        install.files.insert(
            "inputprofiles/saved.ini".to_owned(),
            PathBuf::from("/data/inputprofiles/saved.ini"),
        );

        assert_eq!(found(&[NEW], &install), Some(NEW.image));
    }

    #[test]
    fn appimages_sharing_a_data_root_are_told_apart_by_what_starts_them() {
        for wanted in [OLD, NEW] {
            let install = wanted.install(&RunsImage);

            assert_eq!(found(&[OLD, NEW], &install), Some(wanted.image));
        }
    }

    #[test]
    fn installs_with_their_own_settings_are_told_apart_by_them() {
        let install = ELSEWHERE.install(&RunsImage);

        assert_eq!(found(&[OLD, ELSEWHERE], &install), Some(ELSEWHERE.image));
        assert_eq!(found(&[OLD], &install), None);
    }
}
