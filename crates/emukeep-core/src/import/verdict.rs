//! Where a system merges: its ES-DE extension list holds `.m3u` and its active emulator reads
//! `.m3u`. Every other system is skipped with the reason, an emulator the compiled-in table does
//! not know included.

use crate::adapters::{Active, EsSystem};

/// Whether a system's sets merge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Merge,
    /// Skipped, and why.
    Skip(String),
}

impl Verdict {
    /// The verdict for `system` whose games `active` starts, `None` when it has no command.
    pub fn of(system: &EsSystem, active: Option<&Active>) -> Self {
        if !system.lists(".m3u") {
            return Self::Skip(format!(
                "ES-DE's extension list for {} has no .m3u, so it would show a Game.m3u folder as a plain folder",
                system.name
            ));
        }
        let Some(active) = active else {
            return Self::Skip(format!("{} has no emulator command in ES-DE", system.name));
        };
        let Some(emulator) = &active.emulator else {
            return Self::Skip(format!(
                "the game list names `{}`, which {} has no command for",
                active.label, system.name
            ));
        };
        match emulator.reads_m3u() {
            Some(true) => Self::Merge,
            Some(false) => Self::Skip(format!("{} does not read .m3u playlists", active.label)),
            None => Self::Skip(format!(
                "emukeep does not know whether {} reads .m3u playlists",
                active.label
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::{Emulator, EsCommand};

    fn system(extensions: &[&str]) -> EsSystem {
        EsSystem {
            name: "psx".to_owned(),
            path: "%ROMPATH%/psx".to_owned(),
            extensions: extensions.iter().map(|e| (*e).to_owned()).collect(),
            commands: vec![EsCommand {
                label: "Whatever".to_owned(),
                command: String::new(),
            }],
        }
    }

    fn active(emulator: Option<Emulator>) -> Active {
        Active {
            label: "DuckStation (Standalone)".to_owned(),
            emulator,
        }
    }

    fn skip(system: &EsSystem, active: Option<&Active>) -> String {
        match Verdict::of(system, active) {
            Verdict::Skip(why) => why,
            Verdict::Merge => panic!("expected a skip"),
        }
    }

    #[test]
    fn a_system_with_m3u_in_its_list_and_an_emulator_that_reads_it_merges() {
        let verdict = Verdict::of(
            &system(&[".chd", ".m3u"]),
            Some(&active(Some(Emulator::DuckStation))),
        );
        assert_eq!(verdict, Verdict::Merge);
    }

    #[test]
    fn no_m3u_in_the_list_skips_whatever_the_emulator() {
        let why = skip(
            &system(&[".chd"]),
            Some(&active(Some(Emulator::DuckStation))),
        );
        assert!(why.contains("has no .m3u"), "{why}");
    }

    #[test]
    fn an_emulator_that_does_not_read_m3u_is_skipped_with_its_name() {
        let why = skip(&system(&[".m3u"]), Some(&active(Some(Emulator::Pcsx2))));
        assert_eq!(why, "DuckStation (Standalone) does not read .m3u playlists");
    }

    #[test]
    fn an_emulator_the_table_does_not_know_is_skipped_never_guessed() {
        for emulator in [Emulator::Other("mame".into()), Emulator::Unknown] {
            let why = skip(&system(&[".m3u"]), Some(&active(Some(emulator))));
            assert!(why.contains("does not know whether"), "{why}");
        }
    }

    #[test]
    fn a_label_with_no_command_or_a_system_with_no_command_is_skipped() {
        assert!(skip(&system(&[".m3u"]), Some(&active(None))).contains("has no command for"));
        assert!(skip(&system(&[".m3u"]), None).contains("no emulator command"));
    }
}
