//! A disc file's name, split around its disc tag.
//!
//! Redump names a disc `Title (Region) (Languages) (Disc 1) (Subtitle) (Rev 1).chd`: the disc tag
//! comes after region and languages, and subtitles and revisions after it. A tag is `(Disc N)`
//! with a number, or `(Disc A)` with a letter.

use std::cmp::Ordering;

/// The disc a tag names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DiscTag {
    Number(u32),
    Letter(char),
}

impl DiscTag {
    /// The place of the disc counted from the first: `(Disc 1)` and `(Disc A)` are 0.
    pub fn ordinal(self) -> u32 {
        match self {
            Self::Number(n) => n.saturating_sub(1),
            Self::Letter(letter) => u32::from(letter) - u32::from('A'),
        }
    }

    /// Whether the tag is written with a letter.
    pub fn is_letter(self) -> bool {
        matches!(self, Self::Letter(_))
    }

    /// The tag as written.
    pub fn text(self) -> String {
        match self {
            Self::Number(n) => format!("(Disc {n})"),
            Self::Letter(letter) => format!("(Disc {letter})"),
        }
    }
}

impl PartialOrd for DiscTag {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for DiscTag {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.is_letter(), self.ordinal()).cmp(&(other.is_letter(), other.ordinal()))
    }
}

/// A file name that carries a disc tag, in the three parts around it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscName {
    /// What comes before the tag, without the space that separates them: the title and the tags
    /// that precede the disc.
    pub before: String,
    pub tag: DiscTag,
    /// What comes after the tag and before the extension, without the space: subtitle, revision.
    pub after: String,
}

impl DiscName {
    /// The disc tag of `stem` (a file name without its extension), when it has one.
    pub fn parse(stem: &str) -> Option<Self> {
        let mut from = 0;
        while let Some(at) = stem[from..].find("(Disc ") {
            let start = from + at;
            let rest = &stem[start + "(Disc ".len()..];
            if let Some(end) = rest.find(')')
                && let Some(tag) = tag_of(&rest[..end])
            {
                let after = &rest[end + 1..];
                return Some(Self {
                    before: stem[..start].trim_end().to_owned(),
                    tag,
                    after: after.trim_start().to_owned(),
                });
            }
            from = start + 1;
        }
        None
    }

    /// The name without its disc tag, which is what a merged set is called: the disc 1 name
    /// minus the tag.
    pub fn without_tag(&self) -> String {
        join(&self.before, &self.after)
    }
}

fn tag_of(text: &str) -> Option<DiscTag> {
    if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) {
        return text.parse().ok().map(DiscTag::Number);
    }
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(letter), None) if letter.is_ascii_uppercase() => Some(DiscTag::Letter(letter)),
        _ => None,
    }
}

fn join(before: &str, after: &str) -> String {
    match (before.is_empty(), after.is_empty()) {
        (_, true) => before.to_owned(),
        (true, false) => after.to_owned(),
        (false, false) => format!("{before} {after}"),
    }
}

/// `text` with its disc tag taken out and the space left tidy, for a game's displayed name
/// (`Chrono Cross (Disc 1)` is `Chrono Cross`); `text` itself when it has none.
pub fn without_disc_tag(text: &str) -> String {
    DiscName::parse(text).map_or_else(|| text.to_owned(), |name| name.without_tag())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_numbered_disc_is_split_around_its_tag() {
        let name = DiscName::parse("Chrono Cross (USA) (Disc 2)").unwrap();

        assert_eq!(name.before, "Chrono Cross (USA)");
        assert_eq!(name.tag, DiscTag::Number(2));
        assert_eq!(name.after, "");
        assert_eq!(name.without_tag(), "Chrono Cross (USA)");
    }

    #[test]
    fn a_lettered_disc_and_the_tags_after_the_disc_tag_are_read() {
        let name =
            DiscName::parse("Armored Core - Nexus (Japan, Asia) (Disc A) (Evolution) (Rev 1)")
                .unwrap();

        assert_eq!(name.tag, DiscTag::Letter('A'));
        assert_eq!(name.before, "Armored Core - Nexus (Japan, Asia)");
        assert_eq!(name.after, "(Evolution) (Rev 1)");
        assert_eq!(
            name.without_tag(),
            "Armored Core - Nexus (Japan, Asia) (Evolution) (Rev 1)"
        );
    }

    #[test]
    fn what_is_not_a_disc_tag_is_not_one() {
        for stem in [
            "Final Fantasy VII (USA)",
            "Game (Disc)",
            "Game (Disc 1a)",
            "Game (Disc AB)",
            "Game (Disc a)",
            "Game (CD Version 3.6)",
            "Game Disc 1",
            "Game (Disc 1",
        ] {
            assert_eq!(DiscName::parse(stem), None, "{stem}");
        }
    }

    #[test]
    fn a_later_valid_tag_is_found_after_an_invalid_one() {
        let name = DiscName::parse("Game (Disc X1) (Disc 2)").unwrap();
        assert_eq!(name.tag, DiscTag::Number(2));
        assert_eq!(name.before, "Game (Disc X1)");
    }

    #[test]
    fn discs_order_by_place_with_numbers_before_letters() {
        assert!(DiscTag::Number(1) < DiscTag::Number(2));
        assert!(DiscTag::Letter('A') < DiscTag::Letter('B'));
        assert_eq!(DiscTag::Number(1).ordinal(), DiscTag::Letter('A').ordinal());
        assert_eq!(DiscTag::Letter('B').text(), "(Disc B)");
    }

    #[test]
    fn a_displayed_name_loses_its_tag_and_keeps_the_rest() {
        assert_eq!(without_disc_tag("Chrono Cross (Disc 1)"), "Chrono Cross");
        assert_eq!(
            without_disc_tag("Chrono Cross : Disc 1"),
            "Chrono Cross : Disc 1"
        );
        assert_eq!(without_disc_tag("(Disc 1) Odd"), "Odd");
        assert_eq!(without_disc_tag("Plain"), "Plain");
    }
}
