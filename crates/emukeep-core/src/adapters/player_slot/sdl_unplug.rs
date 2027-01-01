use super as player_slot;
use super::sdl_ini::PadKind;
use crate::adapters::AdapterError;
use crate::adapters::adapter::OpenFile;
use crate::adapters::bindings::lines;
use crate::intent::Value;

const NONE: &str = "None";

const MACROS: std::ops::RangeInclusive<u8> = 1..=16;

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
