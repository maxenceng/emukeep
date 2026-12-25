//! Reading a file out of an ISO 9660 disc image without extracting it: the primary volume
//! descriptor at sector 16 names the root folder, and each folder is a list of records. A PS3
//! disc image keeps its file system in the part that is never encrypted, so the folders of an
//! encrypted image read as well as a decrypted one's; the bytes of a file in an encrypted part do
//! not.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const SECTOR: u64 = 2048;

/// An open disc image.
pub(super) struct Iso {
    file: File,
    /// The root folder's sector and size.
    root: (u64, u64),
}

impl Iso {
    /// Opens the image at `path`; why it is no ISO 9660 image.
    pub(super) fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|err| format!("it cannot be read: {err}"))?;
        let mut image = Self { file, root: (0, 0) };
        let descriptor = image
            .bytes_at(16 * SECTOR, SECTOR as usize)
            .ok()
            .filter(|pvd| pvd.len() == SECTOR as usize && pvd[0] == 1 && &pvd[1..6] == b"CD001")
            .ok_or_else(|| "it is not an ISO 9660 disc image".to_owned())?;
        let root = Record::parse(&descriptor[156..190])
            .ok_or_else(|| "its root folder cannot be read".to_owned())?;
        image.root = (root.sector, root.size);
        Ok(image)
    }

    /// The first `limit` bytes (or fewer, when the file is shorter) of the file at `inside`
    /// (`PS3_GAME/USRDIR/EBOOT.BIN`), whose names are matched without case and without a `;1`.
    /// `None` when the image holds no such file.
    pub(super) fn read(&mut self, inside: &str, limit: usize) -> Result<Option<Vec<u8>>, String> {
        let mut folder = self.root;
        let parts: Vec<&str> = inside.split('/').filter(|part| !part.is_empty()).collect();
        for (at, part) in parts.iter().enumerate() {
            let last = at + 1 == parts.len();
            let Some(found) = self.find(folder, part)? else {
                return Ok(None);
            };
            match (last, found.folder) {
                (true, false) => {
                    let wanted = limit.min(usize::try_from(found.size).unwrap_or(usize::MAX));
                    return self.bytes_at(found.sector * SECTOR, wanted).map(Some);
                }
                (false, true) => folder = (found.sector, found.size),
                _ => return Ok(None),
            }
        }
        Ok(None)
    }

    /// The record named `name` in the folder at `folder`.
    fn find(&mut self, folder: (u64, u64), name: &str) -> Result<Option<Record>, String> {
        let size = usize::try_from(folder.1).map_err(|_| "a folder is too large".to_owned())?;
        let list = self.bytes_at(folder.0 * SECTOR, size)?;
        let mut at = 0;
        while at < list.len() {
            let length = usize::from(list[at]);
            if length == 0 {
                // Records do not cross a sector: the rest of this one is padding.
                at = (at / SECTOR as usize + 1) * SECTOR as usize;
                continue;
            }
            let record = list
                .get(at..at + length)
                .and_then(Record::parse)
                .ok_or_else(|| "a folder of the image cannot be read".to_owned())?;
            if record.name.eq_ignore_ascii_case(name) {
                return Ok(Some(record));
            }
            at += length;
        }
        Ok(None)
    }

    /// `length` bytes from `offset`, which must all be in the image.
    fn bytes_at(&mut self, offset: u64, length: usize) -> Result<Vec<u8>, String> {
        let past =
            || "a record of the image points past its end (an unfinished download?)".to_owned();
        let size = self.file.metadata().map_err(|err| err.to_string())?.len();
        if offset.saturating_add(length as u64) > size {
            return Err(past());
        }
        self.file
            .seek(SeekFrom::Start(offset))
            .map_err(|err| err.to_string())?;
        let mut bytes = vec![0u8; length];
        self.file
            .read_exact(&mut bytes)
            .map_err(|err| err.to_string())?;
        Ok(bytes)
    }
}

/// One directory record: where its file or folder is, how large, and its name without `;1`.
struct Record {
    sector: u64,
    size: u64,
    folder: bool,
    name: String,
}

impl Record {
    fn parse(bytes: &[u8]) -> Option<Self> {
        let length = usize::from(*bytes.get(32)?);
        let name = bytes.get(33..33 + length)?;
        let name = String::from_utf8_lossy(name);
        Some(Self {
            sector: u64::from(u32::from_le_bytes(bytes.get(2..6)?.try_into().ok()?)),
            size: u64::from(u32::from_le_bytes(bytes.get(10..14)?.try_into().ok()?)),
            folder: bytes.get(25)? & 2 != 0,
            name: name.split(';').next().unwrap_or_default().to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use emukeep_testkit::ps3::iso;

    fn image(bytes: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Game.iso");
        std::fs::write(&path, bytes).unwrap();
        (dir, path)
    }

    #[test]
    fn a_file_in_a_folder_is_read_whole_or_its_start() {
        let (_dir, path) = image(&iso(&[
            ("PS3_DISC.SFB", b".SFB"),
            ("PS3_GAME/PARAM.SFO", b"sfo bytes"),
            ("PS3_GAME/USRDIR/EBOOT.BIN", b"SCE\0rest of it"),
        ]));
        let mut image = Iso::open(&path).unwrap();

        assert_eq!(
            image.read("PS3_GAME/PARAM.SFO", 1024).unwrap().as_deref(),
            Some(&b"sfo bytes"[..])
        );
        assert_eq!(
            image
                .read("ps3_game/usrdir/eboot.bin", 4)
                .unwrap()
                .as_deref(),
            Some(&b"SCE\0"[..])
        );
    }

    #[test]
    fn a_file_named_with_its_version_is_found_without_it() {
        let (_dir, path) = image(&iso(&[("PS3_GAME/PARAM.SFO;1", b"sfo")]));

        assert_eq!(
            Iso::open(&path)
                .unwrap()
                .read("PS3_GAME/PARAM.SFO", 10)
                .unwrap()
                .as_deref(),
            Some(&b"sfo"[..])
        );
    }

    #[test]
    fn a_file_or_folder_that_is_not_there_is_none() {
        let (_dir, path) = image(&iso(&[("PS3_GAME/PARAM.SFO", b"sfo")]));
        let mut image = Iso::open(&path).unwrap();

        assert_eq!(image.read("PS3_GAME/USRDIR/EBOOT.BIN", 4).unwrap(), None);
        assert_eq!(image.read("PS3_GAME/PARAM.SFO/X", 4).unwrap(), None);
        assert_eq!(image.read("PS3_GAMES/PARAM.SFO", 4).unwrap(), None);
    }

    #[test]
    fn a_file_that_is_no_iso_9660_image_is_refused() {
        let (_dir, short) = image(b"tiny");
        let (_dir2, zeros) = image(&vec![0u8; 40 * 2048]);

        assert!(Iso::open(&short).is_err());
        assert!(Iso::open(&zeros).is_err());
    }

    #[test]
    fn a_record_that_points_past_the_end_of_the_image_is_refused_not_read() {
        let mut bytes = iso(&[("PS3_GAME/PARAM.SFO", b"sfo")]);
        bytes.truncate(19 * 2048);
        let (_dir, path) = image(&bytes);

        let read = Iso::open(&path).and_then(|mut image| image.read("PS3_GAME/PARAM.SFO", 4));

        assert!(read.is_err(), "{read:?}");
    }
}
