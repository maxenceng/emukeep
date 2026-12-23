//! What the adapters write for a display profile: the shared part of translating a render target,
//! an aspect and the docked flag into each emulator's own keys.
//!
//! A height target becomes the smallest whole multiplier whose height reaches it from the
//! emulated system's base height, capped at the largest the emulator offers at the install's
//! version. An adapter turns that into native entries, which `apply` stages with the global ones,
//! so enum names, renames, per-game inheritance and the read-back are the same as for any entry.

use std::path::PathBuf;

use super::adapter::Install;
use super::version::{Lookup, VersionTables};
use crate::display::Matched;
use crate::intent::{Aspect, NativeEntry, NativeKey, Place, RenderTarget, Setting, Value};

/// What an adapter writes for a display profile.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProfileEntries {
    /// Native entries in the target's own words, as a global entry of the intent would give.
    pub entries: Vec<NativeEntry>,
    /// What was not written, or written less than asked, and why.
    pub warnings: Vec<String>,
}

impl ProfileEntries {
    /// Writes `value` to `key` of `target`, as the matched profile asks.
    pub fn set(&mut self, target: &str, matched: &Matched, key: NativeKey, value: Value) {
        self.entries.push(NativeEntry {
            target: target.to_owned(),
            scope: crate::intent::Scope::Profile(matched.profile.clone()),
            key,
            setting: Setting::Set(value),
            at: if matched.at.file.as_os_str().is_empty() {
                Place {
                    file: PathBuf::from("emukeep.toml"),
                    line: 0,
                }
            } else {
                matched.at.clone()
            },
        });
    }

    pub fn warn(&mut self, warning: String) {
        if !self.warnings.contains(&warning) {
            self.warnings.push(warning);
        }
    }
}

/// The presets the matched display profile chooses in one graphic pack.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PackPresets {
    /// The preset to choose in each category.
    pub presets: std::collections::BTreeMap<String, String>,
    pub warnings: Vec<String>,
}

/// The height the render target asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Height {
    /// The profile has no render target.
    NotAsked,
    Wanted(u32),
    /// `display` with no output detected: why nothing is written.
    Unknown(String),
}

/// The height the matched profile's render target asks for.
pub fn height(matched: &Matched) -> Height {
    match matched.target {
        None => Height::NotAsked,
        Some(RenderTarget::Height(height)) => Height::Wanted(height),
        Some(RenderTarget::Display) => match matched.output() {
            Some(output) => Height::Wanted(output.height),
            None => Height::Unknown(format!(
                "the render target is `display` and no output was detected ({}): no resolution is written",
                matched.detection.output.reason().unwrap_or("unknown")
            )),
        },
    }
}

/// The smallest whole multiplier, at least 1, whose height reaches `height` from `base`.
pub fn reach(height: u32, base: u32) -> u32 {
    height.div_ceil(base).max(1)
}

/// A multiplier for `height` from `base`, held to the most the emulator offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Multiplier {
    pub value: u32,
    /// What was lost to the cap, to say so: the multiplier that reaches the target and the cap.
    pub capped: Option<(u32, u32)>,
}

/// `height` from `base`, capped at `max`.
pub fn capped(height: u32, base: u32, max: u32) -> Multiplier {
    let wanted = reach(height, base);
    if wanted > max {
        Multiplier {
            value: max,
            capped: Some((wanted, max)),
        }
    } else {
        Multiplier {
            value: wanted,
            capped: None,
        }
    }
}

/// The largest multiplier `install` offers on the resolution `key`, from the version tables.
/// The reason, when it cannot be said: no version was read, or one past what the tables vouch for.
pub fn scale_max(
    adapter: &str,
    install: &Install,
    tables: &VersionTables,
    key: &NativeKey,
) -> Result<u32, String> {
    let nothing = |why: String| format!("{adapter}: the render target is not written: {why}");
    let Some(version) = &install.version else {
        return Err(nothing(
            "its version could not be read, so the largest resolution it offers is not known"
                .to_owned(),
        ));
    };
    match tables.scale(key, version) {
        Lookup::Found(table) => Ok(table.max),
        Lookup::Unknown | Lookup::NotTabled => Err(nothing(format!(
            "version {} is not one whose largest resolution was read",
            tables.scheme().format(version)
        ))),
    }
}

/// The multiplier of the matched profile's render target from `base`, the emulated system's
/// height, up to `max` (what [`scale_max`] gave). What is said of it, or why nothing is written,
/// goes to `out`. `None` when the profile has no render target or none can be written.
pub fn render_multiplier(
    out: &mut ProfileEntries,
    (adapter, install, tables): (&str, &Install, &VersionTables),
    matched: &Matched,
    base: u32,
    max: Result<u32, String>,
) -> Option<u32> {
    let wanted = match height(matched) {
        Height::NotAsked => return None,
        Height::Unknown(why) => {
            out.warn(format!("{adapter}: {why}"));
            return None;
        }
        Height::Wanted(wanted) => wanted,
    };
    let max = match max {
        Ok(max) => max,
        Err(why) => {
            out.warn(why);
            return None;
        }
    };
    let multiplier = capped(wanted, base, max);
    if let Some((reaching, max)) = multiplier.capped {
        let at = install
            .version
            .as_ref()
            .map_or_else(String::new, |version| {
                format!(" version {}", tables.scheme().format(version))
            });
        out.warn(format!(
            "{adapter}: {wanted}p needs {reaching}x from a base of {base}p, and{at} offers up to {max}x: {max}x is written"
        ));
    }
    Some(multiplier.value)
}

/// How an emulator's aspect key is written: the words for the native aspect and for the display's.
pub struct AspectKey<'a> {
    pub key: NativeKey,
    pub native: &'a str,
    pub display: &'a str,
}

/// An emulator whose display settings are one integer resolution multiplier, counted from the
/// height of the one system it emulates, and an aspect key written as words, when it has one.
pub struct Console<'a> {
    pub adapter: &'a str,
    pub install: &'a Install,
    pub tables: &'a VersionTables,
    /// The emulated system's height in lines.
    pub base: u32,
    pub resolution: NativeKey,
    /// `Err` is why the emulator has no aspect key, said when the profile asks for `display`.
    pub aspect: Result<AspectKey<'a>, &'a str>,
}

impl Console<'_> {
    /// What the matched profile writes: the multiplier and the aspect.
    pub fn display(self, matched: &Matched) -> ProfileEntries {
        let mut out = ProfileEntries::default();
        let tables = (self.adapter, self.install, self.tables);
        let max = scale_max(self.adapter, self.install, self.tables, &self.resolution);
        if let Some(multiplier) = render_multiplier(&mut out, tables, matched, self.base, max) {
            out.set(
                self.adapter,
                matched,
                self.resolution,
                Value::Integer(i64::from(multiplier)),
            );
        }
        match self.aspect {
            Ok(aspect) => {
                if let Some(word) =
                    crate::adapters::display::aspect(matched, aspect.native, aspect.display)
                {
                    out.set(
                        self.adapter,
                        matched,
                        aspect.key,
                        Value::String(word.to_owned()),
                    );
                }
            }
            Err(why) => out
                .warnings
                .extend(no_aspect_key(self.adapter, matched, why)),
        }
        out
    }
}

/// Which of two values the profile's aspect asks for, when it asks for one.
pub fn aspect<T>(matched: &Matched, native: T, display: T) -> Option<T> {
    match matched.aspect? {
        Aspect::Native => Some(native),
        Aspect::Display => Some(display),
    }
}

/// The warning for an adapter that has no aspect key, when the profile asks for `display`.
pub fn no_aspect_key(adapter: &str, matched: &Matched, why: &str) -> Option<String> {
    (matched.aspect == Some(Aspect::Display)).then(|| {
        format!("{adapter}: the profile asks for aspect `display` and {adapter} has no aspect key ({why})")
    })
}

/// The Switch's own display settings, in one place for the two emulators of it: the multiplier
/// counts from the height the game draws at, 1080 lines docked and 720 handheld.
pub struct Switch<'a> {
    pub adapter: &'a str,
    pub install: &'a Install,
    pub tables: &'a VersionTables,
    pub resolution: NativeKey,
    /// The largest multiplier on `resolution`, or why it is not known.
    pub max: Result<u32, String>,
    /// How the multiplier is written in the emulator's own words.
    pub resolution_value: &'a dyn Fn(u32) -> Value,
    pub aspect: AspectKey<'a>,
    pub docked: NativeKey,
    pub docked_value: &'a dyn Fn(bool) -> Value,
}

impl Switch<'_> {
    pub fn display(self, matched: &Matched) -> ProfileEntries {
        let mut out = ProfileEntries::default();
        let docked = matched.docked();
        // With the device unknown the target counts from the docked 1080 lines: the smaller
        // multiplier, which a handheld Deck still runs.
        let base = if *docked.as_ref().unwrap_or(&true) {
            1080
        } else {
            720
        };
        let tables = (self.adapter, self.install, self.tables);
        if let Some(multiplier) = render_multiplier(&mut out, tables, matched, base, self.max) {
            out.set(
                self.adapter,
                matched,
                self.resolution,
                (self.resolution_value)(multiplier),
            );
        }
        if let Some(word) = aspect(matched, self.aspect.native, self.aspect.display) {
            out.set(
                self.adapter,
                matched,
                self.aspect.key,
                Value::String(word.to_owned()),
            );
        }
        match docked {
            Ok(docked) => out.set(
                self.adapter,
                matched,
                self.docked,
                (self.docked_value)(docked),
            ),
            Err(why) => out.warn(format!(
                "{}: `{}` is left as the file holds it and the render target counts from 1080 lines, as the device is unknown ({why}); set `docked` in profile `{}` to choose",
                self.adapter, self.docked, matched.profile
            )),
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_smallest_multiplier_that_reaches_the_target_not_the_nearest() {
        // Exactly reached, then one pixel over: the next whole multiplier.
        assert_eq!(reach(1080, 1080), 1);
        assert_eq!(reach(1081, 1080), 2);
        assert_eq!(reach(1440, 1080), 2, "Switch docked at 1440p");
        assert_eq!(reach(1440, 240), 6, "PS1 at 1440p");
        assert_eq!(reach(1440, 480), 3, "GameCube at 1440p");
        assert_eq!(reach(100, 720), 1, "never below 1x");
    }

    #[test]
    fn a_multiplier_past_what_the_version_offers_is_capped_and_says_what_was_lost() {
        assert_eq!(
            capped(1440, 240, 6),
            Multiplier {
                value: 6,
                capped: None
            }
        );
        assert_eq!(
            capped(1440, 240, 5),
            Multiplier {
                value: 5,
                capped: Some((6, 5))
            }
        );
    }
}
