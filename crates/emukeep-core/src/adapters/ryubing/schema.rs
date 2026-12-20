//! What each key of `Config.json` holds, read from `ConfigurationFileFormat` (the property's type)
//! at 1.3.3, 1.4.0 and Canary 1.4.15, where no key has two types. The file is read by
//! `System.Text.Json`, which refuses one value of another JSON type (text for a bool, a fraction
//! for an `int`) and with it the whole file, so Ryubing renames it `.invalid` and loads defaults.
//! A key not here (one a newer build has) is judged by what the file holds, when it holds it.
//!
//! A key that holds a list or an object is not here: a plain value never replaces one.
//! `JsonHelper` spells a property in snake case, an upper-case run counting as one word
//! (`GCLowLatency` is `gclow_latency`).

use crate::intent::{NativeKey, Value};

/// What a key holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Bool,
    /// A whole number (`int`, `long` or `ushort`).
    Int,
    /// A number that may have a fraction (`float`): a whole number is one too.
    Float,
    Text,
    /// An enum Ryubing stores by name; which names, per version, is in the version tables.
    Name,
    /// An enum Ryubing stores as its number: `vsync_mode`, `hide_cursor`, `dram_size` and
    /// `multiplayer_mode`, which have no string converter in any version.
    Number,
}

impl Kind {
    /// What the kind takes, as a person would say it.
    fn takes(self) -> &'static str {
        match self {
            Self::Bool => "true or false",
            Self::Int => "a whole number",
            Self::Float => "a number",
            Self::Text => "text",
            Self::Name => "a name, as text",
            Self::Number => "a whole number, which is the number of the setting's name",
        }
    }

    /// Whether `value` is of this kind.
    fn accepts(self, value: &Value) -> bool {
        matches!(
            (self, value),
            (Self::Bool, Value::Boolean(_))
                | (Self::Int | Self::Number | Self::Float, Value::Integer(_))
                | (Self::Float, Value::Float(_))
                | (Self::Text | Self::Name, Value::String(_))
        )
    }
}

/// The kind of `key`, when it is a key `Config.json` is known to hold.
pub(super) fn kind_of(key: &NativeKey) -> Option<Kind> {
    let section = key.section.as_deref();
    KEYS.iter()
        .find(|(known_section, name, _)| *known_section == section && *name == key.key)
        .map(|(_, _, kind)| *kind)
}

/// Why `value` cannot be written on `key`, when it is not of the kind the key holds.
pub(super) fn mismatch(key: &NativeKey, value: &Value) -> Option<String> {
    let kind = kind_of(key)?;
    (!kind.accepts(value)).then(|| {
        format!(
            "`{key}` takes {}, not {}: Ryubing would refuse the whole file",
            kind.takes(),
            describe(value)
        )
    })
}

/// A value as a person would name it.
pub(super) fn describe(value: &Value) -> String {
    match value {
        Value::String(text) => format!("the text \"{text}\""),
        Value::Boolean(flag) => format!("{flag}"),
        Value::Integer(number) => format!("the whole number {number}"),
        Value::Float(number) => format!("the fraction {number}"),
    }
}

#[rustfmt::skip]
const KEYS: &[(Option<&str>, &str, Kind)] = &[
    (None, "allow_duplicate_device_assignment", Kind::Bool),
    (None, "anti_aliasing", Kind::Name),
    (None, "application_sort", Kind::Int),
    (None, "aspect_ratio", Kind::Name),
    (None, "audio_backend", Kind::Name),
    (None, "audio_volume", Kind::Float),
    (None, "backend_threading", Kind::Name),
    (None, "base_style", Kind::Text),
    (None, "check_updates_on_start", Kind::Bool),
    (None, "custom_vsync_interval", Kind::Int),
    (None, "debugger_suspend_on_start", Kind::Bool),
    (None, "disable_input_when_out_of_focus", Kind::Bool),
    (None, "docked_mode", Kind::Bool),
    (None, "dram_size", Kind::Number),
    (None, "enable_color_space_passthrough", Kind::Bool),
    (None, "enable_custom_vsync_interval", Kind::Bool),
    (None, "enable_discord_integration", Kind::Bool),
    (None, "enable_file_log", Kind::Bool),
    (None, "enable_fs_integrity_checks", Kind::Bool),
    (None, "enable_gdb_stub", Kind::Bool),
    (None, "enable_hardware_acceleration", Kind::Bool),
    (None, "enable_internet_access", Kind::Bool),
    (None, "enable_keyboard", Kind::Bool),
    (None, "enable_low_power_ptc", Kind::Bool),
    (None, "enable_macro_hle", Kind::Bool),
    (None, "enable_mouse", Kind::Bool),
    (None, "enable_ptc", Kind::Bool),
    (None, "enable_shader_cache", Kind::Bool),
    (None, "enable_texture_recompression", Kind::Bool),
    (None, "enable_vsync", Kind::Bool),
    (None, "focus_lost_action_type", Kind::Name),
    (None, "fs_global_access_log_mode", Kind::Int),
    (None, "game_list_view_mode", Kind::Int),
    (None, "gclow_latency", Kind::Bool),
    (None, "gdb_stub_port", Kind::Int),
    (None, "graphics_backend", Kind::Name),
    (None, "graphics_shaders_dump_path", Kind::Text),
    (None, "grid_size", Kind::Int),
    (None, "hide_cursor", Kind::Number),
    (None, "ignore_applet", Kind::Bool),
    (None, "ignore_missing_services", Kind::Bool),
    (None, "is_ascending_order", Kind::Bool),
    (None, "language_code", Kind::Text),
    (None, "ldn_server", Kind::Text),
    (None, "logging_enable_avalonia", Kind::Bool),
    (None, "logging_enable_debug", Kind::Bool),
    (None, "logging_enable_error", Kind::Bool),
    (None, "logging_enable_fs_access_log", Kind::Bool),
    (None, "logging_enable_guest", Kind::Bool),
    (None, "logging_enable_info", Kind::Bool),
    (None, "logging_enable_net_log", Kind::Bool),
    (None, "logging_enable_stub", Kind::Bool),
    (None, "logging_enable_trace", Kind::Bool),
    (None, "logging_enable_warn", Kind::Bool),
    (None, "logging_graphics_debug_level", Kind::Name),
    (None, "match_system_time", Kind::Bool),
    (None, "max_anisotropy", Kind::Float),
    (None, "memory_manager_mode", Kind::Name),
    (None, "multiplayer_disable_p2p", Kind::Bool),
    (None, "multiplayer_lan_interface_id", Kind::Text),
    (None, "multiplayer_ldn_passphrase", Kind::Text),
    (None, "multiplayer_mode", Kind::Number),
    (None, "pause_emulation_while_scanning_amiibo", Kind::Bool),
    (None, "preferred_gpu", Kind::Text),
    (None, "rainbow_speed", Kind::Float),
    (None, "remember_window_state", Kind::Bool),
    (None, "res_scale", Kind::Int),
    (None, "res_scale_custom", Kind::Float),
    (None, "scaling_filter", Kind::Name),
    (None, "scaling_filter_level", Kind::Int),
    (None, "show_confirm_exit", Kind::Bool),
    (None, "show_console", Kind::Bool),
    (None, "show_dirty_hacks", Kind::Bool),
    (None, "show_names", Kind::Bool),
    (None, "show_title_bar", Kind::Bool),
    (None, "skip_user_profiles", Kind::Bool),
    (None, "start_fullscreen", Kind::Bool),
    (None, "start_no_ui", Kind::Bool),
    (None, "system_language", Kind::Name),
    (None, "system_region", Kind::Name),
    (None, "system_time_offset", Kind::Int),
    (None, "system_time_zone", Kind::Text),
    (None, "tick_scalar", Kind::Int),
    (None, "update_checker_type", Kind::Name),
    (None, "use_hypervisor", Kind::Bool),
    (None, "use_input_global_config", Kind::Bool),
    (None, "version", Kind::Int),
    (None, "vsync_mode", Kind::Number),
    (Some("column_sort"), "sort_ascending", Kind::Bool),
    (Some("column_sort"), "sort_column_id", Kind::Int),
    (Some("gui_columns"), "app_column", Kind::Bool),
    (Some("gui_columns"), "dev_column", Kind::Bool),
    (Some("gui_columns"), "fav_column", Kind::Bool),
    (Some("gui_columns"), "file_ext_column", Kind::Bool),
    (Some("gui_columns"), "file_size_column", Kind::Bool),
    (Some("gui_columns"), "icon_column", Kind::Bool),
    (Some("gui_columns"), "last_played_column", Kind::Bool),
    (Some("gui_columns"), "ldn_info_column", Kind::Bool),
    (Some("gui_columns"), "path_column", Kind::Bool),
    (Some("gui_columns"), "time_played_column", Kind::Bool),
    (Some("gui_columns"), "version_column", Kind::Bool),
    (Some("hotkeys"), "custom_vsync_interval_decrement", Kind::Name),
    (Some("hotkeys"), "custom_vsync_interval_increment", Kind::Name),
    (Some("hotkeys"), "pause", Kind::Name),
    (Some("hotkeys"), "res_scale_down", Kind::Name),
    (Some("hotkeys"), "res_scale_up", Kind::Name),
    (Some("hotkeys"), "screenshot", Kind::Name),
    (Some("hotkeys"), "show_ui", Kind::Name),
    (Some("hotkeys"), "toggle_mute", Kind::Name),
    (Some("hotkeys"), "toggle_vsync_mode", Kind::Name),
    (Some("hotkeys"), "turbo_mode", Kind::Name),
    (Some("hotkeys"), "turbo_mode_while_held", Kind::Bool),
    (Some("hotkeys"), "volume_down", Kind::Name),
    (Some("hotkeys"), "volume_up", Kind::Name),
    (Some("shown_file_types"), "nca", Kind::Bool),
    (Some("shown_file_types"), "nro", Kind::Bool),
    (Some("shown_file_types"), "nso", Kind::Bool),
    (Some("shown_file_types"), "nsp", Kind::Bool),
    (Some("shown_file_types"), "pfs0", Kind::Bool),
    (Some("shown_file_types"), "xci", Kind::Bool),
    (Some("window_startup"), "window_maximized", Kind::Bool),
    (Some("window_startup"), "window_position_x", Kind::Int),
    (Some("window_startup"), "window_position_y", Kind::Int),
    (Some("window_startup"), "window_size_height", Kind::Int),
    (Some("window_startup"), "window_size_width", Kind::Int),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn key(section: Option<&str>, name: &str) -> NativeKey {
        NativeKey::new("Config.json", section, name)
    }

    #[test]
    fn a_whole_number_is_a_float_but_a_fraction_is_not_a_whole_number() {
        let volume = key(None, "audio_volume");
        let scale = key(None, "res_scale");
        assert_eq!(mismatch(&volume, &Value::Integer(1)), None);
        assert_eq!(mismatch(&volume, &Value::Float(0.5)), None);
        let reason = mismatch(&scale, &Value::Float(1.5)).expect("refused");
        assert!(reason.contains("`Config.json › res_scale`") || reason.contains("res_scale"));
        assert!(reason.contains("whole number"), "{reason}");
        assert!(mismatch(&scale, &Value::Float(2.0)).is_some());
        assert_eq!(mismatch(&scale, &Value::Integer(2)), None);
    }

    #[test]
    fn text_for_a_bool_and_a_bool_for_text_are_refused() {
        assert!(mismatch(&key(None, "docked_mode"), &Value::String("yes".into())).is_some());
        assert!(mismatch(&key(None, "docked_mode"), &Value::Boolean(true)).is_none());
        assert!(mismatch(&key(None, "language_code"), &Value::Boolean(true)).is_some());
    }

    #[test]
    fn the_four_settings_stored_as_numbers_take_the_number_and_refuse_a_name() {
        for name in ["vsync_mode", "hide_cursor", "dram_size", "multiplayer_mode"] {
            let key = key(None, name);
            assert_eq!(mismatch(&key, &Value::Integer(1)), None, "{name}");
            let reason = mismatch(&key, &Value::String("Switch".into())).expect(name);
            assert!(reason.contains("the number"), "{reason}");
        }
    }

    #[test]
    fn a_name_key_takes_text_and_a_nested_key_is_found_by_its_object() {
        assert_eq!(kind_of(&key(None, "aspect_ratio")), Some(Kind::Name));
        assert!(mismatch(&key(None, "aspect_ratio"), &Value::Integer(1)).is_some());
        assert_eq!(
            kind_of(&key(Some("window_startup"), "window_maximized")),
            Some(Kind::Bool)
        );
        assert_eq!(kind_of(&key(None, "gclow_latency")), Some(Kind::Bool));
        assert_eq!(kind_of(&key(None, "a_newer_key")), None);
    }
}
