use super::Serial;
use crate::adapters::codec::{CodecError, YamlValue, read_yaml};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Listing {
    pub hash: String,
    pub name: String,
    pub title: String,
    pub versions: Vec<String>,
}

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
