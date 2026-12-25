//! Reading a Switch container far enough to say whether it is whole, which title its ticket
//! names, and whether its compressed NCAs are block-compressed.
//!
//! An NSP or NSZ is a PFS0: `PFS0`, a file count, the size of the name table and 4 reserved bytes,
//! then 0x18 bytes for each file (offset, size, name offset, 4 reserved), the name table, and the
//! data, whose offsets count from its start. An XCI or XCZ has `HEAD` at 0x100, the end of its
//! valid data at 0x118 (a 0x200-byte unit, counted from 0, so the data is that plus one units
//! long) and its root HFS0 at the offset at 0x130; an HFS0 is a PFS0 with 0x40 bytes for each file
//! (offset, size, name offset, hashed size, 8 reserved, a 32-byte hash), and the root holds one
//! HFS0 for each partition.
//!
//! An NCZ, the compressed form of an NCA that nsz writes, is the NCA's first 0x4000 bytes as they
//! are, then `NCZSECTN`, a u64 section count and 0x40 bytes for each section, then, only when it was
//! compressed in blocks, `NCZBLOCK` and the block header; a solid one has the compressed stream
//! right there. That is what nsz's own decompressor reads (`Decompressor.py`, `Header.py`), and
//! what tells the two apart: Eden reads only the block form.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use crate::adapters::SwitchTitleId;

/// How an NCZ is compressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compression {
    /// Nothing in the file is an NCZ, or every NCZ is compressed in blocks.
    Blocks,
    /// At least one NCZ is a single compressed stream.
    Solid,
}

/// What reading a container found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inspection {
    /// The title id the ticket of an NSP is named after, when it holds one.
    pub ticket_title: Option<SwitchTitleId>,
    pub compression: Compression,
}

/// The size of an NCA header, which an NCZ keeps as it was before its own headers.
const NCA_HEADER: u64 = 0x4000;

/// Reads the container at `path`, an NSP or NSZ (`xci` false) or an XCI or XCZ. The reason is the
/// text a failed import gives.
pub fn inspect(path: &Path, xci: bool) -> Result<Inspection, String> {
    let mut file = File::open(path).map_err(|err| format!("it cannot be read: {err}"))?;
    let length = file
        .metadata()
        .map_err(|err| format!("it cannot be read: {err}"))?
        .len();
    let mut reader = Reader {
        file: &mut file,
        length,
    };
    if xci { reader.xci() } else { reader.nsp() }
}

/// One entry of a PFS0 or HFS0: where its data is in the file, and its name.
struct Entry {
    name: String,
    offset: u64,
    size: u64,
}

struct Reader<'a> {
    file: &'a mut File,
    length: u64,
}

impl Reader<'_> {
    fn bytes(&mut self, at: u64, count: u64) -> Result<Vec<u8>, String> {
        let end = at.checked_add(count).filter(|end| *end <= self.length);
        if end.is_none() {
            return Err(PAST_THE_END.to_owned());
        }
        let mut bytes = vec![0; usize::try_from(count).map_err(|_| PAST_THE_END.to_owned())?];
        self.file
            .seek(SeekFrom::Start(at))
            .and_then(|_| self.file.read_exact(&mut bytes))
            .map_err(|err| format!("it cannot be read: {err}"))?;
        Ok(bytes)
    }

    /// The entries of the PFS0 (`entry_size` 0x18) or HFS0 (0x40) at `at`, with their offsets made
    /// absolute, and whether the data they name is all in the file.
    fn table(&mut self, at: u64, magic: &[u8; 4], entry_size: u64) -> Result<Vec<Entry>, String> {
        let head = self.bytes(at, 16)?;
        if &head[..4] != magic {
            return Err(format!(
                "it is not a {} file: no {} magic",
                if entry_size == 0x18 {
                    "NSP"
                } else {
                    "partition"
                },
                String::from_utf8_lossy(magic)
            ));
        }
        let count = u64::from(u32_at(&head, 4));
        let names_size = u64::from(u32_at(&head, 8));
        let entries = self.bytes(at + 16, count * entry_size)?;
        let names = self.bytes(at + 16 + count * entry_size, names_size)?;
        let data = at + 16 + count * entry_size + names_size;
        let mut found = Vec::new();
        for raw in entries.chunks(usize::try_from(entry_size).map_err(|_| PAST_THE_END.to_owned())?)
        {
            let name_at = usize::try_from(u32_at(raw, 16)).map_err(|_| PAST_THE_END.to_owned())?;
            let name = names
                .get(name_at..)
                .map(|rest| rest.split(|byte| *byte == 0).next().unwrap_or_default())
                .map(|name| String::from_utf8_lossy(name).into_owned())
                .ok_or_else(|| PAST_THE_END.to_owned())?;
            let (offset, size) = (u64_at(raw, 0), u64_at(raw, 8));
            let end = data
                .checked_add(offset)
                .and_then(|start| start.checked_add(size));
            if end.is_none_or(|end| end > self.length) {
                return Err(PAST_THE_END.to_owned());
            }
            found.push(Entry {
                name,
                offset: data + offset,
                size,
            });
        }
        Ok(found)
    }

    fn nsp(&mut self) -> Result<Inspection, String> {
        let entries = self.table(0, b"PFS0", 0x18)?;
        if !entries.iter().any(|entry| is_content(&entry.name)) {
            return Err("it holds no .nca or .ncz file: it is not a Switch package".to_owned());
        }
        let ticket_title = entries.iter().find_map(|entry| ticket_title(&entry.name));
        let compression = self.compression(&entries)?;
        Ok(Inspection {
            ticket_title,
            compression,
        })
    }

    fn xci(&mut self) -> Result<Inspection, String> {
        let header = self.bytes(0, 0x140).ok();
        let Some(header) = header.filter(|header| &header[0x100..0x104] == b"HEAD") else {
            return Err("it is not an XCI: no HEAD magic at 0x100".to_owned());
        };
        let valid = (u64::from(u32_at(&header, 0x118)) + 1) * 0x200;
        if valid > self.length {
            return Err(PAST_THE_END.to_owned());
        }
        // A partition tree that cannot be read is not a reason to refuse the file: it is read
        // only to find out whether the compression is in blocks, and `nsz` is the judge of the rest.
        let compression = self
            .partitions(u64_at(&header, 0x130))
            .and_then(|entries| self.compression(&entries))
            .unwrap_or(Compression::Solid);
        Ok(Inspection {
            ticket_title: None,
            compression,
        })
    }

    /// The files of every partition of the root HFS0 at `root`.
    fn partitions(&mut self, root: u64) -> Result<Vec<Entry>, String> {
        let mut files = Vec::new();
        for partition in self.table(root, b"HFS0", 0x40)? {
            files.extend(self.table(partition.offset, b"HFS0", 0x40)?);
        }
        Ok(files)
    }

    /// Whether every NCZ among `entries` is compressed in blocks.
    fn compression(&mut self, entries: &[Entry]) -> Result<Compression, String> {
        for entry in entries
            .iter()
            .filter(|entry| entry.name.to_lowercase().ends_with(".ncz"))
        {
            if !self.blocks(entry)? {
                return Ok(Compression::Solid);
            }
        }
        Ok(Compression::Blocks)
    }

    fn blocks(&mut self, ncz: &Entry) -> Result<bool, String> {
        let not_ncz = || format!("{} is not an NCZ: no NCZSECTN after its header", ncz.name);
        if ncz.size < NCA_HEADER + 16 {
            return Err(not_ncz());
        }
        let head = self.bytes(ncz.offset + NCA_HEADER, 16)?;
        if &head[..8] != b"NCZSECTN" {
            return Err(not_ncz());
        }
        let after = (NCA_HEADER + 16)
            .checked_add(u64_at(&head, 8).saturating_mul(0x40))
            .filter(|after| after + 8 <= ncz.size)
            .ok_or_else(not_ncz)?;
        Ok(self.bytes(ncz.offset + after, 8)? == b"NCZBLOCK")
    }
}

const PAST_THE_END: &str =
    "its data runs past the end of the file: the download is cut short or the file is damaged";

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    bytes
        .get(at..at + 4)
        .and_then(|part| part.try_into().ok())
        .map_or(0, u32::from_le_bytes)
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    bytes
        .get(at..at + 8)
        .and_then(|part| part.try_into().ok())
        .map_or(0, u64::from_le_bytes)
}

/// Whether the name is an NCA or the compressed form of one.
fn is_content(name: &str) -> bool {
    let name = name.to_lowercase();
    name.ends_with(".nca") || name.ends_with(".ncz")
}

/// The title id a ticket's name starts with: `<rights id>.tik`, where the rights id is the title id
/// and 16 more digits.
fn ticket_title(name: &str) -> Option<SwitchTitleId> {
    let stem = name.to_lowercase().strip_suffix(".tik")?.to_owned();
    SwitchTitleId::parse(stem.get(..16)?)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use emukeep_testkit::switch;

    use super::*;

    fn file(name: &str, bytes: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join(name);
        fs::write(&path, bytes).expect("write");
        (dir, path)
    }

    fn nsp(bytes: &[u8]) -> Result<Inspection, String> {
        let (_dir, path) = file("a.nsp", bytes);
        inspect(&path, false)
    }

    fn xci(bytes: &[u8]) -> Result<Inspection, String> {
        let (_dir, path) = file("a.xci", bytes);
        inspect(&path, true)
    }

    #[test]
    fn a_whole_nsp_gives_the_title_its_ticket_is_named_after() {
        let found = nsp(&switch::nsp(Some("0100AAAA00000800"))).expect("whole");

        assert_eq!(
            found
                .ticket_title
                .map(|id| id.as_str().to_owned())
                .as_deref(),
            Some("0100AAAA00000800")
        );
        assert_eq!(found.compression, Compression::Blocks);
    }

    #[test]
    fn an_nsp_without_a_ticket_has_no_title() {
        assert_eq!(nsp(&switch::nsp(None)).expect("whole").ticket_title, None);
    }

    #[test]
    fn a_file_that_is_not_a_pfs0_is_refused() {
        let reason = nsp(b"NOPE and then some more bytes to be long enough").expect_err("no PFS0");

        assert!(reason.contains("PFS0"), "{reason}");
    }

    #[test]
    fn an_nsp_cut_short_is_refused_whether_in_its_header_or_its_data() {
        let whole = switch::nsp(Some("0100AAAA00000000"));

        let in_data = nsp(&whole[..whole.len() - 3]).expect_err("data past the end");
        let in_header = nsp(&whole[..20]).expect_err("header past the end");

        assert!(in_data.contains("past the end of the file"), "{in_data}");
        assert!(
            in_header.contains("past the end of the file"),
            "{in_header}"
        );
    }

    #[test]
    fn an_nsp_that_loses_exactly_nothing_is_whole() {
        let whole = switch::nsp(Some("0100AAAA00000000"));

        assert!(nsp(&whole).is_ok());
        assert!(nsp(&whole[..whole.len() - 1]).is_err(), "one byte short");
    }

    #[test]
    fn an_nsp_with_no_nca_or_ncz_is_refused() {
        let reason = nsp(&switch::pfs0(&[("readme.txt", b"hello")])).expect_err("no NCA");

        assert!(reason.contains(".nca or .ncz"), "{reason}");
    }

    #[test]
    fn a_block_compressed_nsz_is_blocks_and_a_solid_one_is_solid() {
        let blocks = nsp(&switch::nsz(Some("0100AAAA00000000"), true)).expect("whole");
        let solid = nsp(&switch::nsz(Some("0100AAAA00000000"), false)).expect("whole");

        assert_eq!(blocks.compression, Compression::Blocks);
        assert_eq!(solid.compression, Compression::Solid);
    }

    #[test]
    fn an_ncz_without_its_section_header_is_refused() {
        let broken = vec![0u8; 0x4100];
        let reason = nsp(&switch::pfs0(&[("a.ncz", &broken)])).expect_err("no NCZSECTN");

        assert!(reason.contains("NCZSECTN"), "{reason}");
    }

    #[test]
    fn a_whole_xci_is_whole_and_has_no_ticket_title() {
        let found = xci(&switch::xci_game(true)).expect("whole");

        assert_eq!(found.ticket_title, None);
    }

    #[test]
    fn an_xci_without_the_head_magic_is_refused() {
        let mut bytes = switch::xci_game(true);
        bytes[0x100..0x104].copy_from_slice(b"NOPE");

        let reason = xci(&bytes).expect_err("no HEAD");

        assert!(reason.contains("HEAD"), "{reason}");
    }

    #[test]
    fn an_xci_whose_valid_data_runs_past_the_end_is_refused_to_the_byte() {
        let whole = switch::xci_game(true);

        assert!(xci(&whole).is_ok());
        let reason = xci(&whole[..whole.len() - 1]).expect_err("one byte short");
        assert!(reason.contains("past the end of the file"), "{reason}");
        assert!(xci(&switch::xci_game(false)).is_err());
    }

    #[test]
    fn an_xci_shorter_than_its_header_is_refused() {
        let reason = xci(&[0u8; 0x80]).expect_err("too short");

        assert!(reason.contains("HEAD"), "{reason}");
    }

    #[test]
    fn an_xcz_is_blocks_or_solid_by_the_ncz_in_its_secure_partition() {
        assert_eq!(
            xci(&switch::xcz(true)).expect("whole").compression,
            Compression::Blocks
        );
        assert_eq!(
            xci(&switch::xcz(false)).expect("whole").compression,
            Compression::Solid
        );
    }

    #[test]
    fn an_xcz_whose_partitions_cannot_be_read_counts_as_solid() {
        let mut bytes = switch::xcz(true);
        bytes[0x130..0x138].copy_from_slice(&0xFFFF_FFF0u64.to_le_bytes());

        assert_eq!(xci(&bytes).expect("whole").compression, Compression::Solid);
    }
}
