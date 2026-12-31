//! Unplugging a PCSX2 or DuckStation player whose pad is gone: `Type = None` in `[PadN]`, which is
//! both emulators' own default for player 2. A game sees the controller of a `Type` whether its
//! pad is there or not.

use super as player_slot;
use crate::adapters::AdapterError;
use crate::adapters::adapter::OpenFile;
use crate::intent::Value;

const NONE: &str = "None";

/// The macro buttons both emulators have, which bind like a button.
const MACROS: std::ops::RangeInclusive<u8> = 1..=16;

/// Unplugs the player in `slot`, when the pad section has a controller and every one of its
/// `bindings` that is set, at least one of them, is an SDL pad's. Whether it was.
pub(in crate::adapters) fn unplug(
    file: &mut OpenFile,
    slot: usize,
    bindings: &[&str],
) -> Result<bool, AdapterError> {
    let section = format!("Pad{}", slot + 1);
    let kind = file
        .codec
        .get(&player_slot::key_of(file, Some(&section), "Type"))?;
    match kind {
        Some(Value::String(kind)) if kind != NONE => {}
        _ => return Ok(false),
    }
    let macros = MACROS.map(|n| format!("Macro{n}"));
    let keys = bindings.iter().copied().map(str::to_owned).chain(macros);
    let mut bound = false;
    for key in keys {
        let at = player_slot::key_of(file, Some(&section), &key);
        for value in file.codec.get_all(&at)? {
            let value = player_slot::text(&value);
            if value.is_empty() {
                continue;
            }
            // A chord is several inputs joined with `&`.
            if !value
                .split('&')
                .all(|input| input.trim().starts_with("SDL-"))
            {
                return Ok(false);
            }
            bound = true;
        }
    }
    if bound {
        player_slot::put(file, &section, "Type", Value::String(NONE.to_owned()))?;
    }
    Ok(bound)
}
