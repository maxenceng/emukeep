//! The pads as JSON: what the in-sandbox enumeration prints for emukeep to read back, and what the
//! cache keeps.

use super::{ConnectedPad, PadType, SdlGuid};
use crate::json;
use crate::json_read::{self, Json};

/// `pads` as the `"pads"` array of the output.
pub(super) fn pads_json(pads: &[ConnectedPad]) -> String {
    let items: Vec<String> = pads.iter().map(pad_json).collect();
    format!("[{}]", items.join(","))
}

fn pad_json(pad: &ConnectedPad) -> String {
    format!(
        "{{\"order\":{},\"guid\":{},\"vendor\":{},\"product\":{},\"serial\":{},\"name\":{},\"type\":{}}}",
        pad.order,
        json::string(&pad.guid.to_hex()),
        pad.vendor,
        pad.product,
        json::optional(pad.serial.as_deref()),
        json::string(&pad.name),
        json::string(type_id(pad.kind)),
    )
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
