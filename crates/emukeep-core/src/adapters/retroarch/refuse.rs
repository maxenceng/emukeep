//! Whether RetroArch reads a file at all, judged from its configs as the run leaves them.
//!
//! Each kind of file has a switch that turns its loading off, and a file the switch turns off
//! holds entries that do nothing: an override is loaded only when `auto_overrides_enable`
//! (`runloop.c`, before `config_load_override`); a game's or a folder's options file is read only
//! when `game_specific_options` is on, and the core's own when `global_core_options` is off
//! (`runloop_init_core_options_path`); remaps are loaded only when `auto_remaps_enable` is on and
//! `input_remap_sort_by_controller_enable` is off, which puts them under a folder named after the
//! controller (`config_load_remap`). The defaults are on, on, off, on and off, so configs that
//! say nothing refuse nothing.
//!
//! `runloop_event_init_core` reads `auto_overrides_enable` first, then loads the overrides, and
//! only then reads the other switches, so an override may set those: a game's or a folder's
//! `.cfg` wins over the core's, which wins over `retroarch.cfg`. The intent does not say which
//! folder a game is in, so what that folder's `.cfg` sets for the game is not seen.

use std::path::Path;

use super::kv;
use super::names::{CONFIG, Kind};

/// The configs RetroArch has loaded when it looks for a file, the one that wins first.
pub(super) struct Configs {
    /// The overrides and what to call each; empty when RetroArch loads none.
    overrides: Vec<(String, String)>,
    main: String,
}

impl Configs {
    /// The configs for the core `core`, and for its game or folder called `narrower` when there
    /// is one. `config` is the config folder, `main` is the text of `retroarch.cfg`, and `text`
    /// gives a file's, as the run leaves it.
    pub fn of(
        config: &Path,
        core: &str,
        narrower: Option<&str>,
        main: String,
        text: impl Fn(&Path) -> String,
    ) -> Self {
        let mut overrides = Vec::new();
        if kv::flag(&main, "auto_overrides_enable").unwrap_or(default("auto_overrides_enable")) {
            for stem in narrower.into_iter().chain([core]) {
                let path = config.join(core).join(format!("{stem}.cfg"));
                overrides.push((format!("{core}/{stem}.cfg"), text(&path)));
            }
        }
        Self { overrides, main }
    }

    /// Whether RetroArch loads overrides at all.
    pub fn overridden(&self) -> bool {
        kv::flag(&self.main, "auto_overrides_enable").unwrap_or(default("auto_overrides_enable"))
    }

    /// `key` as RetroArch has it, with the config that says so; `None` when none does.
    pub fn flag(&self, key: &str) -> Option<(bool, &str)> {
        let main = || kv::flag(&self.main, key).map(|now| (now, CONFIG));
        if key == "auto_overrides_enable" {
            return main();
        }
        self.overrides
            .iter()
            .find_map(|(file, text)| Some((kv::flag(text, key)?, file.as_str())))
            .or_else(main)
    }
}

/// Whose file it is: the core's own, or a folder's or a game's, which RetroArch reads in its
/// place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Level {
    Core,
    Narrower,
}

/// Why RetroArch ignores a file of `kind` at `level`, when `configs` say so. The reason names the
/// setting, the config it is in and what to set it to.
pub(super) fn ignored(configs: &Configs, kind: Kind, level: Level) -> Option<String> {
    let say = |key: &str, now: bool, wanted: bool, what: &str| {
        let (held, file) = configs.flag(key).unwrap_or((default(key), CONFIG));
        (held == now).then(|| {
            format!(
                "{file} has {key} = \"{now}\", so RetroArch does not read {what}; \
                 set {key} = \"{wanted}\" in {file}"
            )
        })
    };
    match (kind, level) {
        (Kind::Cfg, _) => say(
            "auto_overrides_enable",
            false,
            true,
            "override files",
        ),
        (Kind::Opt, Level::Narrower) => say(
            "game_specific_options",
            false,
            true,
            "the options file of a game or a folder",
        ),
        (Kind::Opt, Level::Core) => say(
            "global_core_options",
            true,
            false,
            "the options file of a core: it keeps every core's options in one file",
        ),
        (Kind::Rmp, _) => say("auto_remaps_enable", false, true, "remap files").or_else(|| {
            say(
                "input_remap_sort_by_controller_enable",
                true,
                false,
                "a remap file where emukeep puts it: it looks in a folder named after the controller",
            )
        }),
    }
}

/// What RetroArch does for `key` when no config says (`config.def.h`).
fn default(key: &str) -> bool {
    matches!(
        key,
        "auto_overrides_enable" | "game_specific_options" | "auto_remaps_enable"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ignored(main: &str, kind: Kind, level: Level) -> Option<String> {
        super::ignored(&configs(main, "", ""), kind, level)
    }

    /// The configs of Flycast's game `Jet Set`, by their texts.
    fn configs(main: &str, core: &str, game: &str) -> Configs {
        Configs::of(
            Path::new("/c"),
            "Flycast",
            Some("Jet Set"),
            main.to_owned(),
            |path| {
                if path == Path::new("/c/Flycast/Flycast.cfg") {
                    core.to_owned()
                } else if path == Path::new("/c/Flycast/Jet Set.cfg") {
                    game.to_owned()
                } else {
                    panic!("{} is no config of the game", path.display())
                }
            },
        )
    }

    #[test]
    fn the_narrowest_config_that_sets_a_switch_decides_and_is_named() {
        let (on, off) = (
            "game_specific_options = \"true\"\n",
            "game_specific_options = \"false\"\n",
        );
        let judge = |main, core, game| {
            super::ignored(&configs(main, core, game), Kind::Opt, Level::Narrower)
        };
        assert_eq!(judge(off, on, ""), None);
        assert_eq!(judge(off, off, on), None);
        let core = judge(on, off, "").expect("the core's override turns it off");
        assert!(core.contains("in Flycast/Flycast.cfg"), "{core}");
        let game = judge(on, on, off).expect("the game's override turns it off");
        assert!(game.contains("in Flycast/Jet Set.cfg"), "{game}");
    }

    #[test]
    fn overrides_do_not_count_when_retroarch_loads_none_and_cannot_turn_themselves_on() {
        let off = "auto_overrides_enable = \"false\"\n";
        let on = "auto_overrides_enable = \"true\"\n";
        let no_options = "game_specific_options = \"false\"\n";
        let judge =
            |main, core, kind| super::ignored(&configs(main, core, ""), kind, Level::Narrower);
        assert_eq!(judge(off, no_options, Kind::Opt), None);
        assert!(judge(off, on, Kind::Cfg).is_some());
        assert_eq!(judge(on, off, Kind::Cfg), None);
    }

    #[test]
    fn a_config_that_says_nothing_refuses_nothing() {
        for kind in [Kind::Cfg, Kind::Opt, Kind::Rmp] {
            for level in [Level::Core, Level::Narrower] {
                assert_eq!(ignored("video_driver = \"vulkan\"\n", kind, level), None);
            }
        }
    }

    #[test]
    fn each_switch_refuses_only_the_files_it_turns_off() {
        let off = |text: &str, kind, level| ignored(text, kind, level);
        assert!(
            off(
                "auto_overrides_enable = \"false\"\n",
                Kind::Cfg,
                Level::Core
            )
            .is_some()
        );
        assert!(
            off(
                "auto_overrides_enable = \"false\"\n",
                Kind::Opt,
                Level::Core
            )
            .is_none()
        );
        let options = "game_specific_options = \"false\"\n";
        assert!(off(options, Kind::Opt, Level::Narrower).is_some());
        assert!(off(options, Kind::Opt, Level::Core).is_none());
        let global = "global_core_options = \"true\"\n";
        assert!(off(global, Kind::Opt, Level::Core).is_some());
        assert!(off(global, Kind::Opt, Level::Narrower).is_none());
        assert!(off("auto_remaps_enable = \"false\"\n", Kind::Rmp, Level::Core).is_some());
        let sorted = "input_remap_sort_by_controller_enable = \"true\"\n";
        assert!(off(sorted, Kind::Rmp, Level::Narrower).is_some());
        assert!(off(sorted, Kind::Cfg, Level::Narrower).is_none());
    }

    #[test]
    fn the_reason_names_the_setting_and_the_value_to_set() {
        let reason = ignored(
            "auto_overrides_enable = \"false\"\n",
            Kind::Cfg,
            Level::Core,
        )
        .expect("refused");
        assert!(
            reason.contains("auto_overrides_enable = \"true\""),
            "{reason}"
        );
    }
}
