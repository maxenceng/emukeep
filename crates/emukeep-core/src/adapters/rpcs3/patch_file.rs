//! What a patch file of RPCS3's says of the games it patches: `patch.yml` (the one RPCS3 downloads),
//! `imported_patch.yml` (the one it imports) and `<serial>_patch.yml` (one of the user's).
//!
//! Each file is a map of a patch's hash to its patches by name, and each patch lists the games it
//! is for as title → serial → the app versions it is for (`Games:`), as RPCS3's `bin_patch`
//! reads them. Everything else (the lines to patch, notes, authors, the `Anchors:` the file keeps
//! its repeated text in) is not what turning a patch on needs, and is read for its syntax only.

use super::Serial;
use crate::adapters::codec::{CodecError, YamlValue, read_yaml};

/// One patch of a file, as it is listed for one game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Listing {
    /// The hash of what the patch is applied to (`PPU-…`, `SPU-…`, `PRX-…`, `OVL-…`).
    pub hash: String,
    /// The patch's name, which is what the intent enables.
    pub name: String,
    /// The game's title, as this patch lists it.
    pub title: String,
    /// The app versions the patch is for.
    pub versions: Vec<String>,
}

/// Every patch of the file `text` (called `file` in a message) that lists the game `serial`,
/// in file order. The file's first unreadable line is the error.
pub(super) fn listings(
    file: &str,
    text: &str,
    serial: &Serial,
) -> Result<Vec<Listing>, CodecError> {
    let document = read_yaml(file, text, &["Patch", "Notes"])?;
    let mut found = Vec::new();
    for (hash, patches) in document.entries() {
        if hash == "Version" || hash == "Anchors" {
            continue;
        }
        for (name, patch) in patches.entries() {
            let Some(games) = patch.get("Games") else {
                continue;
            };
            for (title, serials) in games.entries() {
                if let Some(versions) = serials.get(serial.as_str()) {
                    found.push(Listing {
                        hash: hash.clone(),
                        name: name.clone(),
                        title: title.clone(),
                        versions: versions
                            .items()
                            .iter()
                            .filter_map(YamlValue::text)
                            .map(str::to_owned)
                            .collect(),
                    });
                }
            }
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests;
