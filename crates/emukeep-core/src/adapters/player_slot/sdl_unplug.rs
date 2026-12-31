//! Unplugging a PCSX2 or DuckStation player whose pad is gone: `Type = None` in `[PadN]`, which is
//! both emulators' own default for player 2. A game sees the controller of a `Type` whether its
//! pad is there or not.

use super as player_slot;
use crate::adapters::AdapterError;
use crate::adapters::adapter::OpenFile;
use crate::adapters::bindings::lines;
use crate::intent::Value;

const NONE: &str = "None";

/// Unplugs the player in `slot`, when the pad section has a controller and is set to an SDL pad
/// alone. Whether it was.
pub(in crate::adapters) fn unplug(file: &mut OpenFile, slot: usize) -> Result<bool, AdapterError> {
    let section = format!("Pad{}", slot + 1);
    let kind = file
        .codec
        .get(&player_slot::key_of(file, Some(&section), "Type"))?;
    match kind {
        Some(Value::String(kind)) if kind != NONE => {}
        _ => return Ok(false),
    }
    if !is_a_pads(file.codec.render(), &section) {
        return Ok(false);
    }
    player_slot::put(file, &section, "Type", Value::String(NONE.to_owned()))?;
    Ok(true)
}

/// Whether `section` binds an SDL pad and no other device. Every key counts, whatever its name: a
/// light gun or a mouse has bindings of its own, and choosing one in the emulator keeps the lines
/// of the pad that was there. A binding is `<device>/<input>`, several of them in a chord joined
/// with `&`; a path has a `/` too and leaves the player alone.
fn is_a_pads(text: &str, section: &str) -> bool {
    let mut bound = false;
    for line in lines(text.as_bytes()) {
        if !line.section.eq_ignore_ascii_case(section) {
            continue;
        }
        for input in text[line.value].split('&').map(str::trim) {
            if input.starts_with("SDL-") {
                bound = true;
            } else if input.contains('/') {
                return false;
            }
        }
    }
    bound
}
