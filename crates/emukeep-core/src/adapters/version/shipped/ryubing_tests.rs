//! Ryubing's words: what each key that takes a name accepts, with a version on both sides of
//! every boundary the source has.

use super::*;
use crate::adapters::version::{Lookup, Version};
use crate::intent::NativeKey;

fn version(text: &str) -> Version {
    ryubing().unwrap().version(text).expect("a Ryubing version")
}

fn key(section: Option<&str>, name: &str) -> NativeKey {
    NativeKey::new("Config.json", section, name)
}

fn words(key: &NativeKey, at: &str) -> Option<Vec<String>> {
    match ryubing().unwrap().words(key, &version(at)) {
        Lookup::Found(table) => Some(table.words.clone()),
        Lookup::Unknown => None,
        Lookup::NotTabled => panic!("{key} has no words"),
    }
}

fn has(key: &NativeKey, at: &str, word: &str) -> bool {
    words(key, at).expect("words").iter().any(|w| w == word)
}

#[test]
fn an_aspect_ratio_is_one_of_the_six_names_in_every_release_read() {
    let key = key(None, "aspect_ratio");
    for at in ["1.3.3", "1.4.0", "1.4.15", "1.4.17", "1.4.18"] {
        assert_eq!(
            words(&key, at).expect("words"),
            [
                "Fixed4x3",
                "Fixed16x9",
                "Fixed16x10",
                "Fixed21x9",
                "Fixed32x9",
                "Stretched"
            ],
            "{at}"
        );
        assert!(!has(&key, at, "16:9"), "{at}");
    }
}

#[test]
fn the_sdl3_audio_backend_and_gamepad_backend_come_with_1_4_0() {
    let audio = key(None, "audio_backend");
    assert!(has(&audio, "1.3.3", "SDL2") && !has(&audio, "1.3.3", "SDL3"));
    assert!(has(&audio, "1.4.0", "SDL3") && has(&audio, "1.4.0", "SDL2"));
    assert!(has(&audio, "1.4.15", "AudioToolbox"));
    let pad = key(Some("input_config/*"), "backend");
    assert!(has(&pad, "1.3.3", "GamepadSDL2") && !has(&pad, "1.3.3", "GamepadSDL3"));
    assert!(has(&pad, "1.4.0", "GamepadSDL3"));
    assert!(!has(&pad, "1.4.15", "Invalid"));
}

#[test]
fn a_hotkey_is_a_key_of_the_keyboard() {
    let hotkey = key(Some("hotkeys"), "*");
    for at in ["1.3.3", "1.4.18"] {
        assert!(
            has(&hotkey, at, "F35") && has(&hotkey, at, "Unbound"),
            "{at}"
        );
        assert!(
            !has(&hotkey, at, "F36") && !has(&hotkey, at, "Count"),
            "{at}"
        );
    }
}

#[test]
fn polish_and_thai_are_system_languages_from_1_4_0_to_1_4_4_only() {
    let language = key(None, "system_language");
    assert!(!has(&language, "1.3.3", "Polish"));
    assert!(has(&language, "1.4.0", "Polish") && has(&language, "1.4.4", "Thai"));
    assert!(!has(&language, "1.4.5", "Polish") && !has(&language, "1.4.15", "Thai"));
    assert!(has(&language, "1.4.15", "BrazilianPortuguese"));
}

#[test]
fn nothing_is_vouched_for_before_1_3_3_or_from_1_4_19() {
    let key = key(None, "graphics_backend");
    assert_eq!(words(&key, "1.3.3").expect("words"), ["Vulkan", "OpenGl"]);
    assert_eq!(words(&key, "1.3.2"), None);
    assert_eq!(words(&key, "1.4.18").expect("words"), ["Vulkan", "OpenGl"]);
    assert_eq!(words(&key, "1.4.19"), None);
}

#[test]
fn every_key_with_words_and_the_resolution_are_read_at_1_4_18_as_at_1_4_17_and_not_at_1_4_19() {
    let mut keys: Vec<NativeKey> = [
        "anti_aliasing",
        "aspect_ratio",
        "audio_backend",
        "backend_threading",
        "focus_lost_action_type",
        "graphics_backend",
        "logging_graphics_debug_level",
        "memory_manager_mode",
        "scaling_filter",
        "system_language",
        "system_region",
        "update_checker_type",
    ]
    .map(|name| key(None, name))
    .into();
    keys.push(key(Some("input_config/*"), "backend"));
    keys.push(key(Some("hotkeys"), "*"));
    for key in &keys {
        assert!(words(key, "1.4.18").is_some(), "{key}");
        assert_eq!(words(key, "1.4.18"), words(key, "1.4.17"), "{key}");
        assert_eq!(words(key, "1.4.19"), None, "{key}");
    }

    let scale = key(None, "res_scale");
    let max = |at: &str| match ryubing().unwrap().scale(&scale, &version(at)) {
        Lookup::Found(table) => Some(table.max),
        Lookup::Unknown | Lookup::NotTabled => None,
    };
    assert_eq!(
        [max("1.4.17"), max("1.4.18"), max("1.4.19")],
        [Some(4), Some(4), None]
    );
}

#[test]
fn the_settings_stored_as_numbers_have_no_words() {
    for name in ["vsync_mode", "hide_cursor", "dram_size", "multiplayer_mode"] {
        assert!(!ryubing().unwrap().takes_words(&key(None, name)), "{name}");
    }
}

#[test]
fn ryubing_reads_input_through_sdl2_before_1_4_0_and_sdl3_from_it_with_the_same_hints() {
    let major = |at: &str| {
        ryubing()
            .unwrap()
            .sdl(Some(&version(at)))
            .map(|row| row.major)
    };

    assert_eq!(major("1.3.3"), Some(2));
    assert_eq!(major("1.3.9"), Some(2));
    assert_eq!(major("1.4.0"), Some(3));
    assert_eq!(major("1.4.17"), Some(3));
    for at in ["1.3.3", "1.4.0"] {
        let row = ryubing().unwrap().sdl(Some(&version(at))).expect("a row");
        assert_eq!(
            row.hints,
            [
                ("SDL_JOYSTICK_HIDAPI_JOY_CONS".to_owned(), "1".to_owned()),
                (
                    "SDL_JOYSTICK_HIDAPI_COMBINE_JOY_CONS".to_owned(),
                    "0".to_owned()
                ),
            ],
            "{at}"
        );
    }
}
