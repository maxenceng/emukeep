use crate::intent::NativeKey;

pub(super) const GLOBAL_ONLY: &[&str] = &[
    "application_sort",
    "autoload_dirs",
    "base_style",
    "column_sort",
    "debugger_suspend_on_start",
    "disable_input_when_out_of_focus",
    "enable_gdb_stub",
    "enable_hardware_acceleration",
    "game_dirs",
    "game_list_view_mode",
    "gdb_stub_port",
    "grid_size",
    "gui_columns",
    "hotkeys",
    "is_ascending_order",
    "language_code",
    "match_system_time",
    "remember_window_state",
    "show_confirm_exit",
    "show_console",
    "show_dirty_hacks",
    "show_names",
    "show_title_bar",
    "shown_file_types",
    "start_fullscreen",
    "start_no_ui",
    "system_time_offset",
    "update_checker_type",
    "window_startup",
];

pub(super) fn is_global_only(key: &NativeKey) -> bool {
    let top = match &key.section {
        Some(section) => section.split('/').next().unwrap_or(section),
        None => key.key.as_str(),
    };
    GLOBAL_ONLY.contains(&top)
}

pub(super) fn problem(key: &NativeKey) -> Option<String> {
    is_global_only(key).then(|| {
        format!(
            "`{key}` is read by Ryubing only from the global Config.json: a game's file would be ignored for it; set it globally"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(section: Option<&str>, name: &str) -> NativeKey {
        NativeKey::new("Config.json", section, name)
    }

    #[test]
    fn a_key_only_the_global_file_holds_is_refused_by_name_and_by_its_object() {
        for global in [
            key(None, "hotkeys"),
            key(None, "start_fullscreen"),
            key(Some("window_startup"), "window_size_width"),
            key(None, "game_dirs"),
            key(None, "show_confirm_exit"),
            key(Some("hotkeys"), "pause"),
        ] {
            let reason = problem(&global).expect("refused");
            assert!(reason.contains(&global.to_string()), "{reason}");
        }
    }

    #[test]
    fn a_key_a_game_file_holds_is_not_refused() {
        for game in [
            key(None, "res_scale"),
            key(None, "aspect_ratio"),
            key(None, "input_config"),
            key(Some("input_config/0"), "backend"),
            key(None, "use_input_global_config"),
            key(None, "docked_mode"),
            key(None, "hide_cursor"),
        ] {
            assert_eq!(problem(&game), None, "{game}");
        }
    }

    #[test]
    fn the_list_is_sorted_so_a_reader_can_find_a_key() {
        let mut sorted = GLOBAL_ONLY.to_vec();
        sorted.sort_unstable();
        assert_eq!(sorted, GLOBAL_ONLY);
    }
}
