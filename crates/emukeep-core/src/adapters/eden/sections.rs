//! The sections of `qt-config.ini` Eden reads from the global file only. A game's file may hold
//! only what `Config::ReadValues` reads when it is not global, and Eden saves only the settings it
//! can switch per game there, so a setting in one of these sections written into a game's file is
//! silently ignored (`frontend_common/config.cpp`: `ReadValues` and `SaveValues` read and write
//! the data storage, add-on, web service and miscellaneous values only `if (global)`, and
//! `qt_common/config/qt_config.cpp` the UI, paths, shortcuts and multiplayer ones likewise).
//! Which keys of the other sections cannot be switched per game is not a table here.

use crate::intent::NativeKey;

/// The section names as Eden writes them, once percent-decoded.
const GLOBAL_ONLY: [&str; 10] = [
    "Data Storage",
    "DisabledAddOns",
    "WebService",
    "Miscellaneous",
    "UI",
    "UIGameList",
    "UILayout",
    "Multiplayer",
    "Paths",
    "Shortcuts",
];

/// Why `key` cannot be set for a game, when it is in a section the global file alone holds.
pub(super) fn problem(key: &NativeKey) -> Option<String> {
    let section = key.section.as_deref()?;
    let name = section.replace("%20", " ");
    GLOBAL_ONLY.contains(&name.as_str()).then(|| {
        format!(
            "`{key}` is in section [{section}], which Eden reads only from qt-config.ini: a game's file would be ignored for it; set it globally"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_section_the_global_file_alone_holds_is_refused_in_either_spelling() {
        for section in [
            "Data%20Storage",
            "Data Storage",
            "DisabledAddOns",
            "WebService",
            "Miscellaneous",
            "UI",
            "UIGameList",
            "Paths",
            "Shortcuts",
        ] {
            let key = NativeKey::new("custom.ini", Some(section), "k");
            let reason = problem(&key).expect(section);
            assert!(reason.contains(&format!("[{section}]")), "{reason}");
            assert!(reason.contains(&key.to_string()), "{reason}");
        }
    }

    #[test]
    fn a_section_a_game_can_hold_and_a_key_with_none_are_not_refused() {
        for section in [
            "Renderer", "Cpu", "System", "Controls", "Core", "Audio", "Network",
        ] {
            let key = NativeKey::new("custom.ini", Some(section), "k");
            assert_eq!(problem(&key), None, "{section}");
        }
        assert_eq!(problem(&NativeKey::new("custom.ini", None, "k")), None);
    }
}
