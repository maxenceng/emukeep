//! Which games are discs of one set, as DuckStation's `resources/discsets.yaml` says
//! (`GameDatabase::ParseYamlDiscSetEntry`). DuckStation keeps a set's settings in the file of its
//! first disc, so a later disc has no file of its own unless the first disc's says otherwise.
//!
//! The file is a list of sets, each a `name` and a `serials` list in the order of the discs. The
//! source drops from a set a serial that is empty, listed twice, or already in an earlier set, and
//! one the game database lacks; the last of these is not known here, so a first disc the database
//! does not have is taken for the first.

/// The serial of the first disc of the set `serial` is a later disc of; `None` when `serial` is
/// the first disc of its set, or in none.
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

/// The serials of each set, as listed. Only the shape the file is written in is read: a list of
/// sets at the left margin, and under each a `serials:` key with one `- serial` line per disc,
/// which may be quoted and may be followed by a comment, or a `[A, B]` list on the key's line.
fn sets(yaml: &str) -> Vec<Vec<String>> {
    let mut sets: Vec<Vec<String>> = Vec::new();
    // The indent of the `serials:` key whose list is being read.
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
        // The first key of a set is on its `- ` line: `- serials:` is as good as `serials:`.
        let key = text.strip_prefix("- ").unwrap_or(text).trim_start();
        let key_indent = indent + (text.len() - key.len());
        if let Some(rest) = key.strip_prefix("serials:") {
            let rest = rest.trim();
            if rest.is_empty() {
                listing = Some(key_indent);
            } else if let Some(inline) = rest.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
                // `serials: [A, B]`, which YAML allows for a list.
                if let Some(set) = sets.last_mut() {
                    set.extend(inline.split(',').map(scalar));
                }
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

/// A plain or quoted scalar of a list item: without the comment after it or its quotes.
fn scalar(item: &str) -> String {
    let item = item.trim();
    for quote in ['"', '\''] {
        if let Some(inner) = item.strip_prefix(quote)
            && let Some(end) = inner.find(quote)
        {
            return inner[..end].to_owned();
        }
    }
    // A comment starts at a `#` that follows a space.
    let end = item
        .match_indices('#')
        .find(|(at, _)| *at == 0 || item.as_bytes()[at - 1] == b' ')
        .map_or(item.len(), |(at, _)| at);
    item[..end].trim().to_owned()
}

#[cfg(test)]
mod tests;
