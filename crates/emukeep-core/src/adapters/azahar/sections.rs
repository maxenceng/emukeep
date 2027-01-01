use crate::intent::NativeKey;

const GLOBAL_ONLY: [&str; 8] = [
    "Controls",
    "Camera",
    "Data Storage",
    "Miscellaneous",
    "Debugging",
    "WebService",
    "VideoDumping",
    "UI",
];

const SWITCHABLE_UI: &str = "Paths\\screenshotPath";

pub(super) fn problem(key: &NativeKey) -> Option<String> {
    let section = key.section.as_deref()?;
    let name = section.replace("%20", " ");
    if name == "UI" && key.key == SWITCHABLE_UI {
        return None;
    }
    GLOBAL_ONLY.contains(&name.as_str()).then(|| {
        format!(
            "`{key}` is in section [{section}], which Azahar reads only from qt-config.ini: a game's file would be ignored for it; set it globally"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_section_the_global_file_alone_holds_is_refused_in_either_spelling() {
        for section in [
            "Controls",
            "Camera",
            "Data%20Storage",
            "Data Storage",
            "Miscellaneous",
            "Debugging",
            "WebService",
            "VideoDumping",
            "UI",
        ] {
            let key = NativeKey::new("custom.ini", Some(section), "k");
            let reason = problem(&key).expect(section);
            assert!(reason.contains(&format!("[{section}]")), "{reason}");
            assert!(reason.contains(&key.to_string()), "{reason}");
        }
    }

    #[test]
    fn the_screenshot_path_is_the_one_ui_key_a_game_may_hold() {
        let path = NativeKey::new("custom.ini", Some("UI"), "Paths\\screenshotPath");
        assert_eq!(problem(&path), None);
        let roms = NativeKey::new("custom.ini", Some("UI"), "Paths\\romsPath");
        assert!(problem(&roms).is_some());
    }

    #[test]
    fn a_section_a_game_can_hold_and_a_key_with_none_are_not_refused() {
        for section in ["Renderer", "Core", "System", "Layout", "Audio", "Utility"] {
            let key = NativeKey::new("custom.ini", Some(section), "k");
            assert_eq!(problem(&key), None, "{section}");
        }
        assert_eq!(problem(&NativeKey::new("custom.ini", None, "k")), None);
    }
}
