//! A patch file of shadPS4's patch repository: `<Patch>` holds a `<TitleID>` list of the serials
//! the file is for and a `<Metadata>` for each patch, which shadPS4 applies when its `isEnabled`
//! attribute is `true` (and not otherwise, including when the attribute is missing).
//!
//! Editing sets only that attribute, through the XML codec, so the attributes laid out over
//! several lines, the tabs and the spaces after them stay as the file has them.

use crate::adapters::codec::{Codec, CodecError, XmlDocument};
use crate::intent::{NativeKey, Value};

/// The attribute that turns a patch on.
const ENABLED: &str = "isEnabled";

/// The file `text` called `file` in a message, opened.
pub(super) fn open(file: &str, text: &str) -> Result<XmlDocument, CodecError> {
    XmlDocument::open(file, text)
}

/// The serials of the file's `<TitleID>` list.
pub(super) fn title_ids(doc: &XmlDocument) -> Result<Vec<String>, CodecError> {
    doc.texts(Some("Patch/TitleID"), "ID")
}

fn section(position: usize) -> String {
    format!("Patch/Metadata/{position}")
}

/// The `Name` of each `<Metadata>`, in file order (empty for one that has none).
pub(super) fn names(doc: &XmlDocument) -> Result<Vec<String>, CodecError> {
    let count = doc.count(Some("Patch"), "Metadata")?;
    (0..count)
        .map(|at| Ok(doc.attribute(&section(at), "Name")?.unwrap_or_default()))
        .collect()
}

/// The names of the patches shadPS4 would apply: those whose `isEnabled` is `true`.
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

/// Makes each `<Metadata>` whose name `wanted` says `true` for hold `isEnabled="true"`, and every
/// other one `isEnabled="false"`.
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

/// Makes the `<Metadata>` called `name` hold `isEnabled="true"` and leaves every other one as it
/// is.
pub(super) fn turn_on(doc: &mut XmlDocument, file: &str, name: &str) -> Result<(), CodecError> {
    for (at, held) in names(doc)?.iter().enumerate() {
        if held == name {
            let key = NativeKey::new(file, Some(&section(at)), &format!("@{ENABLED}"));
            doc.set(&key, &Value::Boolean(true))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
