//! Unplugging a PCSX2 or DuckStation player whose pad is gone: `Type = None` in `[PadN]`, which is
//! both emulators' own default for player 2. A game sees the controller of a `Type` whether its
//! pad is there or not.

use super as player_slot;
use super::sdl_ini::PadKind;
use crate::adapters::AdapterError;
use crate::adapters::adapter::OpenFile;
use crate::adapters::bindings::lines;
use crate::intent::Value;

const NONE: &str = "None";

/// The macro buttons both emulators have, which bind like a button.
const MACROS: std::ops::RangeInclusive<u8> = 1..=16;

/// Unplugs the player in `slot`, when the pad section has a controller and is set to an SDL pad
/// alone. Whether it was. `bindings` are the keys the controller of `kind` binds.
pub(in crate::adapters) fn unplug(
    file: &mut OpenFile,
    slot: usize,
    kind: &PadKind,
    bindings: &[&str],
) -> Result<bool, AdapterError> {
    let section = format!("Pad{}", slot + 1);
    let held = file
        .codec
        .get(&player_slot::key_of(file, Some(&section), "Type"))?;
    let Some(Value::String(held)) = held.filter(|held| *held != Value::String(NONE.to_owned()))
    else {
        return Ok(false);
    };
    // The controller reads its own bindings alone, whatever another one left in the section. Of
    // another type the bindings are not known, and every key counts.
    let macros = MACROS.map(|n| format!("Macro{n}")).collect::<Vec<_>>();
    let reads = |key: &str| {
        held != kind.pad_type
            || bindings.iter().any(|name| key.eq_ignore_ascii_case(name))
            || macros.iter().any(|name| key.eq_ignore_ascii_case(name))
    };
    if !is_a_pads(file.codec.render(), &section, &reads) {
        return Ok(false);
    }
    player_slot::put(file, &section, "Type", Value::String(NONE.to_owned()))?;
    Ok(true)
}

/// Whether `section` binds an SDL pad and no other device, by the keys the controller `reads`. A
/// light gun or a mouse has bindings of its own, and choosing one in the emulator keeps the lines
/// of the pad that was there. A binding is `<device>/<input>`, several of them in a chord joined
/// with `&`; a path has a `/` too and leaves the player alone.
fn is_a_pads(text: &str, section: &str, reads: &dyn Fn(&str) -> bool) -> bool {
    let mut bound = false;
    for line in lines(text.as_bytes()) {
        if !line.section.eq_ignore_ascii_case(section) || !reads(&line.key) {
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
