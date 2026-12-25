//! Running a command only once its feature's checks pass.

use std::io::Write;

use emukeep_core::doctor::{self, Feature, Gate, Report, Targets};
use emukeep_core::intent::Intent;

/// Runs `command` on the intent if `feature` may run on `targets`, printing each warning to `err`
/// first.
/// Otherwise prints each missing check to `err`, as `doctor` prints it, and returns `None`.
pub fn gated<T>(
    report: &Report,
    feature: Feature,
    targets: Targets<'_>,
    err: &mut dyn Write,
    command: impl FnOnce(&Intent) -> T,
) -> Option<T> {
    let print = |err: &mut dyn Write, checks: &[&doctor::Check]| {
        for check in checks {
            // Nowhere left to say it: the command's own outcome still stands.
            let _ = err.write_all(doctor::check_text(check).as_bytes());
        }
    };
    match report.gate(feature, targets) {
        Gate::Go { warnings, intent } => {
            print(err, &warnings);
            Some(command(intent))
        }
        Gate::Stop { missing } => {
            print(err, &missing);
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::fs;
    use std::path::Path;

    use emukeep_core::adapters::{AdapterRegistry, ProcessList};
    use emukeep_core::doctor::{
        AutoMapFinding, Feature, Machine, Report, SdlFinding, Targets, examine,
    };

    use super::gated;

    struct NoTools;

    impl emukeep_core::doctor::UpdateTools for NoTools {
        fn gamescope(&self) -> Result<(), String> {
            Ok(())
        }

        fn flatpak(&self) -> Result<Vec<u64>, String> {
            Ok(vec![1, 16, 0])
        }

        fn github(&self) -> Result<emukeep_core::update::Budget, String> {
            Err("no network in a test".to_owned())
        }

        fn free_space(&self) -> Result<u64, String> {
            Ok(u64::MAX)
        }

        fn ostree(&self) -> Result<(), String> {
            Ok(())
        }

        fn tip_runtime(
            &self,
            _: emukeep_core::adapters::Installation,
            _: &str,
        ) -> Result<Option<emukeep_core::doctor::RuntimeNeed>, String> {
            Ok(None)
        }

        fn free_space_at(&self, _: &Path) -> Result<u64, String> {
            Ok(u64::MAX)
        }

        fn polkit(&self) -> Result<emukeep_core::update::PolkitAnswer, String> {
            Ok(emukeep_core::update::PolkitAnswer::Authorised)
        }

        fn notify_send(&self) -> Result<(), String> {
            Ok(())
        }
    }

    struct NoImport;

    impl emukeep_core::doctor::ImportTools for NoImport {
        fn importers(&self) -> Vec<String> {
            Vec::new()
        }

        fn seven_zip(&self) -> Result<(), String> {
            Ok(())
        }

        fn notify_send(&self) -> Result<(), String> {
            Ok(())
        }

        fn nsz(&self, _: Option<&Path>) -> Result<std::path::PathBuf, String> {
            Err("no nsz in a test".to_owned())
        }

        fn ps3dec(&self) -> Result<std::path::PathBuf, String> {
            Err("no PS3Dec in a test".to_owned())
        }

        fn ps4_pkg_tool(&self, _: Option<&Path>) -> Result<std::path::PathBuf, String> {
            Err("no ps4-pkg-tool in a test".to_owned())
        }

        fn rpcs3_version(
            &self,
            _: &emukeep_core::adapters::Rpcs3Install,
        ) -> Result<emukeep_core::adapters::version::Version, String> {
            Err("no RPCS3 in a test".to_owned())
        }
    }

    struct NothingRuns;

    impl ProcessList for NothingRuns {
        fn process_names(&self) -> std::io::Result<Vec<String>> {
            Ok(Vec::new())
        }

        fn flatpak_apps(&self) -> std::io::Result<Vec<String>> {
            Ok(Vec::new())
        }
    }

    fn report_for(home: &Path) -> Report {
        let owned = home.to_owned();
        let env = move |name: &str| (name == "HOME").then(|| OsString::from(&owned));
        examine(&Machine {
            intent_flag: None,
            env: &env,
            adapters: &AdapterRegistry::new(home),
            processes: &NothingRuns,
            automap: AutoMapFinding::NotInstalled,
            sdl: &|_, _| SdlFinding::NotChecked,
            display: &|_| Ok(None),
            update: &NoTools,
            import: &NoImport,
        })
    }

    /// The test-only command: it records that it ran.
    fn run(report: &Report) -> (Option<&'static str>, String) {
        let mut err = Vec::new();
        let ran = gated(report, Feature::Apply, Targets::All, &mut err, |_| "ran");
        (ran, String::from_utf8(err).expect("UTF-8"))
    }

    #[test]
    fn a_missing_check_stops_the_command_with_the_message_doctor_prints() {
        let home = tempfile::tempdir().expect("temp dir");
        let report = report_for(home.path());

        let (ran, err) = run(&report);

        assert_eq!(ran, None);
        assert!(
            err.starts_with("missing  intent dir: the intent dir"),
            "{err}"
        );
        let indented: String = err.lines().map(|line| format!("  {line}\n")).collect();
        assert!(emukeep_core::doctor::text(&report).contains(&indented));
    }

    #[test]
    fn a_warning_is_printed_and_the_command_goes_on() {
        let home = tempfile::tempdir().expect("temp dir");
        let config = home.path().join(".config/demo/config.yml");
        fs::create_dir_all(config.parent().expect("a parent")).expect("create dirs");
        fs::write(&config, "Video: 1\n").expect("write the config");
        let emulators = home.path().join(".config/emukeep/emulators");
        fs::create_dir_all(&emulators).expect("create the intent dir");
        fs::write(
            emulators.join("demo.toml"),
            "[paths]\n\"config.yml\" = { path = \"~/.config/demo/config.yml\", format = \"yaml\" }\n",
        )
        .expect("write the intent");
        let report = report_for(home.path());

        let (ran, err) = run(&report);

        assert_eq!(ran, Some("ran"));
        assert!(
            err.starts_with("warning  demo not running: no process is declared for demo"),
            "{err}"
        );
    }
}
