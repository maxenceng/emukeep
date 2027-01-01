pub(super) fn first_disc_of(yaml: &str, serial: &str) -> Option<String> {
    let mut taken: Vec<String> = Vec::new();
    for set in sets(yaml) {
        let mut mine: Vec<String> = Vec::new();
        for member in set {
            if !member.is_empty() && !mine.contains(&member) && !taken.contains(&member) {
                mine.push(member);
            }
        }
        if let Some(at) = mine.iter().position(|member| member == serial) {
            return (at > 0).then(|| mine.swap_remove(0));
        }
        taken.extend(mine);
    }
    None
}

fn sets(yaml: &str) -> Vec<Vec<String>> {
    let mut sets: Vec<Vec<String>> = Vec::new();
    let mut listing: Option<usize> = None;
    for line in yaml.lines() {
        let text = line.trim();
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        if indent == 0 && text.starts_with('-') {
            sets.push(Vec::new());
            listing = None;
        }
        let key = text.strip_prefix("- ").unwrap_or(text).trim_start();
        let key_indent = indent + (text.len() - key.len());
        if let Some(rest) = key.strip_prefix("serials:") {
            let rest = rest.trim();
            if rest.is_empty() {
                listing = Some(key_indent);
            } else if let Some(inline) = rest.strip_prefix('[').and_then(|r| r.strip_suffix(']'))
                && let Some(set) = sets.last_mut()
            {
                set.extend(inline.split(',').map(scalar));
            }
        } else if let Some(at) = listing {
            match text.strip_prefix('-') {
                Some(item) if indent >= at && indent > 0 => {
                    if let Some(set) = sets.last_mut() {
                        set.push(scalar(item));
                    }
                }
                _ => listing = None,
            }
        }
    }
    sets
}

fn scalar(item: &str) -> String {
    let item = item.trim();
    for quote in ['"', '\''] {
        if let Some(inner) = item.strip_prefix(quote)
            && let Some(end) = inner.find(quote)
        {
            return inner[..end].to_owned();
        }
    }
    let end = item
        .match_indices('#')
        .find(|(at, _)| *at == 0 || item.as_bytes()[at - 1] == b' ')
        .map_or(item.len(), |(at, _)| at);
    item[..end].trim().to_owned()
}

#[cfg(test)]
mod tests;
