use std::path::PathBuf;

use super::adapter::Install;
use super::version::{Lookup, VersionTables};
use crate::display::Matched;
use crate::intent::{Aspect, NativeEntry, NativeKey, Place, RenderTarget, Setting, Value};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProfileEntries {
    pub entries: Vec<NativeEntry>,
    pub warnings: Vec<String>,
}

impl ProfileEntries {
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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PackPresets {
    pub presets: std::collections::BTreeMap<String, String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Height {
    NotAsked,
    Wanted(u32),
    Unknown(String),
}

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

pub fn reach(height: u32, base: u32) -> u32 {
    height.div_ceil(base).max(1)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Multiplier {
    pub value: u32,
    pub capped: Option<(u32, u32)>,
}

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

pub struct AspectKey<'a> {
    pub key: NativeKey,
    pub native: &'a str,
    pub display: &'a str,
}

pub struct Console<'a> {
    pub adapter: &'a str,
    pub install: &'a Install,
    pub tables: &'a VersionTables,
    pub base: u32,
    pub resolution: NativeKey,
    pub aspect: Result<AspectKey<'a>, &'a str>,
}

impl Console<'_> {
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

pub fn aspect<T>(matched: &Matched, native: T, display: T) -> Option<T> {
    match matched.aspect? {
        Aspect::Native => Some(native),
        Aspect::Display => Some(display),
    }
}

pub fn no_aspect_key(adapter: &str, matched: &Matched, why: &str) -> Option<String> {
    (matched.aspect == Some(Aspect::Display)).then(|| {
        format!("{adapter}: the profile asks for aspect `display` and {adapter} has no aspect key ({why})")
    })
}

pub struct Switch<'a> {
    pub adapter: &'a str,
    pub install: &'a Install,
    pub tables: &'a VersionTables,
    pub resolution: NativeKey,
    pub max: Result<u32, String>,
    pub resolution_value: &'a dyn Fn(u32) -> Value,
    pub aspect: AspectKey<'a>,
    pub docked: NativeKey,
    pub docked_value: &'a dyn Fn(bool) -> Value,
}

impl Switch<'_> {
    pub fn display(self, matched: &Matched) -> ProfileEntries {
        let mut out = ProfileEntries::default();
        let docked = matched.docked();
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
