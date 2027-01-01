use std::path::{Component, Path, PathBuf};

use crate::adapters::codec::{Codec, CodecError, XmlDocument};
use crate::intent::{NativeKey, Value};
use std::collections::BTreeMap;

const FILE: &str = "settings.xml";

const LIST: &str = "content/GraphicPack";

fn key(section: &str, name: &str) -> NativeKey {
    NativeKey::new(FILE, Some(section), name)
}

fn normal(path: &str) -> PathBuf {
    let mut kept = PathBuf::new();
    for part in Path::new(path).components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                kept.pop();
            }
            other => kept.push(other),
        }
    }
    kept
}

fn is_true(text: &str) -> bool {
    let text = text.trim_start();
    let digits: String = text
        .strip_prefix(['+', '-'])
        .unwrap_or(text)
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    if digits.is_empty() {
        matches!(text, "true" | "True" | "TRUE")
    } else {
        digits.chars().any(|digit| digit != '0')
    }
}

fn refuse(message: String) -> CodecError {
    CodecError::new(FILE, message)
}

pub(in crate::adapters::cemu) fn enable(
    text: &str,
    filenames: &[String],
    presets: &BTreeMap<String, String>,
) -> Result<String, CodecError> {
    let mut doc = XmlDocument::open(FILE, text)?;
    if doc.count(None, "content")? != 1 {
        return Err(refuse(
            "has no single <content> element, which Cemu reads its settings from".to_owned(),
        ));
    }
    let wanted: Vec<PathBuf> = filenames.iter().map(|name| normal(name)).collect();
    let entries = doc.count(Some(LIST), "Entry")?;
    let mut found = Vec::new();
    for index in 0..entries {
        let entry = key(&format!("{LIST}/Entry/{index}"), "@filename");
        if doc
            .text(&entry)?
            .is_some_and(|name| wanted.contains(&normal(&name)))
        {
            found.push(index);
        }
        let old = key(&format!("{LIST}/Entry/{index}"), "filename");
        if doc
            .text(&old)?
            .is_some_and(|name| wanted.contains(&normal(&name)))
        {
            return Err(refuse(format!(
                "lists the pack in the form older Cemu builds wrote (entry {} of its graphic packs): start and close Cemu once, so it saves the list in its current form",
                index + 1
            )));
        }
    }
    if found.len() > 1 {
        return Err(refuse(format!(
            "lists the pack {} times (entries {} of its graphic packs): edit it by hand to keep one",
            found.len(),
            found
                .iter()
                .map(|index| (index + 1).to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    let index = found.first().copied().unwrap_or(entries);
    let entry = format!("{LIST}/Entry/{index}");
    match found.first() {
        None => doc.set(
            &key(&entry, "@filename"),
            &Value::String(filenames[0].clone()),
        )?,
        Some(_) => {
            let disabled = key(&entry, "@disabled");
            if doc.text(&disabled)?.is_some_and(|text| is_true(&text)) {
                doc.unset(&disabled)?;
            }
        }
    }
    for (category, preset) in presets {
        choose(&mut doc, &entry, category, preset)?;
    }
    Ok(doc.render().to_owned())
}

fn choose(
    doc: &mut XmlDocument,
    entry: &str,
    category: &str,
    preset: &str,
) -> Result<(), CodecError> {
    let count = doc.count(Some(entry), "Preset")?;
    let mut at = count;
    for index in 0..count {
        let held = doc
            .text(&key(&format!("{entry}/Preset/{index}"), "category"))?
            .unwrap_or_default();
        if held == category {
            at = index;
            break;
        }
    }
    let section = format!("{entry}/Preset/{at}");
    if at == count && !category.is_empty() {
        doc.set(
            &key(&section, "category"),
            &Value::String(category.to_owned()),
        )?;
    }
    doc.set(&key(&section, "preset"), &Value::String(preset.to_owned()))
}
