//! Azahar's cheat file, `cheats/<TITLEID>.txt`: read the way `GatewayCheat::LoadFile` reads it
//! (`core/cheats/gateway_cheat.cpp`), and edited by lines so the rest of the file stays as it is.
//!
//! A line starting with `[` begins a cheat and names it, dropping the line's first and last
//! character; a line starting with `*` is a comment, and `*citra_enabled` is the marker that
//! turns the cheat it is under on; the other lines are the cheat's code. Spaces around a line and
//! NUL bytes in it do not count. A name with no code line below it is no cheat, and a marker
//! under it carries over to the next cheat that has code, as the reader keeps its flag until it
//! stores one.

/// The line that turns a cheat on, as Azahar writes it.
const MARKER: &str = "*citra_enabled";

/// One cheat of a file, as the reader sees it.
#[derive(Debug, PartialEq, Eq)]
struct Cheat {
    name: String,
    /// The index of the line that names it; `None` for code that comes before any name.
    header: Option<usize>,
    enabled: bool,
}

/// A line as the reader sees it: without NULs, and without the spaces around it.
fn read(line: &str) -> String {
    let text: String = line.chars().filter(|&c| c != '\0').collect();
    text.trim_matches([' ', '\t', '\r', '\n']).to_owned()
}

/// What the reader makes of a name line: everything between its first and last character.
fn name_of(line: &str) -> String {
    let mut chars = line.chars();
    chars.next();
    chars.next_back();
    chars.as_str().to_owned()
}

fn cheats(text: &str) -> Vec<Cheat> {
    let mut found = Vec::new();
    let (mut name, mut header) = (String::new(), None);
    let (mut has_code, mut enabled) = (false, false);
    for (index, raw) in text.split_inclusive('\n').enumerate() {
        let line = read(raw);
        if line.chars().count() >= 2 && line.starts_with('[') {
            if has_code {
                found.push(Cheat {
                    name: std::mem::take(&mut name),
                    header,
                    enabled,
                });
                enabled = false;
            }
            name = name_of(&line);
            header = Some(index);
            has_code = false;
        } else if line.starts_with('*') {
            enabled |= line == MARKER;
        } else if !line.is_empty() {
            has_code = true;
        }
    }
    if has_code {
        found.push(Cheat {
            name,
            header,
            enabled,
        });
    }
    found
}

/// `text` with every marker line taken out: no cheat is on.
pub(super) fn all_off(text: &str) -> String {
    text.split_inclusive('\n')
        .filter(|line| read(line) != MARKER)
        .collect()
}

/// `text` with the cheats called `name` turned on, each by a marker line right under its name, as
/// Azahar writes it, in the line ending the name line has. A cheat that is on already, and every
/// other line, is left as it is. `None` when the file has no cheat of that name.
pub(super) fn enable(text: &str, name: &str) -> Option<String> {
    let cheats = cheats(text);
    let named: Vec<&Cheat> = cheats
        .iter()
        .filter(|cheat| cheat.header.is_some() && cheat.name == name)
        .collect();
    if named.is_empty() {
        return None;
    }
    let to_turn_on: Vec<usize> = named
        .iter()
        .filter(|cheat| !cheat.enabled)
        .filter_map(|cheat| cheat.header)
        .collect();
    let mut out = String::with_capacity(text.len() + to_turn_on.len() * (MARKER.len() + 2));
    for (index, line) in text.split_inclusive('\n').enumerate() {
        out.push_str(line);
        if to_turn_on.contains(&index) {
            let ending = if line.ends_with("\r\n") { "\r\n" } else { "\n" };
            if !line.ends_with('\n') {
                out.push_str(ending);
            }
            out.push_str(MARKER);
            out.push_str(ending);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "[Infinite health]\n*Keeps the hearts full\n01234567 89ABCDEF\n\n[Moon jump]\n*citra_enabled\nAAAAAAAA BBBBBBBB\n";

    #[test]
    fn a_name_line_starts_a_cheat_and_the_marker_under_it_turns_it_on() {
        assert_eq!(
            cheats(FILE),
            [
                Cheat {
                    name: "Infinite health".into(),
                    header: Some(0),
                    enabled: false
                },
                Cheat {
                    name: "Moon jump".into(),
                    header: Some(4),
                    enabled: true
                },
            ]
        );
        assert!(enable(FILE, "Moon jump").is_some());
        assert!(enable(FILE, "Moon").is_none());
        assert!(enable(FILE, "").is_none());
    }

    #[test]
    fn spaces_and_nuls_do_not_count_and_a_name_with_no_code_is_no_cheat() {
        let text = "  [Odd]\r\n \t*citra_enabled \r\n0123 4567\r\n[Empty]\r\n[Last]\n99\n";
        let found = cheats(text);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].name, "Odd");
        assert!(found[0].enabled);
        assert_eq!(found[1].name, "Last");
        assert!(!found[1].enabled);
        assert!(enable(text, "Empty").is_none());
        assert_eq!(cheats("[A\0]\n1\n")[0].name, "A");
    }

    #[test]
    fn enabling_adds_the_marker_under_the_name_and_leaves_the_rest_alone() {
        assert_eq!(
            enable(FILE, "Infinite health").as_deref(),
            Some(
                "[Infinite health]\n*citra_enabled\n*Keeps the hearts full\n01234567 89ABCDEF\n\n[Moon jump]\n*citra_enabled\nAAAAAAAA BBBBBBBB\n"
            )
        );
    }

    #[test]
    fn enabling_a_cheat_that_is_on_changes_nothing_and_an_unknown_name_is_none() {
        assert_eq!(enable(FILE, "Moon jump").as_deref(), Some(FILE));
        assert_eq!(enable(FILE, "Fly"), None);
        assert_eq!(enable("", "Fly"), None);
    }

    #[test]
    fn the_marker_takes_the_line_ending_of_the_name_line() {
        assert_eq!(
            enable("[A]\r\n12\r\n", "A").as_deref(),
            Some("[A]\r\n*citra_enabled\r\n12\r\n")
        );
    }

    #[test]
    fn every_cheat_of_a_name_is_turned_on() {
        assert_eq!(
            enable("[A]\n1\n[A]\n2\n", "A").as_deref(),
            Some("[A]\n*citra_enabled\n1\n[A]\n*citra_enabled\n2\n")
        );
    }

    #[test]
    fn all_off_takes_out_every_marker_and_only_those() {
        assert_eq!(
            all_off(FILE),
            "[Infinite health]\n*Keeps the hearts full\n01234567 89ABCDEF\n\n[Moon jump]\nAAAAAAAA BBBBBBBB\n"
        );
        assert_eq!(all_off("[A]\r\n  *citra_enabled \r\n1"), "[A]\r\n1");
    }
}
