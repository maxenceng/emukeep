//! What a Switch file's name says: its title id, its version, and from the title id whether it is
//! a base game, an update or DLC.

/// What a file adds to a game, told by the last three hex digits of its title id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentType {
    /// `000`: the game itself. A file with no readable title id is taken for one.
    Base,
    /// `800`: an update of a base game.
    Update,
    /// Any other suffix: downloadable content.
    Dlc,
}

impl ContentType {
    /// What it is called in the log: `base game`, `update`, `DLC`.
    pub fn word(self) -> &'static str {
        match self {
            Self::Base => "base game",
            Self::Update => "update",
            Self::Dlc => "DLC",
        }
    }
}

/// A title id: 16 hex digits, kept in upper case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleId(String);

impl TitleId {
    /// `text` as a title id, when it is 16 hex digits and starts with `01`.
    pub fn parse(text: &str) -> Option<Self> {
        (text.len() == 16 && text.starts_with("01") && text.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| Self(text.to_ascii_uppercase()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// What the last three digits say the file is.
    pub fn content_type(&self) -> ContentType {
        match &self.0[13..] {
            "000" => ContentType::Base,
            "800" => ContentType::Update,
            _ => ContentType::Dlc,
        }
    }
}

/// The title id in the first `[01...]` of `name` that holds 16 hex digits.
pub fn title_id_in(name: &str) -> Option<TitleId> {
    brackets(name).find_map(TitleId::parse)
}

/// The number in the first `[vNNN]` of `name`.
pub fn version_in(name: &str) -> Option<u64> {
    brackets(name).find_map(|inside| {
        let digits = inside.strip_prefix('v')?;
        (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
            .then(|| digits.parse().ok())
            .flatten()
    })
}

/// What is inside each `[...]` of `name`.
fn brackets(name: &str) -> impl Iterator<Item = &str> {
    name.split('[')
        .skip(1)
        .filter_map(|rest| rest.split_once(']').map(|(inside, _)| inside))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(id: &str) -> ContentType {
        TitleId::parse(id).expect("a title id").content_type()
    }

    #[test]
    fn the_last_three_digits_tell_base_from_update_from_dlc() {
        assert_eq!(kind("0100AAAA00000000"), ContentType::Base);
        assert_eq!(kind("0100AAAA00000800"), ContentType::Update);
        assert_eq!(kind("0100AAAA00000001"), ContentType::Dlc);
        assert_eq!(kind("0100AAAA00001001"), ContentType::Dlc);
        assert_eq!(kind("0100AAAA000007FF"), ContentType::Dlc, "just below 800");
        assert_eq!(kind("0100AAAA00000801"), ContentType::Dlc, "just above 800");
        assert_eq!(kind("0100aaaa00000800"), ContentType::Update, "any case");
        assert_eq!(
            kind("0100AAAA0000F800"),
            ContentType::Update,
            "only the last three"
        );
    }

    #[test]
    fn a_title_id_is_sixteen_hex_digits_starting_01() {
        assert!(TitleId::parse("0100AAAA0000000").is_none(), "fifteen");
        assert!(TitleId::parse("0100AAAA000000000").is_none(), "seventeen");
        assert!(TitleId::parse("0100AAAA0000000G").is_none(), "not hex");
        assert!(TitleId::parse("0200AAAA00000000").is_none(), "not 01");
        assert_eq!(
            TitleId::parse("0100aaaa00000000").expect("an id").as_str(),
            "0100AAAA00000000"
        );
    }

    #[test]
    fn the_title_id_is_read_from_the_bracket_that_holds_one() {
        let id = |name| title_id_in(name).map(|id| id.as_str().to_owned());

        assert_eq!(
            id("Game [0100aaaa00000800][v131072].nsp").as_deref(),
            Some("0100AAAA00000800")
        );
        assert_eq!(
            id("[Scene] Game [0100AAAA00000000].xci").as_deref(),
            Some("0100AAAA00000000")
        );
        assert_eq!(id("Game [v65536].nsp"), None);
        assert_eq!(id("Game [0100AAAA0000000].nsp"), None);
        assert_eq!(id("Game [0100AAAA00000000.nsp"), None, "an open bracket");
    }

    #[test]
    fn the_version_is_the_number_after_v_in_a_bracket() {
        assert_eq!(
            version_in("Game [0100AAAA00000800][v131072].nsp"),
            Some(131_072)
        );
        assert_eq!(version_in("Game [v0].nsp"), Some(0));
        assert_eq!(version_in("Game [0100AAAA00000800].nsp"), None);
        assert_eq!(version_in("Game [v].nsp"), None);
        assert_eq!(version_in("Game [v1.2].nsp"), None);
        assert_eq!(version_in("Game v65536.nsp"), None, "not in brackets");
    }
}
