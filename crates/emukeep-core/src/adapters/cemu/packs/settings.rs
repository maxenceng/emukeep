//! Cemu's list of graphic packs: `<GraphicPack>` of `settings.xml`, one `<Entry filename="...">`
//! for each pack the user has set up, with a `<Preset>` for each category they chose in:
//!
//! ```xml
//! <GraphicPack>
//!     <Entry filename="graphicPacks/downloadedGraphicPacks/BreathOfTheWild/Graphics/rules.txt">
//!         <Preset>
//!             <category>Resolution</category>
//!             <preset>1920x1080 (Full HD)</preset>
//!         </Preset>
//!     </Entry>
//! </GraphicPack>
//! ```
//!
//! A pack that has no entry is off, unless its `rules.txt` says `default = 1`; an entry is on
//! unless it has `disabled="true"` (`CemuConfig::Load`, `GraphicPack2::LoadGraphicPack`). A
//! preset with no category is a `<Preset>` with no `<category>`. Enabling a pack makes sure its
//! entry is there and on, and sets the presets named: the others keep what they hold, and so do
//! the other packs.

use std::path::{Component, Path, PathBuf};

use crate::adapters::codec::{Codec, CodecError, XmlDocument};
use crate::intent::{NativeKey, Value};
use std::collections::BTreeMap;

const FILE: &str = "settings.xml";

/// The list, under the `<content>` root Cemu reads (`CemuConfig::Load`).
const LIST: &str = "content/GraphicPack";

fn key(section: &str, name: &str) -> NativeKey {
    NativeKey::new(FILE, Some(section), name)
}

/// `path` with its `.` and `..` folded away, as Cemu compares the paths of its entries
/// (`lexically_normal`).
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

/// Whether tinyxml2 (`BoolAttribute`) reads `text` as true: a number that is not 0, or `true`.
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

/// Why `settings.xml` cannot take the pack: a refusal naming the lines, and not a codec's.
fn refuse(message: String) -> CodecError {
    CodecError::new(FILE, message)
}

/// `text`, the content of `settings.xml`, with the pack on and `presets` chosen. `filenames` are
/// the spellings of the pack's entry Cemu reads as the pack, the first being the one written when
/// there is none. A pack with two entries, which Cemu merges, is refused: which of them to edit
/// is not for emukeep to say.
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
        // The form older builds wrote, which Cemu still reads, and reads before a second entry.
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

/// Makes the entry at `entry` hold `preset` for `category`: in the first `<Preset>` Cemu reads
/// for the category, else in a new one.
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
