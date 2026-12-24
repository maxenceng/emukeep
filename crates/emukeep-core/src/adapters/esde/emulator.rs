//! The emulator an ES-DE command starts, and whether it reads `.m3u` playlists.
//!
//! The command is ES-DE's own (`%EMULATOR_DUCKSTATION% %ROM%`, `%EMULATOR_RETROARCH% -L
//! %CORE_RETROARCH%/mednafen_psx_libretro.so %ROM%`) or emukeep's (`emukeep launch dolphin ...`,
//! which names its target). What reads `.m3u` is compiled in from research on each emulator's own
//! source: an emulator or core that table does not name is not known to read it, and a system on
//! it is skipped, never guessed.

/// The emulator a command starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Emulator {
    Dolphin,
    DuckStation,
    Pcsx2,
    Flycast,
    /// RetroArch with the core named by its `-L` file, without `.so`: `mednafen_psx_libretro`.
    RetroArch {
        core: Option<String>,
    },
    /// Any other emulator, by the name the command gives it (`MAME`, `yabasanshiro`).
    Other(String),
    /// A command that starts no emulator emukeep can name (a script).
    Unknown,
}

/// The cores that read `.m3u`, by the file ES-DE names them with, and the ones that do not.
const CORES: [(&str, bool); 14] = [
    ("mednafen_psx_libretro", true),
    ("mednafen_psx_hw_libretro", true),
    ("swanstation_libretro", true),
    ("pcsx_rearmed_libretro", true),
    ("pcsx2_libretro", true),
    ("flycast_libretro", true),
    ("mednafen_saturn_libretro", true),
    ("kronos_libretro", true),
    ("genesis_plus_gx_libretro", true),
    ("mednafen_pce_libretro", true),
    ("mednafen_pce_fast_libretro", true),
    ("yabasanshiro_libretro", false),
    ("opera_libretro", false),
    ("neocd_libretro", false),
];

impl Emulator {
    /// The emulator `command` starts, as ES-DE or emukeep spells it.
    pub fn of(command: &str) -> Self {
        let words: Vec<&str> = command.split_whitespace().collect();
        if let Some(target) = launched_target(&words) {
            return Self::named(&target, core_of(&words));
        }
        match words
            .iter()
            .find_map(|word| word.strip_prefix("%EMULATOR_")?.strip_suffix('%'))
        {
            Some(name) => Self::named(&name.to_lowercase(), core_of(&words)),
            None => Self::Unknown,
        }
    }

    fn named(name: &str, core: Option<String>) -> Self {
        match name {
            "dolphin" => Self::Dolphin,
            "duckstation" => Self::DuckStation,
            "pcsx2" => Self::Pcsx2,
            "flycast" => Self::Flycast,
            "retroarch" => Self::RetroArch { core },
            other => Self::Other(other.to_owned()),
        }
    }

    /// Whether the emulator reads `.m3u` playlists, when the compiled-in table says.
    pub fn reads_m3u(&self) -> Option<bool> {
        match self {
            Self::Dolphin | Self::DuckStation => Some(true),
            Self::Pcsx2 | Self::Flycast => Some(false),
            Self::RetroArch { core: Some(core) } => CORES
                .iter()
                .find(|(name, _)| name == core)
                .map(|(_, reads)| *reads),
            Self::RetroArch { core: None } | Self::Other(_) | Self::Unknown => None,
        }
    }

    /// The target of the intent that is this emulator, when emukeep has an adapter for it: the
    /// adapter registry says which names it knows.
    pub fn target(&self) -> Option<&str> {
        let name = match self {
            Self::Dolphin => "dolphin",
            Self::DuckStation => "duckstation",
            Self::Pcsx2 => "pcsx2",
            Self::Flycast => "flycast",
            Self::RetroArch { .. } => "retroarch",
            Self::Other(name) => name,
            Self::Unknown => return None,
        };
        crate::adapters::registry::is_emulator(name).then_some(name)
    }

    /// The RetroArch core, when this is RetroArch with one named.
    pub fn core(&self) -> Option<&str> {
        match self {
            Self::RetroArch { core } => core.as_deref(),
            _ => None,
        }
    }
}

/// The target of `emukeep launch <target>`, the program being emukeep wherever it lives.
fn launched_target(words: &[&str]) -> Option<String> {
    let at = words.windows(2).position(|pair| {
        pair[1] == "launch"
            && std::path::Path::new(pair[0])
                .file_name()
                .is_some_and(|name| name == "emukeep")
    })?;
    words[at + 2..]
        .iter()
        .find(|word| !word.starts_with('-'))
        .map(|word| word.to_lowercase())
}

/// The core a command loads: the file name of what follows `-L` (or `--libretro`), without `.so`.
fn core_of(words: &[&str]) -> Option<String> {
    let at = words
        .iter()
        .position(|word| matches!(*word, "-L" | "--libretro"))?;
    let file = std::path::Path::new(words.get(at + 1)?).file_name()?;
    Some(file.to_str()?.trim_end_matches(".so").to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn es_des_own_commands_name_the_emulator_and_the_core() {
        assert_eq!(
            Emulator::of("%EMULATOR_DUCKSTATION% -batch -fullscreen %ROM%"),
            Emulator::DuckStation
        );
        assert_eq!(
            Emulator::of("%EMULATOR_RETROARCH% -L %CORE_RETROARCH%/mednafen_psx_libretro.so %ROM%"),
            Emulator::RetroArch {
                core: Some("mednafen_psx_libretro".to_owned())
            }
        );
        assert_eq!(
            Emulator::of("%STARTDIR%=~/.mame %EMULATOR_MAME% -rompath x"),
            Emulator::Other("mame".to_owned())
        );
        assert_eq!(
            Emulator::of("/bin/bash /x/cemu.sh %ROM%"),
            Emulator::Unknown
        );
    }

    #[test]
    fn an_emukeep_launch_command_resolves_to_its_target() {
        for command in [
            "emukeep launch dolphin -- -b -e %ROM%",
            "/home/u/.local/bin/emukeep launch dolphin %ROM%",
            "/usr/bin/env emukeep launch dolphin",
        ] {
            assert_eq!(Emulator::of(command), Emulator::Dolphin, "{command}");
        }
        assert_eq!(
            Emulator::of(
                "emukeep launch retroarch -- -L %CORE_RETROARCH%/flycast_libretro.so %ROM%"
            )
            .core(),
            Some("flycast_libretro")
        );
        assert_eq!(
            Emulator::of("emukeep launch retroarch -- %ROM%"),
            Emulator::RetroArch { core: None }
        );
        assert_eq!(Emulator::of("emukeep launch").reads_m3u(), None);
    }

    #[test]
    fn the_table_says_which_read_m3u_and_leaves_the_rest_unknown() {
        let cmd = |text: &str| Emulator::of(text).reads_m3u();
        assert_eq!(cmd("%EMULATOR_DOLPHIN% %ROM%"), Some(true));
        assert_eq!(cmd("%EMULATOR_DUCKSTATION% %ROM%"), Some(true));
        assert_eq!(cmd("%EMULATOR_PCSX2% %ROM%"), Some(false));
        assert_eq!(cmd("%EMULATOR_FLYCAST% %ROM%"), Some(false));
        let core = |name: &str| {
            cmd(&format!(
                "%EMULATOR_RETROARCH% -L %CORE_RETROARCH%/{name}.so %ROM%"
            ))
        };
        assert_eq!(core("flycast_libretro"), Some(true));
        assert_eq!(core("yabasanshiro_libretro"), Some(false));
        assert_eq!(core("some_new_libretro"), None);
        assert_eq!(cmd("%EMULATOR_RETROARCH% %ROM%"), None);
        assert_eq!(cmd("%EMULATOR_MAME% %ROM%"), None);
        assert_eq!(cmd("/bin/bash run.sh"), None);
    }

    #[test]
    fn only_emulators_emukeep_has_an_adapter_for_have_a_target() {
        assert_eq!(Emulator::Dolphin.target(), Some("dolphin"));
        assert_eq!(Emulator::Pcsx2.target(), Some("pcsx2"));
        assert_eq!(Emulator::Flycast.target(), None);
        assert_eq!(Emulator::Other("mame".into()).target(), None);
        assert_eq!(Emulator::Other("azahar".into()).target(), Some("azahar"));
        assert_eq!(Emulator::Other("esde".into()).target(), None);
    }
}
