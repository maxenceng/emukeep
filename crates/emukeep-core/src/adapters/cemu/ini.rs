//! Cemu's INI reader (`util/IniParser/IniParser.cpp`), which reads a game profile and a graphic
//! pack's `rules.txt`. The INI codec takes names as they are written, so an edit first asks here
//! how Cemu reads them, and the rules reader takes its presets from here.
//!
//! A line is trimmed of spaces and tabs, cut at the first `#` or `;` outside double quotes, and
//! is a `[section]` (the text up to the first `]`, not trimmed) or `name = value` split at the
//! first `=`. A name has no space, `[`, `]`, control or non-ASCII character; a value that starts
//! with a quote must end with one, and both are dropped; a line that is neither, or an option
//! before the first section, is skipped. Names are compared without ASCII case, a name that is
//! repeated in a section is read from its first line, and a section that is repeated is read in
//! turn, so a later one overrides an earlier one.

/// One `[section]` and the options under it, as spelled in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Section {
    pub name: String,
    pub options: Vec<(String, String)>,
}

impl Section {
    /// Whether the section is called `name`.
    pub fn is(&self, name: &str) -> bool {
        self.name.eq_ignore_ascii_case(name)
    }

    /// The option called `name`: the first line of that name, whatever its case.
    pub fn find(&self, name: &str) -> Option<&(String, String)> {
        self.options
            .iter()
            .find(|(option, _)| option.eq_ignore_ascii_case(name))
    }
}

/// The sections of `text`, in order.
pub(super) fn parse(text: &str) -> Vec<Section> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut sections: Vec<Section> = Vec::new();
    // Cemu skips every run of line breaks, so a blank line is not even a line.
    for line in text.split(['\r', '\n']).filter(|line| !line.is_empty()) {
        let line = line.trim_start_matches([' ', '\t']);
        let line = cut_comment(line);
        if line.is_empty() {
            continue;
        }
        if let Some(header) = line.strip_prefix('[') {
            let name = header.find(']').map_or(line, |end| &header[..end]);
            sections.push(Section {
                name: name.to_owned(),
                options: Vec::new(),
            });
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let name = name.trim_matches([' ', '\t']);
        let mut value = value.trim_matches([' ', '\t']);
        if name.is_empty() || !name.bytes().all(is_name_byte) {
            continue;
        }
        if let Some(quoted) = value.strip_prefix('"') {
            match quoted.strip_suffix('"').filter(|_| quoted.len() >= 2) {
                Some(inner) => value = inner,
                None => continue,
            }
        }
        if let Some(section) = sections.last_mut() {
            section.options.push((name.to_owned(), value.to_owned()));
        }
    }
    sections
}

/// What Cemu allows in an option's name: printable ASCII, not a space and not a bracket.
fn is_name_byte(byte: u8) -> bool {
    (32..=128).contains(&byte) && byte != b' ' && byte != b'[' && byte != b']'
}

/// `line` up to a `#` or a `;` that is not inside double quotes.
fn cut_comment(line: &str) -> &str {
    let mut quoted = false;
    for (at, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '#' | ';' if !quoted => return &line[..at],
            _ => {}
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn option(section: &Section, name: &str) -> Option<String> {
        section.find(name).map(|(_, value)| value.clone())
    }

    #[test]
    fn sections_and_options_are_read_with_trimming_and_comments_cut() {
        let sections = parse(
            "# a game\n\n[Graphics]  \r\n  accurateShaderMul = true ; why\nprecompiledShaders=\"x # y\"\n\n[ CPU ]\ncpuMode = 4\n",
        );
        assert_eq!(sections.len(), 2);
        assert!(sections[0].is("graphics"));
        assert_eq!(
            option(&sections[0], "ACCURATESHADERMUL").as_deref(),
            Some("true")
        );
        assert_eq!(
            option(&sections[0], "precompiledShaders").as_deref(),
            Some("x # y"),
            "a comment character inside quotes is part of the value"
        );
        assert!(!sections[1].is("CPU"), "a section name is not trimmed");
        assert_eq!(sections[1].name, " CPU ");
    }

    #[test]
    fn the_first_of_a_repeated_option_is_the_one_found() {
        let sections = parse("[a]\nk = 1\nK = 2\n");
        assert_eq!(
            sections[0].find("k"),
            Some(&("k".to_owned(), "1".to_owned()))
        );
    }

    #[test]
    fn lines_cemu_does_not_read_are_skipped() {
        let sections = parse(
            "stray = 1\n[a]\nno equals sign\nbad name = 1\nb[ad = 1\n= 3\nunclosed = \"x\nquote = \"\n\u{e9}t\u{e9} = 1\nok = 1\n",
        );
        assert_eq!(sections.len(), 1);
        assert_eq!(sections[0].options, [("ok".to_owned(), "1".to_owned())]);
    }

    #[test]
    fn a_byte_order_mark_and_every_line_ending_are_skipped() {
        let sections = parse("\u{feff}[a]\rk = 1\r\n\n\rj = 2");
        assert_eq!(sections[0].options.len(), 2);
    }

    #[test]
    fn a_header_without_its_bracket_is_a_section_called_the_whole_line() {
        assert_eq!(parse("[a\nk=1\n")[0].name, "[a");
    }
}
