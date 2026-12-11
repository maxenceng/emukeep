//! A reader for the zip files emulators ship their content in (PCSX2's `patches.zip`): the
//! central directory, and entries that are stored or deflated. Nothing is written, and nothing is
//! trusted: an offset or a size that does not fit the file is an error, and so is an entry whose
//! inflated size is not the one its directory says.

use std::collections::BTreeMap;
use std::io;

const END_OF_DIRECTORY: &[u8] = b"PK\x05\x06";
const DIRECTORY_ENTRY: &[u8] = b"PK\x01\x02";
const LOCAL_ENTRY: &[u8] = b"PK\x03\x04";

/// What the central directory says of one entry.
#[derive(Debug, Clone, Copy)]
struct Member {
    method: u16,
    compressed: usize,
    size: usize,
    header_at: usize,
}

/// A zip file in memory, with its entries found.
#[derive(Debug)]
pub(super) struct Zip {
    bytes: Vec<u8>,
    members: BTreeMap<String, Member>,
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_owned())
}

fn u16_at(bytes: &[u8], at: usize) -> io::Result<u16> {
    let raw = bytes
        .get(at..at + 2)
        .ok_or_else(|| invalid("a zip is cut short"))?;
    Ok(u16::from_le_bytes([raw[0], raw[1]]))
}

fn u32_at(bytes: &[u8], at: usize) -> io::Result<usize> {
    let raw = bytes
        .get(at..at + 4)
        .ok_or_else(|| invalid("a zip is cut short"))?;
    usize::try_from(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
        .map_err(|_| invalid("a zip offset does not fit"))
}

impl Zip {
    /// Finds the entries of `bytes`; an error when they are not a zip file's.
    pub fn open(bytes: Vec<u8>) -> io::Result<Self> {
        // The end record is the last 22 bytes, or earlier when an archive comment follows it.
        let end = bytes
            .windows(END_OF_DIRECTORY.len())
            .rposition(|window| window == END_OF_DIRECTORY)
            .ok_or_else(|| invalid("not a zip file"))?;
        let count = usize::from(u16_at(&bytes, end + 10)?);
        let directory_len = u32_at(&bytes, end + 12)?;
        let mut at = u32_at(&bytes, end + 16)?;
        let directory_end = at
            .checked_add(directory_len)
            .filter(|&stop| stop <= end)
            .ok_or_else(|| invalid("the directory of a zip is outside it"))?;
        let mut members = BTreeMap::new();
        for _ in 0..count {
            if bytes.get(at..at + 4) != Some(DIRECTORY_ENTRY) || at + 46 > directory_end {
                return Err(invalid("a zip directory entry is malformed"));
            }
            let name_len = usize::from(u16_at(&bytes, at + 28)?);
            let extra_len = usize::from(u16_at(&bytes, at + 30)?);
            let comment_len = usize::from(u16_at(&bytes, at + 32)?);
            let name = bytes
                .get(at + 46..at + 46 + name_len)
                .ok_or_else(|| invalid("a zip name is cut short"))?;
            let member = Member {
                method: u16_at(&bytes, at + 10)?,
                compressed: u32_at(&bytes, at + 20)?,
                size: u32_at(&bytes, at + 24)?,
                header_at: u32_at(&bytes, at + 42)?,
            };
            members
                .entry(String::from_utf8_lossy(name).into_owned())
                .or_insert(member);
            at += 46 + name_len + extra_len + comment_len;
        }
        Ok(Self { bytes, members })
    }

    /// The bytes of the entry called `name` (exactly); `None` when there is none.
    pub fn read(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        let Some(member) = self.members.get(name) else {
            return Ok(None);
        };
        let at = member.header_at;
        if self.bytes.get(at..at + 4) != Some(LOCAL_ENTRY) {
            return Err(invalid(
                "a zip entry's header is not where the directory says",
            ));
        }
        let name_len = usize::from(u16_at(&self.bytes, at + 26)?);
        let extra_len = usize::from(u16_at(&self.bytes, at + 28)?);
        let start = at + 30 + name_len + extra_len;
        let data = start
            .checked_add(member.compressed)
            .and_then(|stop| self.bytes.get(start..stop))
            .ok_or_else(|| invalid("a zip entry is cut short"))?;
        let inflated = match member.method {
            0 => data.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(data, member.size)
                .map_err(|err| invalid(&format!("a zip entry does not inflate: {err:?}")))?,
            other => return Err(invalid(&format!("a zip entry uses method {other}"))),
        };
        if inflated.len() != member.size {
            return Err(invalid("a zip entry is not the size its directory says"));
        }
        Ok(Some(inflated))
    }
}

#[cfg(test)]
mod tests;
