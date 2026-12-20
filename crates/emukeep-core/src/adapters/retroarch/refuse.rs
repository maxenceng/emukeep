//! Whether RetroArch reads a file at all, judged from `retroarch.cfg` as the run leaves it.
//!
//! Each kind of file has a switch in `retroarch.cfg` that turns its loading off, and a file the
//! switch turns off holds entries that do nothing: an override is loaded only when
//! `auto_overrides_enable` (`runloop.c`, before `config_load_override`); a game's or a folder's
//! options file is read only when `game_specific_options` is on, and the core's own when
//! `global_core_options` is off (`runloop_init_core_options_path`); remaps are loaded only when
//! `auto_remaps_enable` is on and `input_remap_sort_by_controller_enable` is off, which puts them
//! under a folder named after the controller (`config_load_remap`). The defaults are on, on,
//! off, on and off, so a `retroarch.cfg` that says nothing refuses nothing.

use super::kv;
use super::names::Kind;

/// Whose file it is: the core's own, or a folder's or a game's, which RetroArch reads in its
/// place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Level {
    Core,
    Narrower,
}

/// Why RetroArch ignores a file of `kind` at `level`, when `config` (the text of `retroarch.cfg`
/// as the run leaves it) says so. The reason names the setting and what to set it to.
pub(super) fn ignored(config: &str, kind: Kind, level: Level) -> Option<String> {
    let say = |key: &str, now: bool, wanted: bool, what: &str| {
        (kv::flag(config, key).unwrap_or(default(key)) == now).then(|| {
            format!(
                "retroarch.cfg has {key} = \"{now}\", so RetroArch does not read {what}; \
                 set {key} = \"{wanted}\" in retroarch.cfg"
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

/// What RetroArch does for `key` when `retroarch.cfg` does not say (`config.def.h`).
fn default(key: &str) -> bool {
    matches!(
        key,
        "auto_overrides_enable" | "game_specific_options" | "auto_remaps_enable"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
