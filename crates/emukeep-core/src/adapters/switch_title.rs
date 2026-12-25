//! Switch title ids, as both a launch and an import read them from a file's name: sixteen hex
//! digits starting `01`, whose last three tell a base game from an update or DLC.

/// What a Switch file adds to a game, told by the last three hex digits of its title id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchContentType {
    /// `000`: the game itself.
    Base,
    /// `800`: an update of a base game.
    Update,
    /// Any other suffix: downloadable content.
    Dlc,
}

impl SwitchContentType {
    /// What it is called in a log: `base game`, `update`, `DLC`.
    pub fn word(self) -> &'static str {
        match self {
            Self::Base => "base game",
            Self::Update => "update",
            Self::Dlc => "DLC",
        }
    }
}

/// A Switch title id: 16 hex digits starting `01`, kept in upper case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwitchTitleId(String);

impl SwitchTitleId {
    /// `text` as a title id, when it is 16 hex digits and starts with `01`.
    pub fn parse(text: &str) -> Option<Self> {
        (text.len() == 16 && text.starts_with("01") && text.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| Self(text.to_ascii_uppercase()))
    }

    /// Every title id in `text`, in order: each run of exactly 16 hex digits, starting `01`,
    /// whatever surrounds it (`[0100…000]`, ` 0100…000 `, `_0100…000.`).
    pub fn all_in(text: &str) -> impl Iterator<Item = Self> + '_ {
        text.split(|ch: char| !ch.is_ascii_hexdigit())
            .filter_map(Self::parse)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// What the last three digits say the file is.
    pub fn content_type(&self) -> SwitchContentType {
        match &self.0[13..] {
            "000" => SwitchContentType::Base,
            "800" => SwitchContentType::Update,
            _ => SwitchContentType::Dlc,
        }
    }

    /// The id of the game this one belongs to: itself for a base game, the base id for an
    /// update, none for DLC, whose id names no game.
    pub fn base(&self) -> Option<Self> {
        match self.content_type() {
            SwitchContentType::Base => Some(self.clone()),
            SwitchContentType::Update => Some(Self(format!("{}000", &self.0[..13]))),
            SwitchContentType::Dlc => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(id: &str) -> SwitchContentType {
        SwitchTitleId::parse(id).expect("a title id").content_type()
    }

    fn ids(text: &str) -> Vec<String> {
        SwitchTitleId::all_in(text)
            .map(|id| id.as_str().to_owned())
            .collect()
    }

    #[test]
    fn the_last_three_digits_tell_base_from_update_from_dlc() {
        assert_eq!(kind("0100AAAA00000000"), SwitchContentType::Base);
        assert_eq!(kind("0100AAAA00000800"), SwitchContentType::Update);
        assert_eq!(kind("0100AAAA00000001"), SwitchContentType::Dlc);
        assert_eq!(kind("0100AAAA00001001"), SwitchContentType::Dlc);
        assert_eq!(
            kind("0100AAAA000007FF"),
            SwitchContentType::Dlc,
            "just below 800"
        );
        assert_eq!(
            kind("0100AAAA00000801"),
            SwitchContentType::Dlc,
            "just above 800"
        );
        assert_eq!(
            kind("0100aaaa00000800"),
            SwitchContentType::Update,
            "any case"
        );
        assert_eq!(
            kind("0100AAAA0000F800"),
            SwitchContentType::Update,
            "only the last three"
        );
    }

    #[test]
    fn a_title_id_is_sixteen_hex_digits_starting_01() {
        assert!(SwitchTitleId::parse("0100AAAA0000000").is_none(), "fifteen");
        assert!(
            SwitchTitleId::parse("0100AAAA000000000").is_none(),
            "seventeen"
        );
        assert!(
            SwitchTitleId::parse("0100AAAA0000000G").is_none(),
            "not hex"
        );
        assert!(SwitchTitleId::parse("0200AAAA00000000").is_none(), "not 01");
        assert_eq!(
            SwitchTitleId::parse("0100aaaa00000000")
                .expect("an id")
                .as_str(),
            "0100AAAA00000000"
        );
    }

    #[test]
    fn a_title_id_is_read_from_a_name_in_brackets_or_not() {
        assert_eq!(
            ids("Game [0100aaaa00000800][v131072].nsp"),
            ["0100AAAA00000800"]
        );
        assert_eq!(
            ids("Game 0100AAAA00000800 v131072.xci"),
            ["0100AAAA00000800"]
        );
        assert_eq!(ids("Game_0100AAAA00000000.nsp"), ["0100AAAA00000000"]);
        assert_eq!(
            ids("[0100AAAA00001001] for [0100AAAA00000000]"),
            ["0100AAAA00001001", "0100AAAA00000000"]
        );
    }

    #[test]
    fn a_run_of_hex_digits_longer_or_shorter_than_sixteen_is_no_title_id() {
        assert!(ids("Game [0100AAAA0000000].nsp").is_empty(), "fifteen");
        assert!(ids("0100AAAA000000000").is_empty(), "seventeen");
        assert!(ids("Game [v65536].nsp").is_empty());
        assert!(ids("0200AAAA00000000").is_empty(), "not 01");
    }

    #[test]
    fn an_update_belongs_to_its_base_game_and_dlc_to_none() {
        let base = |id: &str| {
            SwitchTitleId::parse(id)
                .expect("an id")
                .base()
                .map(|id| id.as_str().to_owned())
        };

        assert_eq!(
            base("0100AAAA00000000").as_deref(),
            Some("0100AAAA00000000")
        );
        assert_eq!(
            base("0100AAAA00000800").as_deref(),
            Some("0100AAAA00000000")
        );
        assert_eq!(base("0100AAAA00001001"), None);
    }
}
