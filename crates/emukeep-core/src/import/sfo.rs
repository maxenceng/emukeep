//! A `PARAM.SFO` (PSF): the keys and values a PlayStation keeps of a game, little endian. `TITLE_ID`,
//! `TITLE`, `CATEGORY` (PS3: `HG`, `DG`, `GD`; PS4: `gd` a game, `gp` an update, `ac` DLC), `APP_VER`
//! and `CONTENT_ID` are what `import` reads.

use std::collections::BTreeMap;
use std::path::Path;

/// The text values of a `PARAM.SFO`, by key. Numbers are not kept: nothing reads them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::import) struct Sfo {
    texts: BTreeMap<String, String>,
}

impl Sfo {
    /// Reads `bytes`; why not when they are no `PARAM.SFO`.
    pub(in crate::import) fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.get(..4) != Some(b"\0PSF") {
            return Err("not a PARAM.SFO".to_owned());
        }
        let cut = || "the PARAM.SFO is cut short".to_owned();
        let u32_at = |at: usize| -> Result<usize, String> {
            let word = bytes.get(at..at + 4).ok_or_else(cut)?;
            usize::try_from(u32::from_le_bytes(word.try_into().map_err(|_| cut())?))
                .map_err(|_| cut())
        };
        let u16_at = |at: usize| -> Result<u16, String> {
            let word = bytes.get(at..at + 2).ok_or_else(cut)?;
            Ok(u16::from_le_bytes(word.try_into().map_err(|_| cut())?))
        };
        let (keys, data, count) = (u32_at(8)?, u32_at(12)?, u32_at(16)?);
        let mut texts = BTreeMap::new();
        for entry in 0..count {
            let at = 20 + entry * 16;
            let key_at = keys + usize::from(u16_at(at)?);
            let format = u16_at(at + 2)?;
            let length = u32_at(at + 4)?;
            let value_at = data + u32_at(at + 12)?;
            let key = bytes.get(key_at..).ok_or_else(cut)?;
            let key = key.split(|&b| b == 0).next().unwrap_or_default();
            let value = bytes.get(value_at..value_at + length).ok_or_else(cut)?;
            // 0x0004 is text without its NUL, 0x0204 text with it, 0x0404 a number.
            if format != 0x0404 {
                let text = value.split(|&b| b == 0).next().unwrap_or_default();
                texts.insert(
                    String::from_utf8_lossy(key).into_owned(),
                    String::from_utf8_lossy(text).into_owned(),
                );
            }
        }
        Ok(Self { texts })
    }

    /// Reads the file at `path`.
    pub(in crate::import) fn read(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path)
            .map_err(|err| format!("{} cannot be read: {err}", path.display()))?;
        Self::parse(&bytes).map_err(|why| format!("{}: {why}", path.display()))
    }

    /// The text of `key`, when it has one that is not empty.
    pub(in crate::import) fn text(&self, key: &str) -> Option<&str> {
        self.texts
            .get(key)
            .map(String::as_str)
            .filter(|t| !t.is_empty())
    }

    pub(in crate::import) fn title_id(&self) -> Option<&str> {
        self.text("TITLE_ID")
    }

    pub(in crate::import) fn title(&self) -> Option<&str> {
        self.text("TITLE")
    }

    pub(in crate::import) fn category(&self) -> Option<&str> {
        self.text("CATEGORY")
    }

    pub(in crate::import) fn version(&self) -> Option<&str> {
        self.text("APP_VER")
    }

    pub(in crate::import) fn content_id(&self) -> Option<&str> {
        self.text("CONTENT_ID")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use emukeep_testkit::ps3::{Sfo as Value, game_sfo, sfo};

    #[test]
    fn a_game_s_title_id_title_category_and_version_are_read() {
        let sfo = Sfo::parse(&game_sfo("NPUB30133", "Game: Name", "HG", "01.02")).unwrap();

        assert_eq!(sfo.title_id(), Some("NPUB30133"));
        assert_eq!(sfo.title(), Some("Game: Name"));
        assert_eq!(sfo.category(), Some("HG"));
        assert_eq!(sfo.version(), Some("01.02"));
    }

    #[test]
    fn a_ps4_dlc_has_a_content_id_and_no_version() {
        let sfo = Sfo::parse(&emukeep_testkit::ps4::param_sfo(
            "CUSA00004",
            "ac",
            "Cole's Jacket",
            Some("EP9000-CUSA00004_00-UNLOCKCOLEJACKET"),
            None,
        ))
        .unwrap();

        assert_eq!(
            sfo.content_id(),
            Some("EP9000-CUSA00004_00-UNLOCKCOLEJACKET")
        );
        assert_eq!(sfo.version(), None);
        assert_eq!(sfo.category(), Some("ac"));
    }

    #[test]
    fn a_number_is_no_text_and_an_absent_or_empty_key_is_none() {
        let sfo = Sfo::parse(&sfo(&[
            ("ATTRIBUTE", Value::Number(32)),
            ("TITLE", Value::Text("")),
        ]))
        .unwrap();

        assert_eq!(sfo.text("ATTRIBUTE"), None);
        assert_eq!(sfo.title(), None);
        assert_eq!(sfo.title_id(), None);
    }

    #[test]
    fn bytes_without_the_magic_or_cut_short_are_refused() {
        let whole = game_sfo("NPUB30133", "Game", "HG", "01.00");

        assert!(Sfo::parse(b"\x7FPKG and more bytes than a header").is_err());
        assert!(Sfo::parse(&whole[..whole.len() - 8]).is_err());
        assert!(Sfo::parse(&whole[..10]).is_err());
    }
}
