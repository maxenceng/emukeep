//! The input devices that are connected, read from sysfs without SDL.
//!
//! Enumerating pads loads SDL and starts it, which is the slow part; what the cache needs is only
//! to know whether the pads are the same as when it last did. The kernel lists every input device
//! under `/sys/class/input`; the ones that are pads are those with a joydev node or a pad's
//! buttons.

use std::fs;
use std::path::Path;

/// `BTN_JOYSTICK` and `BTN_GAMEPAD` (`BTN_SOUTH`): a joystick or a pad has one of them.
const PAD_BUTTONS: [usize; 2] = [0x120, 0x130];

/// What the pads connected under `sys` (`/sys`) look like: one line each, by number, with its
/// bus, vendor, product, version, serial and name; empty when there are none. `None` when the
/// kernel's list cannot be read, so nothing can be said of the pads.
pub fn fingerprint(sys: &Path) -> Option<String> {
    let entries = fs::read_dir(sys.join("class/input")).ok()?;
    let mut devices: Vec<(u32, String)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let number = name.strip_prefix("input")?.parse().ok()?;
            Some((number, line(&entry.path(), &name)?))
        })
        .collect();
    devices.sort();
    Some(
        devices
            .into_iter()
            .map(|(_, line)| line)
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

/// The line of the device at `dir` when it is a pad; `None` when it is not or cannot be read.
fn line(dir: &Path, name: &str) -> Option<String> {
    let read = |relative: &str| {
        fs::read_to_string(dir.join(relative))
            .map(|text| text.trim().to_owned())
            .unwrap_or_default()
    };
    let has_joydev = fs::read_dir(dir).ok()?.filter_map(Result::ok).any(|entry| {
        entry.file_name().to_str().is_some_and(|name| {
            name.starts_with("js") && name[2..].bytes().all(|b| b.is_ascii_digit())
        })
    });
    let keys = read("capabilities/key");
    if !has_joydev && !PAD_BUTTONS.iter().any(|code| has_key(&keys, *code)) {
        return None;
    }
    Some(format!(
        "{name} bus={} vendor={} product={} version={} serial={} name={}",
        read("id/bustype"),
        read("id/vendor"),
        read("id/product"),
        read("id/version"),
        read("uniq"),
        read("name"),
    ))
}

/// Whether the key `code` is in a `capabilities/key` bitmap: hexadecimal words of 64 bits, the
/// highest first, as the kernel prints them.
fn has_key(bitmap: &str, code: usize) -> bool {
    let words: Vec<&str> = bitmap.split_whitespace().collect();
    let Some(word) = words.len().checked_sub(code / 64 + 1).map(|at| words[at]) else {
        return false;
    };
    u64::from_str_radix(word, 16).is_ok_and(|bits| bits >> (code % 64) & 1 == 1)
}

#[cfg(test)]
mod tests;
