//! What a display profile writes in RetroArch: `aspect_ratio_index` of `retroarch.cfg` (`core`
//! keeps what the core reports, `full` fills the output), and the resolution option of the
//! cores whose options give a size, in the core's own options file.
//!
//! Three cores are translated. Each offers a list of sizes and no free number, so the target is
//! met by the smallest offered size that reaches it, and by the largest when none does, with a
//! warning:
//!
//! - Beetle PSX HW: `beetle_psx_hw_internal_resolution`, `1x(native)`, `2x`, `4x`, `8x`, `16x`,
//!   counted from the PlayStation's 240 lines.
//! - Mupen64Plus-Next: `mupen64plus-43screensize` and `mupen64plus-169screensize`, a `WxH` each,
//!   the 16:9 list's sizes of other ratios (ultrawide) left out.
//! - Flycast: `reicast_internal_resolution`, or `flycast_internal_resolution` as the core names
//!   it from the release that renamed its options (what an options file already holds says
//!   which), a `WxH` of 4:3 from 320x240.
//!
//! Any other core that has an options file is named in a warning: its option is not translated.
//! The lists are as the cores' `libretro_core_options.h` give them (see `keys.rs` for the
//! commits).

use std::fs;

use super::RetroArchAdapter;
use super::cores;
use super::names::CONFIG;
use crate::adapters::display::{Height, ProfileEntries, height};
use crate::adapters::{Adapter, AdapterError, Install};
use crate::display::Matched;
use crate::intent::{NativeKey, Value};

/// The PlayStation's video height, which Beetle's multiplier counts from.
const PSX_HEIGHT: u32 = 240;

const BEETLE: &str = "Beetle PSX HW";
const MUPEN: &str = "Mupen64Plus-Next";
const FLYCAST: &str = "Flycast";

/// Beetle's offered multipliers.
const BEETLE_SCALES: [u32; 5] = [1, 2, 4, 8, 16];

const MUPEN_4_3: [&str; 13] = [
    "320x240",
    "640x480",
    "960x720",
    "1280x960",
    "1440x1080",
    "1600x1200",
    "1920x1440",
    "2240x1680",
    "2560x1920",
    "2880x2160",
    "3200x2400",
    "3520x2640",
    "3840x2880",
];

/// The 16:9 sizes of the core's "wide" list; its ultrawide ones are not a ratio this writes.
const MUPEN_16_9: [&str; 7] = [
    "640x360",
    "960x540",
    "1280x720",
    "1920x1080",
    "2560x1440",
    "3840x2160",
    "7680x4320",
];

const FLYCAST_SIZES: [&str; 27] = [
    "320x240",
    "640x480",
    "800x600",
    "960x720",
    "1024x768",
    "1280x960",
    "1440x1080",
    "1600x1200",
    "1920x1440",
    "2560x1920",
    "2880x2160",
    "3200x2400",
    "3840x2880",
    "4480x3360",
    "5120x3840",
    "5760x4320",
    "6400x4800",
    "7040x5280",
    "7680x5760",
    "8320x6240",
    "8960x6720",
    "9600x7200",
    "10240x7680",
    "10880x8160",
    "11520x8640",
    "12160x9120",
    "12800x9600",
];

/// The height of an offered `WxH`.
fn tall(size: &str) -> Option<u32> {
    size.split_once('x')?.1.parse().ok()
}

/// The smallest of `sizes` (ascending) at least `wanted` tall, else the largest; whether it
/// reaches.
fn reaching<'a>(sizes: &[&'a str], wanted: u32) -> (&'a str, bool) {
    sizes
        .iter()
        .find(|size| tall(size).is_some_and(|height| height >= wanted))
        .map_or((sizes[sizes.len() - 1], false), |size| (size, true))
}

/// Beetle's smallest multiplier at least `wanted`, else its largest; whether it reaches.
fn beetle(wanted: u32) -> (String, bool) {
    let scale = BEETLE_SCALES
        .iter()
        .copied()
        .find(|scale| *scale >= wanted)
        .unwrap_or(16);
    let text = if scale == 1 {
        "1x(native)".to_owned()
    } else {
        format!("{scale}x")
    };
    (text, scale >= wanted)
}

impl RetroArchAdapter {
    pub(super) fn display(
        &self,
        install: &Install,
        matched: &Matched,
    ) -> Result<ProfileEntries, AdapterError> {
        let mut out = ProfileEntries::default();
        if let Some(word) = crate::adapters::display::aspect(matched, "core", "full") {
            out.set(
                &self.name,
                matched,
                NativeKey::new(CONFIG, None, "aspect_ratio_index"),
                Value::String(word.to_owned()),
            );
        }
        match height(matched) {
            Height::NotAsked => {}
            Height::Unknown(why) => out.warn(format!("{}: {why}", self.name)),
            Height::Wanted(wanted) => self.resolutions(install, matched, wanted, &mut out)?,
        }
        Ok(out)
    }

    fn resolutions(
        &self,
        install: &Install,
        matched: &Matched,
        wanted: u32,
        out: &mut ProfileEntries,
    ) -> Result<(), AdapterError> {
        let setup = self.setup(install)?;
        let config = match setup.folders.config() {
            Ok(config) => Some(config.to_path_buf()),
            Err(why) => {
                out.warn(format!(
                    "{}: the render target is written for no core, as the config folder is not known: {why}",
                    self.name
                ));
                None
            }
        };
        let known = |core: &str| {
            config
                .as_deref()
                .is_some_and(|config| cores::known(core, config, &setup.info))
        };
        let set =
            |out: &mut ProfileEntries, core: &str, option: &str, value: String, reached: bool| {
                let file = format!("{core}.opt");
                if !reached {
                    out.warn(format!(
                    "{}: no size {core} offers reaches {wanted}p: {value} is written to {option}",
                    self.name
                ));
                }
                out.set(
                    &self.name,
                    matched,
                    NativeKey::new(&file, None, option),
                    Value::String(value),
                );
            };
        if known(BEETLE) {
            let (value, reached) = beetle(wanted.div_ceil(PSX_HEIGHT).max(1));
            set(
                out,
                BEETLE,
                "beetle_psx_hw_internal_resolution",
                value,
                reached,
            );
        }
        if known(MUPEN) {
            for (option, sizes) in [
                ("mupen64plus-43screensize", &MUPEN_4_3[..]),
                ("mupen64plus-169screensize", &MUPEN_16_9[..]),
            ] {
                let (size, reached) = reaching(sizes, wanted);
                set(out, MUPEN, option, size.to_owned(), reached);
            }
        }
        if known(FLYCAST) {
            let (size, reached) = reaching(&FLYCAST_SIZES, wanted);
            let option = format!("{}_internal_resolution", self.flycast_prefix(install, out)?);
            set(out, FLYCAST, &option, size.to_owned(), reached);
        }
        if let Some(config) = &config {
            for core in other_cores(config).unwrap_or_else(|why| {
                out.warn(format!(
                    "{}: the cores the render target is not translated for are not known: {why}",
                    self.name
                ));
                Vec::new()
            }) {
                out.warn(format!(
                    "{}: the render target is not translated for {core}: set its resolution in {core}.opt yourself",
                    self.name
                ));
            }
        }
        Ok(())
    }

    /// The prefix of Flycast's option names: `flycast` when its options file already holds one
    /// named so, else the `reicast` of the releases before the rename, with a warning when the
    /// file holds neither and so does not say which.
    fn flycast_prefix(
        &self,
        install: &Install,
        out: &mut ProfileEntries,
    ) -> Result<&'static str, AdapterError> {
        let open = self.open(install, &format!("{FLYCAST}.opt"))?;
        let holds = |prefix: &str| open.original.lines().any(|line| line.starts_with(prefix));
        if holds("flycast_") {
            return Ok("flycast");
        }
        if !holds("reicast_") {
            out.warn(format!(
                "{}: {FLYCAST}.opt names no option yet, so its resolution is written as reicast_internal_resolution, the name before the core renamed its options to flycast_",
                self.name
            ));
        }
        Ok("reicast")
    }
}

/// The cores under `config` that have an options file and are none of the translated ones.
fn other_cores(config: &std::path::Path) -> Result<Vec<String>, String> {
    let entries = match fs::read_dir(config) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(format!("{} cannot be read: {err}", config.display())),
    };
    let mut cores: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|core| ![BEETLE, MUPEN, FLYCAST, "remaps"].contains(&core.as_str()))
        .filter(|core| config.join(core).join(format!("{core}.opt")).is_file())
        .collect();
    cores.sort();
    Ok(cores)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_smallest_offered_size_that_reaches_the_target_is_chosen() {
        assert_eq!(reaching(&FLYCAST_SIZES, 1440), ("1920x1440", true));
        assert_eq!(reaching(&FLYCAST_SIZES, 1441), ("2560x1920", true));
        assert_eq!(reaching(&FLYCAST_SIZES, 480), ("640x480", true));
        assert_eq!(reaching(&MUPEN_16_9, 1080), ("1920x1080", true));
        assert_eq!(reaching(&MUPEN_16_9, 1081), ("2560x1440", true));
    }

    #[test]
    fn a_target_past_the_largest_gets_the_largest_and_says_it_falls_short() {
        assert_eq!(reaching(&MUPEN_4_3, 5000), ("3840x2880", false));
        assert_eq!(beetle(17), ("16x".to_owned(), false));
    }

    #[test]
    fn beetle_offers_only_the_powers_of_two() {
        assert_eq!(beetle(1), ("1x(native)".to_owned(), true));
        assert_eq!(beetle(3), ("4x".to_owned(), true));
        assert_eq!(beetle(6), ("8x".to_owned(), true));
        assert_eq!(beetle(16), ("16x".to_owned(), true));
    }
}
