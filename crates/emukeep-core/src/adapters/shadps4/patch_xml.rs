use crate::adapters::codec::{Codec, CodecError, XmlDocument};
use crate::intent::{NativeKey, Value};

const ENABLED: &str = "isEnabled";

pub(super) fn open(file: &str, text: &str) -> Result<XmlDocument, CodecError> {
    XmlDocument::open(file, text)
}

pub(super) fn title_ids(doc: &XmlDocument) -> Result<Vec<String>, CodecError> {
    doc.texts(Some("Patch/TitleID"), "ID")
}

fn section(position: usize) -> String {
    format!("Patch/Metadata/{position}")
}

pub(super) fn names(doc: &XmlDocument) -> Result<Vec<String>, CodecError> {
    let count = doc.count(Some("Patch"), "Metadata")?;
    (0..count)
        .map(|at| Ok(doc.attribute(&section(at), "Name")?.unwrap_or_default()))
        .collect()
}

pub(super) fn enabled(doc: &XmlDocument) -> Result<Vec<String>, CodecError> {
    let count = doc.count(Some("Patch"), "Metadata")?;
    let mut found = Vec::new();
    for at in 0..count {
        if doc.attribute(&section(at), ENABLED)?.as_deref() == Some("true") {
            found.push(doc.attribute(&section(at), "Name")?.unwrap_or_default());
        }
    }
    Ok(found)
}

pub(super) fn decide(
    doc: &mut XmlDocument,
    file: &str,
    wanted: &dyn Fn(&str) -> bool,
) -> Result<(), CodecError> {
    for (at, name) in names(doc)?.iter().enumerate() {
        let key = NativeKey::new(file, Some(&section(at)), &format!("@{ENABLED}"));
        doc.set(&key, &Value::Boolean(wanted(name)))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
