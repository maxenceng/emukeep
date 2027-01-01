use super::StoredId;
use super::ini::lines;
use super::scan::Occurrence;

pub(crate) fn scan(bytes: &[u8], active: bool) -> Vec<Occurrence> {
    let mut found = Vec::new();
    let lines = lines(bytes);
    let unplugged: Vec<String> = lines
        .iter()
        .filter(|line| {
            line.key.eq_ignore_ascii_case("Type") && &bytes[line.value.clone()] == b"None"
        })
        .map(|line| line.section.to_ascii_lowercase())
        .collect();
    for line in &lines {
        let section = line.section.to_ascii_lowercase();
        let Some(Ok(player @ 1..=8)) = section.strip_prefix("pad").map(str::parse::<usize>) else {
            continue;
        };
        let value = String::from_utf8_lossy(&bytes[line.value.clone()]).into_owned();
        for token in value.split('&') {
            let Some(index) = index_of(token.trim()) else {
                continue;
            };
            found.push(Occurrence {
                place: format!("[{}]", line.section),
                slot: active.then_some(player - 1),
                id: StoredId::Index(index),
                written: format!("SDL-{index}"),
                spans: Vec::new(),
                unplugged: active && unplugged.contains(&section),
            });
        }
    }
    found
}

fn index_of(token: &str) -> Option<usize> {
    let (device, _) = token.strip_prefix("SDL-")?.split_once('/')?;
    device.parse().ok()
}

pub(crate) fn read(install: &crate::adapters::Install, config: &str) -> super::Bindings {
    let mut all = super::Bindings::default();
    for (name, path) in &install.files {
        let active = name == config;
        if !active && !name.starts_with("inputprofiles/") {
            continue;
        }
        let found = super::read_all(std::slice::from_ref(path), &|bytes| Ok(scan(bytes, active)));
        all.found.extend(found.found);
        all.unreadable.extend(found.unreadable);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_player_of_a_pad_set_to_none_is_unplugged_in_the_active_config_alone() {
        let text = b"[Pad1]\nType = DualShock2\nCross = SDL-0/FaceSouth\n[Pad2]\nType = None\nCross = SDL-1/FaceSouth\n";
        let unplugged = |active| {
            scan(text, active)
                .iter()
                .map(|found| found.unplugged)
                .collect::<Vec<_>>()
        };

        assert_eq!(unplugged(true), [false, true]);
        assert_eq!(unplugged(false), [false, false]);
    }
}
