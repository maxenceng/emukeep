//! Wii U title ids, as Cemu's game profiles, a launch and an import read them: sixteen hex digits
//! whose first eight, the type word, tell a game from its update, its DLC, a demo or a title of the
//! system. Cemu writes them in lower case (`{:016x}`), and so are they kept here.

/// What a Wii U title is, told by the type word of its id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WiiuContentType {
    /// `00050000`: a game.
    Base,
    /// `0005000e`: an update of a game, whose last eight digits are the game's.
    Update,
    /// `0005000c`: downloadable content of a game, whose last eight digits are the game's.
    Dlc,
    /// `00050002`: a demo, a title of its own.
    Demo,
    /// Any other type word: a title of the system, an applet or a driver.
    Other,
}

/// A Wii U title id: sixteen hex digits, kept in lower case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WiiuTitleId(String);

impl WiiuTitleId {
    /// `text` (any case, nothing around it) when it is sixteen hex digits.
    pub fn parse(text: &str) -> Option<Self> {
        (text.len() == 16 && text.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| Self(text.to_ascii_lowercase()))
    }

    /// The first sixteen hex digits of `text`, whatever separates them (`00050000-101c9500`).
    pub fn first_in(text: &str) -> Option<Self> {
        let digits: String = text
            .chars()
            .filter(char::is_ascii_hexdigit)
            .take(16)
            .collect();
        Self::parse(&digits)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The type word, the first eight digits.
    pub fn high(&self) -> &str {
        &self.0[..8]
    }

    /// The last eight digits, which an update and a DLC share with their game.
    pub fn low(&self) -> &str {
        &self.0[8..]
    }

    pub fn content_type(&self) -> WiiuContentType {
        match self.high() {
            "00050000" => WiiuContentType::Base,
            "0005000e" => WiiuContentType::Update,
            "0005000c" => WiiuContentType::Dlc,
            "00050002" => WiiuContentType::Demo,
            _ => WiiuContentType::Other,
        }
    }

    /// The id of the title this one is started as: an update's or a DLC's game, else itself.
    pub fn game(&self) -> Self {
        match self.content_type() {
            WiiuContentType::Update | WiiuContentType::Dlc => {
                Self(format!("00050000{}", self.low()))
            }
            _ => self.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(id: &str) -> WiiuContentType {
        WiiuTitleId::parse(id).expect("an id").content_type()
    }

    #[test]
    fn an_id_is_sixteen_hex_digits_in_any_case_kept_in_lower_case() {
        assert_eq!(
            WiiuTitleId::parse("0005000010101C00").map(|id| id.as_str().to_owned()),
            Some("0005000010101c00".to_owned())
        );
        for text in [
            "",
            "0005000010101C0",
            "00050000101010C00",
            "0005000010101G00",
            "0x05000010101C00",
        ] {
            assert_eq!(WiiuTitleId::parse(text), None, "{text}");
        }
    }

    #[test]
    fn the_first_sixteen_digits_are_read_whatever_separates_them() {
        let id = WiiuTitleId::first_in("00050000-101C9500\n").expect("an id");
        assert_eq!(id.as_str(), "00050000101c9500");
        assert_eq!(WiiuTitleId::first_in("0005000010"), None);
    }

    #[test]
    fn the_type_word_tells_each_kind_of_title() {
        assert_eq!(kind("0005000010101C00"), WiiuContentType::Base);
        assert_eq!(kind("0005000E10101C00"), WiiuContentType::Update);
        assert_eq!(kind("0005000c10101c00"), WiiuContentType::Dlc);
        assert_eq!(kind("0005000210101C00"), WiiuContentType::Demo);
        assert_eq!(kind("0005001010004000"), WiiuContentType::Other);
    }

    #[test]
    fn an_update_and_a_dlc_are_started_as_their_game_and_the_rest_as_themselves() {
        let game = |id: &str| {
            WiiuTitleId::parse(id)
                .expect("an id")
                .game()
                .as_str()
                .to_owned()
        };
        assert_eq!(game("0005000e10101c00"), "0005000010101c00");
        assert_eq!(game("0005000c10101c00"), "0005000010101c00");
        assert_eq!(game("0005000210101c00"), "0005000210101c00");
        assert_eq!(game("0005001010004000"), "0005001010004000");
    }
}
