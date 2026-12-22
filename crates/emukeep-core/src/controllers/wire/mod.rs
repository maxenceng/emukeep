//! The pads as JSON: what the in-sandbox enumeration prints for emukeep to read back, and what the
//! cache keeps.

use super::{ConnectedPad, PadDetails, PadType, SdlGuid};
use crate::json;
use crate::json_read::{self, Json};
use crate::layout::{Face, FaceLabels};

/// `pads` as the `"pads"` array of the output.
pub(super) fn pads_json(pads: &[ConnectedPad]) -> String {
    let items: Vec<String> = pads.iter().map(pad_json).collect();
    format!("[{}]", items.join(","))
}

fn pad_json(pad: &ConnectedPad) -> String {
    format!(
        "{{\"order\":{},\"guid\":{},\"vendor\":{},\"product\":{},\"serial\":{},\"name\":{},\"type\":{},\"player_index\":{},\"mapping\":{},\"labels\":{},\"sensors\":{}}}",
        pad.order,
        json::string(&pad.guid.to_hex()),
        pad.vendor,
        pad.product,
        json::optional(pad.serial.as_deref()),
        json::string(&pad.name),
        json::string(type_id(pad.kind)),
        pad.details
            .player_index
            .map_or_else(|| "null".to_owned(), |index| index.to_string()),
        json::optional(pad.details.mapping.as_deref()),
        json::optional(pad.details.labels.map(labels_text).as_deref()),
        pad.details
            .sensors
            .map_or_else(|| "null".to_owned(), |found| found.to_string()),
    )
}

/// Face labels as four letters, south, east, west and north: `abxy` for an Xbox pad.
fn labels_text(labels: FaceLabels) -> String {
    [labels.south, labels.east, labels.west, labels.north]
        .map(|face| match face {
            Face::A => 'a',
            Face::B => 'b',
            Face::X => 'x',
            Face::Y => 'y',
        })
        .iter()
        .collect()
}

fn labels_from(text: &str) -> Option<FaceLabels> {
    let face = |letter: char| match letter {
        'a' => Some(Face::A),
        'b' => Some(Face::B),
        'x' => Some(Face::X),
        'y' => Some(Face::Y),
        _ => None,
    };
    let mut letters = text.chars().map(face);
    let labels = FaceLabels {
        south: letters.next()??,
        east: letters.next()??,
        west: letters.next()??,
        north: letters.next()??,
    };
    letters.next().is_none().then_some(labels)
}

/// What the enumeration mode prints: the library it used, as the sandbox saw its path, and the
/// pads it listed.
pub(super) fn output(library: &str, pads: &[ConnectedPad]) -> String {
    format!(
        "{{\"library\":{},\"pads\":{}}}\n",
        json::string(library),
        pads_json(pads)
    )
}

/// The library and pads of what the enumeration mode printed.
pub(super) fn read_output(text: &str) -> Result<(String, Vec<ConnectedPad>), String> {
    let root = json_read::parse(text)?;
    let library = root
        .get("library")
        .and_then(Json::as_str)
        .ok_or("the output names no library")?;
    Ok((library.to_owned(), read_pads(&root)?))
}

/// The pads of an object's `"pads"` array.
pub(super) fn read_pads(root: &Json) -> Result<Vec<ConnectedPad>, String> {
    let items = root
        .get("pads")
        .and_then(Json::as_array)
        .ok_or("there is no list of pads")?;
    items.iter().map(read_pad).collect()
}

fn read_pad(item: &Json) -> Result<ConnectedPad, String> {
    let text = |name: &str| {
        item.get(name)
            .and_then(Json::as_str)
            .ok_or_else(|| format!("a pad has no `{name}`"))
    };
    let number = |name: &str, max: i64| {
        item.get(name)
            .and_then(Json::as_i64)
            .filter(|n| (0..=max).contains(n))
            .ok_or_else(|| format!("a pad has no `{name}` in range"))
    };
    let serial = match item.get("serial") {
        Some(value) if value.is_null() => None,
        Some(value) => Some(
            value
                .as_str()
                .ok_or("a pad's `serial` is not text")?
                .to_owned(),
        ),
        None => return Err("a pad has no `serial`".to_owned()),
    };
    let kind = text("type")?;
    // What SDL says beyond who the pad is was not always written: an older cache has none.
    let optional_text = |name: &str| -> Result<Option<String>, String> {
        match item.get(name) {
            None => Ok(None),
            Some(value) if value.is_null() => Ok(None),
            Some(value) => Ok(Some(
                value
                    .as_str()
                    .ok_or_else(|| format!("a pad's `{name}` is not text"))?
                    .to_owned(),
            )),
        }
    };
    let player_index = match item.get("player_index") {
        None => None,
        Some(value) if value.is_null() => None,
        Some(value) => Some(
            value
                .as_i64()
                .and_then(|n| u32::try_from(n).ok())
                .ok_or("a pad's `player_index` is not in range")?,
        ),
    };
    let sensors = match item.get("sensors") {
        None => None,
        Some(value) if value.is_null() => None,
        Some(value) => Some(
            value
                .as_bool()
                .ok_or("a pad's `sensors` is not true or false")?,
        ),
    };
    let labels = optional_text("labels")?
        .map(|text| labels_from(&text).ok_or_else(|| format!("`{text}` are not face labels")))
        .transpose()?;
    Ok(ConnectedPad {
        order: usize::try_from(number("order", i64::from(u32::MAX))?)
            .map_err(|_| "a pad's `order` is too large".to_owned())?,
        guid: SdlGuid::parse(text("guid")?).map_err(|err| format!("a pad's `guid`: {err}"))?,
        vendor: u16::try_from(number("vendor", i64::from(u16::MAX))?)
            .map_err(|_| "a pad's `vendor` is too large".to_owned())?,
        product: u16::try_from(number("product", i64::from(u16::MAX))?)
            .map_err(|_| "a pad's `product` is too large".to_owned())?,
        serial,
        name: text("name")?.to_owned(),
        kind: type_from_id(kind).ok_or_else(|| format!("`{kind}` is not a pad type"))?,
        details: PadDetails {
            player_index,
            mapping: optional_text("mapping")?,
            labels,
            sensors,
        },
    })
}

/// Every pad type, as [`type_id`] names them.
const TYPES: [PadType; 13] = [
    PadType::Unknown,
    PadType::Standard,
    PadType::Xbox360,
    PadType::XboxOne,
    PadType::Ps3,
    PadType::Ps4,
    PadType::Ps5,
    PadType::SwitchPro,
    PadType::JoyConLeft,
    PadType::JoyConRight,
    PadType::JoyConPair,
    PadType::GameCube,
    PadType::Steam,
];

/// A pad type's stable name, as the in-sandbox output and the cache write it.
fn type_id(kind: PadType) -> &'static str {
    match kind {
        PadType::Unknown => "unknown",
        PadType::Standard => "standard",
        PadType::Xbox360 => "xbox360",
        PadType::XboxOne => "xboxone",
        PadType::Ps3 => "ps3",
        PadType::Ps4 => "ps4",
        PadType::Ps5 => "ps5",
        PadType::SwitchPro => "switch-pro",
        PadType::JoyConLeft => "joycon-left",
        PadType::JoyConRight => "joycon-right",
        PadType::JoyConPair => "joycon-pair",
        PadType::GameCube => "gamecube",
        PadType::Steam => "steam",
    }
}

/// The pad type with this [`type_id`], if there is one.
fn type_from_id(id: &str) -> Option<PadType> {
    TYPES.into_iter().find(|kind| type_id(*kind) == id)
}

#[cfg(test)]
mod tests;
