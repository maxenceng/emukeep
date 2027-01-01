use std::path::Path;

use super::kv;
use super::names::{CONFIG, Kind};

pub(super) struct Configs {
    overrides: Vec<(String, String)>,
    main: String,
}

impl Configs {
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

    pub fn overridden(&self) -> bool {
        kv::flag(&self.main, "auto_overrides_enable").unwrap_or(default("auto_overrides_enable"))
    }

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Level {
    Core,
    Narrower,
}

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
