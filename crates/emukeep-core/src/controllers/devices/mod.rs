use std::fs;
use std::path::Path;

const PAD_BUTTONS: [usize; 2] = [0x120, 0x130];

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

fn has_key(bitmap: &str, code: usize) -> bool {
    let words: Vec<&str> = bitmap.split_whitespace().collect();
    let Some(word) = words.len().checked_sub(code / 64 + 1).map(|at| words[at]) else {
        return false;
    };
    u64::from_str_radix(word, 16).is_ok_and(|bits| bits >> (code % 64) & 1 == 1)
}

#[cfg(test)]
mod tests;
