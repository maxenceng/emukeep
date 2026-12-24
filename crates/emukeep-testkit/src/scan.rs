/// The calls that set or read a file's mode; only the last argument of a call is the mode.
const MODE_CALLS: [&str; 3] = ["from_mode(", "set_mode(", ".mode("];

/// Finds every call in `source` that sets or reads a file mode other than a literal without an
/// execute bit, as `(line, call text)`.
///
/// A mode with an execute bit, or one that is not a literal (`from_mode(mode)`), is flagged:
/// through the permissions API, test code makes a file executable only with `write_executable`,
/// which writes it from a child process. Other routes (running `chmod`, copying an executable)
/// are not seen. Reading a mode (`.mode()`, no argument) is not flagged.
pub fn executable_modes(source: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    for (start, call) in MODE_CALLS
        .iter()
        .flat_map(|call| source.match_indices(call).map(move |(at, _)| (at, *call)))
    {
        let args_at = start + call.len();
        let args = call_arguments(&source[args_at..]);
        let mode = args
            .trim()
            .trim_end_matches(',')
            .rsplit(',')
            .next()
            .unwrap_or_default()
            .trim();
        if mode.is_empty() || is_plain_mode(mode) {
            continue;
        }
        let line = source[..start].matches('\n').count() + 1;
        found.push((line, format!("{}{args})", call.trim_start_matches('.'))));
    }
    found.sort();
    found
}

/// The text up to the parenthesis that closes a call whose opening one was just consumed.
fn call_arguments(rest: &str) -> &str {
    let mut depth = 1usize;
    for (at, c) in rest.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return &rest[..at];
                }
            }
            _ => {}
        }
    }
    rest
}

/// An octal literal (`0o644`, `0o000_u32`) whose bits include no execute bit.
fn is_plain_mode(arg: &str) -> bool {
    let Some(digits) = arg.strip_prefix("0o") else {
        return false;
    };
    let (digits, suffix) = match digits.find(|c: char| !(c.is_ascii_digit() || c == '_')) {
        Some(end) => digits.split_at(end),
        None => (digits, ""),
    };
    let suffix_ok = suffix.is_empty() || suffix.chars().all(|c| c.is_ascii_alphanumeric());
    let digits: String = digits.chars().filter(|c| *c != '_').collect();
    suffix_ok && u32::from_str_radix(&digits, 8).is_ok_and(|bits| bits & 0o111 == 0)
}

#[cfg(test)]
mod tests {
    use super::executable_modes;

    #[test]
    fn an_in_process_executable_write_is_flagged() {
        let source = "fs::write(&p, body).unwrap();\nfs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();\n";
        let found = executable_modes(source);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, 2);
        assert!(found[0].1.contains("0o755"));
    }

    #[test]
    fn a_mode_without_an_execute_bit_is_allowed() {
        assert!(executable_modes("Permissions::from_mode(0o644)").is_empty());
        assert!(executable_modes("Permissions::from_mode(0o000)").is_empty());
        assert!(executable_modes("Permissions::from_mode(0o6_6_0)").is_empty());
    }

    #[test]
    fn any_execute_bit_is_flagged() {
        for mode in ["0o555", "0o700", "0o010", "0o001", "0o4755"] {
            let source = format!("Permissions::from_mode({mode})");
            assert_eq!(executable_modes(&source).len(), 1, "{mode}");
        }
    }

    #[test]
    fn a_mode_that_is_not_a_literal_is_flagged() {
        assert_eq!(executable_modes("Permissions::from_mode(mode)").len(), 1);
        assert_eq!(
            executable_modes("Permissions::from_mode(0o644 | bit)").len(),
            1
        );
        assert_eq!(
            executable_modes("Permissions::from_mode(0o755 & 0o644)").len(),
            1
        );
    }

    #[test]
    fn reading_a_mode_is_allowed() {
        assert!(executable_modes("let mode = meta.permissions().mode();").is_empty());
    }

    #[test]
    fn set_mode_and_the_builder_mode_are_checked_by_their_last_argument() {
        assert_eq!(
            executable_modes("PermissionsExt::set_mode(&mut p, 0o555);").len(),
            1
        );
        assert!(executable_modes("PermissionsExt::set_mode(&mut p, 0o444);").is_empty());
        assert_eq!(executable_modes("OpenOptions::new().mode(0o755)").len(), 1);
        assert!(executable_modes("OpenOptions::new().mode(0o600)").is_empty());
    }

    #[test]
    fn a_call_wrapped_over_several_lines_is_flagged_at_its_first_line() {
        let source = "fs::set_permissions(\n    &p,\n    fs::Permissions::from_mode(\n        0o755,\n    ),\n)";
        assert_eq!(executable_modes(source).first().map(|f| f.0), Some(3));
    }

    #[test]
    fn each_call_is_reported_with_its_own_line() {
        let source = "a\nfrom_mode(0o755)\nb\nset_mode(&mut p, 0o700)\n";
        let lines: Vec<usize> = executable_modes(source).iter().map(|f| f.0).collect();
        assert_eq!(lines, [2, 4]);
    }
}
