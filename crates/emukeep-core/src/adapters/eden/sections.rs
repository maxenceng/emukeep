use crate::intent::NativeKey;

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
