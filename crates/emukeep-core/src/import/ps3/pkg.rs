//! The header of a PSN package, read without decrypting anything: the `\x7FPKG` magic, the size
//! the package says it has, its content id (`UP0001-NPUB30133_00-0000000000000001`, whose title
//! id is `NPUB30133`) and what its metadata says it holds.

use std::fs::File;
use std::io::Read;
use std::path::Path;

/// What a package's metadata says it holds, when it says: a game (`GameExec`), game data such as an
/// update or DLC (`GameData`), or something else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Content {
    Game,
    GameData,
    Other(u32),
}

/// A PS3 package's header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Package {
    pub content_id: String,
    /// The nine letters and digits of the content id that name the folder it installs into.
    pub title_id: String,
    pub content: Option<Content>,
}

/// Reads the header of the package at `path`; why it is none.
pub(super) fn read(path: &Path) -> Result<Package, String> {
    let unreadable = |err: std::io::Error| format!("it cannot be read: {err}");
    let mut file = File::open(path).map_err(unreadable)?;
    let size = file.metadata().map_err(unreadable)?.len();
    let mut head = Vec::with_capacity(0x400);
    file.by_ref()
        .take(0x400)
        .read_to_end(&mut head)
        .map_err(unreadable)?;
    match head.get(..4) {
        Some(b"\x7FCNT") => return Err("this is a PS4 package, not PS3".to_owned()),
        Some(b"\x7FPKG") if head.len() >= 0xC0 => {}
        _ => return Err("not a PS3 package (no \\x7FPKG header)".to_owned()),
    }
    let be32 = |at: usize| {
        head.get(at..at + 4)
            .and_then(|b| b.try_into().ok())
            .map(u32::from_be_bytes)
    };
    let said = head
        .get(0x18..0x20)
        .and_then(|b| b.try_into().ok())
        .map_or(0, u64::from_be_bytes);
    if said > size {
        return Err(format!(
            "the package is truncated: it is {size} bytes and its header says {said} (an unfinished download?)"
        ));
    }
    let content_id = String::from_utf8_lossy(&head[0x30..0x54])
        .trim_end_matches('\0')
        .to_owned();
    let title_id = content_id
        .get(7..16)
        .filter(|id| {
            id.bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        })
        .ok_or_else(|| format!("its content id `{content_id}` names no title id"))?
        .to_owned();
    // The metadata is a list of packets: an id, a size and that many bytes. Packet 2 is the content
    // type.
    let (mut at, count) = (
        be32(8).map_or(0, |n| n as usize),
        be32(12).unwrap_or_default(),
    );
    let mut content = None;
    for _ in 0..count {
        let (Some(id), Some(length)) = (be32(at), be32(at + 4)) else {
            break;
        };
        if id == 2 && length == 4 {
            content = be32(at + 8).map(|kind| match kind {
                5 => Content::Game,
                4 => Content::GameData,
                other => Content::Other(other),
            });
        }
        at += 8 + length as usize;
    }
    Ok(Package {
        content_id,
        title_id,
        content,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use emukeep_testkit::ps3::{GAME_DATA, GAME_EXEC, pkg, ps4_pkg};

    const ID: &str = "UP0001-NPUB30133_00-0000000000000001";

    fn read_bytes(bytes: &[u8]) -> Result<Package, String> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.pkg");
        std::fs::write(&path, bytes).unwrap();
        read(&path)
    }

    #[test]
    fn a_game_s_content_id_title_id_and_content_are_read() {
        let found = read_bytes(&pkg(ID, Some(GAME_EXEC), false)).unwrap();

        assert_eq!(found.content_id, ID);
        assert_eq!(found.title_id, "NPUB30133");
        assert_eq!(found.content, Some(Content::Game));
    }

    #[test]
    fn game_data_other_content_and_no_content_type_are_told_apart() {
        let data = read_bytes(&pkg(ID, Some(GAME_DATA), false)).unwrap();
        let theme = read_bytes(&pkg(ID, Some(9), false)).unwrap();
        let none = read_bytes(&pkg(ID, None, false)).unwrap();

        assert_eq!(data.content, Some(Content::GameData));
        assert_eq!(theme.content, Some(Content::Other(9)));
        assert_eq!(none.content, None);
    }

    #[test]
    fn a_homebrew_title_id_of_letters_and_digits_is_read() {
        let found = read_bytes(&pkg(
            "UP0001-NP0APOLLO_00-0000000000000000",
            Some(GAME_EXEC),
            false,
        ))
        .unwrap();

        assert_eq!(found.title_id, "NP0APOLLO");
    }

    #[test]
    fn a_ps4_package_is_refused_as_one() {
        assert_eq!(
            read_bytes(&ps4_pkg()).unwrap_err(),
            "this is a PS4 package, not PS3"
        );
    }

    #[test]
    fn a_file_without_the_magic_is_not_a_ps3_package() {
        assert_eq!(
            read_bytes(b"PK\x03\x04 a zip").unwrap_err(),
            "not a PS3 package (no \\x7FPKG header)"
        );
    }

    #[test]
    fn a_package_shorter_than_its_header_says_is_truncated() {
        let why = read_bytes(&pkg(ID, Some(GAME_EXEC), true)).unwrap_err();

        assert!(why.contains("truncated"), "{why}");
    }

    #[test]
    fn a_content_id_whose_title_id_is_not_nine_letters_and_digits_is_refused() {
        for id in ["UP0001-NPUB/0133_00-0000000000000001", "UP0001-..", ""] {
            let why = read_bytes(&pkg(id, Some(GAME_EXEC), false)).unwrap_err();
            assert!(why.contains("content id"), "{id}: {why}");
        }
    }
}
