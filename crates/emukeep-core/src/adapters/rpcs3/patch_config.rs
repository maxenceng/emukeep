//! RPCS3's `patch_config.yml`: which patches are on, as hash → patch name → game title → serial →
//! app version → `Enabled: true` (RPCS3 also reads a bare `true` where `Enabled:` goes, the way
//! it once kept it). Boot never rewrites it, so what is written here is what the next boot
//! applies.
//!
//! The intent decides a game's whole set: the patches it names are turned on, and every other
//! patch of that game that is on is turned off. A patch never turned on has no entry, and none is
//! written to say it is off; an entry that turned off keeps its `Configurable Values`.

use super::Serial;
use super::patch_file::Listing;
use crate::adapters::codec::{Codec, CodecError, YamlValue, read_yaml, section_of};
use crate::intent::{NativeKey, Value};

/// The logical file's name, for messages and keys.
pub(super) const FILE: &str = "patch_config.yml";

/// One patch of one game at one app version: the path an entry of `patch_config.yml` has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Chain {
    pub hash: String,
    pub name: String,
    pub title: String,
    pub version: String,
}

impl Chain {
    /// The chains a listing stands for: one for each app version it lists.
    pub fn of(listing: &Listing) -> Vec<Self> {
        listing
            .versions
            .iter()
            .map(|version| Self {
                hash: listing.hash.clone(),
                name: listing.name.clone(),
                title: listing.title.clone(),
                version: version.clone(),
            })
            .collect()
    }

    fn section(&self, serial: &Serial, version: bool) -> String {
        let mut names = vec![self.hash.as_str(), &self.name, &self.title, serial.as_str()];
        if version {
            names.push(&self.version);
        }
        section_of(&names)
    }
}

/// Whether a value of `patch_config.yml` reads as on, as yaml-cpp reads a boolean.
fn on(value: &YamlValue) -> bool {
    matches!(
        value.text(),
        Some("true" | "True" | "TRUE" | "yes" | "Yes" | "YES" | "on" | "On" | "ON" | "y" | "Y")
    )
}

/// The patches of `serial` the file `text` holds, each with whether it is on and whether it is
/// kept in the older form, a bare boolean.
fn held(text: &str, serial: &Serial) -> Result<Vec<(Chain, bool, bool)>, CodecError> {
    let document = read_yaml(FILE, text, &[])?;
    let mut found = Vec::new();
    for (hash, names) in document.entries() {
        for (name, titles) in names.entries() {
            for (title, serials) in titles.entries() {
                let Some(versions) = serials.get(serial.as_str()) else {
                    continue;
                };
                for (version, state) in versions.entries() {
                    let bare = state.text().is_some();
                    let enabled = if bare {
                        on(state)
                    } else {
                        state.get("Enabled").is_some_and(on)
                    };
                    found.push((
                        Chain {
                            hash: hash.clone(),
                            name: name.clone(),
                            title: title.clone(),
                            version: version.clone(),
                        },
                        enabled,
                        bare,
                    ));
                }
            }
        }
    }
    Ok(found)
}

/// Makes `config`, the codec of `patch_config.yml`, hold exactly the patches `wanted` on for
/// `serial` among that game's patches: each is written on, and each other one that is on is
/// written off.
pub(super) fn start(
    config: &mut dyn Codec,
    serial: &Serial,
    wanted: &[Chain],
) -> Result<(), CodecError> {
    let before = held(config.render(), serial)?;
    for (chain, enabled, bare) in &before {
        if *enabled && !wanted.contains(chain) {
            write(config, serial, chain, *bare, false)?;
        }
    }
    turn_on(config, serial, wanted, &before)
}

/// Writes the patches `wanted` on for `serial` and leaves every other patch as it is: what an
/// earlier name of the same game turned on stays on.
pub(super) fn add(
    config: &mut dyn Codec,
    serial: &Serial,
    wanted: &[Chain],
) -> Result<(), CodecError> {
    let before = held(config.render(), serial)?;
    turn_on(config, serial, wanted, &before)
}

fn turn_on(
    config: &mut dyn Codec,
    serial: &Serial,
    wanted: &[Chain],
    before: &[(Chain, bool, bool)],
) -> Result<(), CodecError> {
    for chain in wanted {
        let bare = before
            .iter()
            .any(|(known, _, bare)| known == chain && *bare);
        write(config, serial, chain, bare, true)?;
    }
    Ok(())
}

fn write(
    config: &mut dyn Codec,
    serial: &Serial,
    chain: &Chain,
    bare: bool,
    on: bool,
) -> Result<(), CodecError> {
    let key = if bare {
        NativeKey::new(FILE, Some(&chain.section(serial, false)), &chain.version)
    } else {
        NativeKey::new(FILE, Some(&chain.section(serial, true)), "Enabled")
    };
    config.set(&key, &Value::Boolean(on))
}

#[cfg(test)]
mod tests;
