//! What a Wii U title says of itself: its id and version from `code/app.xml` (a decrypted folder)
//! or the header of `title.tmd` (a NUS dump), and its name from `meta/meta.xml`.

use crate::adapters::codec::XmlDocument;
use crate::import::pass::safe_name;
use crate::intent::NativeKey;

/// A Wii U title id: sixteen hex digits, kept in lower case as Cemu names its folders and
/// profiles (`{:08x}`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TitleId(String);

impl TitleId {
    /// `text` (any case, no spaces) when it is sixteen hex digits.
    pub(super) fn parse(text: &str) -> Option<Self> {
        (text.len() == 16 && text.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| Self(text.to_ascii_lowercase()))
    }

    pub(super) fn as_str(&self) -> &str {
        &self.0
    }

    /// The type word, the first eight digits: `00050000` for a base game.
    pub(super) fn high(&self) -> &str {
        &self.0[..8]
    }

    /// The last eight digits, which with [`Self::high`] name its folder in the MLC.
    pub(super) fn low(&self) -> &str {
        &self.0[8..]
    }
}

/// What a title is, by the type word of its id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Base,
    Update,
    Dlc,
}

impl Kind {
    pub(super) fn of(id: &TitleId) -> Option<Self> {
        match id.high() {
            "00050000" => Some(Self::Base),
            "0005000e" => Some(Self::Update),
            "0005000c" => Some(Self::Dlc),
            _ => None,
        }
    }
}

/// A title as its `app.xml` or `title.tmd` tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Title {
    pub id: TitleId,
    pub version: u32,
}

/// The id and version of the `app.xml` in `text`; why not when it names no valid title id or
/// version.
pub(super) fn from_app_xml(text: &str) -> Result<Title, String> {
    let doc = XmlDocument::open("app.xml", text)
        .map_err(|err| format!("its app.xml cannot be read: {err}"))?;
    let field = |name: &str| {
        doc.text(&NativeKey::new("app.xml", Some("app"), name))
            .map(|text| text.map(|text| text.trim().to_owned()))
            .map_err(|err| format!("its app.xml cannot be read: {err}"))
    };
    let id = field("title_id")?.unwrap_or_default();
    let id = TitleId::parse(&id)
        .ok_or_else(|| format!("its app.xml has no valid title id (sixteen hex digits): `{id}`"))?;
    let version = field("title_version")?.unwrap_or_default();
    let version = version
        .parse()
        .map_err(|_| format!("its app.xml has no valid title version (a number): `{version}`"))?;
    Ok(Title { id, version })
}

/// The English long name `meta.xml` gives, made safe for a file name (lines joined with a space);
/// `None` when it has none, or it cannot be read.
pub(super) fn long_name(text: &str) -> Option<String> {
    let doc = XmlDocument::open("meta.xml", text).ok()?;
    let name = doc
        .text(&NativeKey::new("meta.xml", Some("menu"), "longname_en"))
        .ok()??;
    (!name.trim().is_empty()).then(|| safe_name(&name))
}

/// Where a TMD keeps the title id and the version, after its RSA-2048 signature block.
const ID_AT: usize = 0x18C;
const VERSION_AT: usize = 0x1DC;

/// The id and version in the header of a `title.tmd`, which is big-endian: the title id is a
/// `u64` at `0x18C` and the version a `u16` at `0x1DC`.
pub(super) fn from_tmd(bytes: &[u8]) -> Result<Title, String> {
    let word = |at: usize, length: usize| bytes.get(at..at + length);
    if word(0, 4) != Some(&[0, 1, 0, 4]) && bytes.len() >= 4 {
        return Err("its title.tmd has a signature type other than RSA-2048 SHA-256".to_owned());
    }
    let (Some(id), Some(version)) = (word(ID_AT, 8), word(VERSION_AT, 2)) else {
        return Err("its title.tmd is cut short".to_owned());
    };
    let id = id
        .iter()
        .fold(String::new(), |text, byte| format!("{text}{byte:02x}"));
    let id = TitleId::parse(&id).filter(|id| id.as_str() != "0000000000000000");
    let id = id.ok_or("its title.tmd has no valid title id")?;
    Ok(Title {
        id,
        version: u32::from(u16::from_be_bytes([version[0], version[1]])),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP_XML: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<app type=\"complex\" access=\"777\">\n  <version type=\"unsignedInt\" length=\"4\">16</version>\n  <os_version type=\"hexBinary\" length=\"8\">000500101000400A</os_version>\n  <title_id type=\"hexBinary\" length=\"8\">0005000010101C00</title_id>\n  <title_version type=\"unsignedInt\" length=\"4\">32</title_version>\n</app>\n";

    #[test]
    fn app_xml_gives_the_title_id_in_lower_case_and_the_decimal_version() {
        let title = from_app_xml(APP_XML).expect("a title");

        assert_eq!(title.id.as_str(), "0005000010101c00");
        assert_eq!(title.version, 32);
    }

    #[test]
    fn an_app_xml_with_no_valid_sixteen_digit_title_id_is_refused_saying_so() {
        for id in [
            "",
            "0005000010101C0",
            "00050000101010C00",
            "0005000010101G00",
            "0x05000010101C00",
        ] {
            let xml =
                format!("<app><title_id>{id}</title_id><title_version>1</title_version></app>");
            let why = from_app_xml(&xml).expect_err(id);
            assert!(why.contains("no valid title id"), "{id}: {why}");
        }
        let why = from_app_xml("<app><title_version>1</title_version></app>").expect_err("none");
        assert!(why.contains("no valid title id"), "{why}");
    }

    #[test]
    fn an_app_xml_with_no_numeric_version_is_refused_saying_so() {
        let xml =
            "<app><title_id>0005000010101C00</title_id><title_version>x</title_version></app>";
        assert!(
            from_app_xml(xml)
                .expect_err("x")
                .contains("no valid title version")
        );
    }

    #[test]
    fn a_file_that_is_not_xml_is_refused() {
        assert!(from_app_xml("\0\0\0").is_err());
    }

    #[test]
    fn the_type_word_tells_a_base_game_an_update_and_dlc_from_the_rest() {
        let kind = |id: &str| Kind::of(&TitleId::parse(id).expect("an id"));
        assert_eq!(kind("0005000010101C00"), Some(Kind::Base));
        assert_eq!(kind("0005000E10101C00"), Some(Kind::Update));
        assert_eq!(kind("0005000c10101c00"), Some(Kind::Dlc));
        assert_eq!(kind("0005001010004000"), None);
        assert_eq!(kind("0005000210101C00"), None, "a demo");
    }

    #[test]
    fn the_english_long_name_is_joined_over_its_lines_and_made_safe_for_a_file_name() {
        let xml = "<menu type=\"complex\" access=\"777\">\n  <longname_ja type=\"string\" length=\"512\">x</longname_ja>\n  <longname_en type=\"string\" length=\"512\">Mario Kart 8:\nDeluxe &amp; More</longname_en>\n</menu>";

        assert_eq!(
            long_name(xml).as_deref(),
            Some("Mario Kart 8 Deluxe & More")
        );
    }

    #[test]
    fn a_meta_xml_with_no_english_name_or_an_empty_one_has_no_name() {
        assert_eq!(long_name("<menu><longname_ja>x</longname_ja></menu>"), None);
        assert_eq!(
            long_name("<menu><longname_en>\n </longname_en></menu>"),
            None
        );
        assert_eq!(long_name("not xml <"), None);
    }

    #[test]
    fn a_tmd_gives_the_title_id_at_0x18c_and_the_version_at_0x1dc_whatever_follows() {
        for contents in [0, 1, 12] {
            let bytes = emukeep_testkit::wiiu::tmd("0005000E10101C00", 65_535, contents);

            let title = from_tmd(&bytes).expect("a title");

            assert_eq!(title.id.as_str(), "0005000e10101c00");
            assert_eq!(title.version, 65_535);
        }
    }

    #[test]
    fn what_is_cut_short_or_not_a_wii_u_tmd_is_refused() {
        let whole = emukeep_testkit::wiiu::tmd("0005000010101C00", 1, 1);
        assert!(
            from_tmd(&whole[..0x1DD])
                .expect_err("cut")
                .contains("cut short")
        );
        let mut other = whole.clone();
        other[3] = 3;
        assert!(
            from_tmd(&other)
                .expect_err("other")
                .contains("signature type")
        );
        let mut empty = whole;
        empty[0x18C..0x194].fill(0);
        assert!(
            from_tmd(&empty)
                .expect_err("zero")
                .contains("no valid title id")
        );
    }
}
