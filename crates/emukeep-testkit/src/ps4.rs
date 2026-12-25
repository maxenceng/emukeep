//! PS4 files built from parts, for tests: a `param.sfo` (the same PSF layout as the PS3's) and the
//! first bytes of a PS4 and of a PS3 package. They hold what a reader looks at and nothing else.

use crate::ps3::{Sfo, sfo};

/// What the PS4 keeps of a base game, an update and a DLC in `CATEGORY`.
pub const GAME: &str = "gd";
pub const UPDATE: &str = "gp";
pub const DLC: &str = "ac";

/// The `param.sfo` of a game, an update or a DLC: `title_id`, `category`, `title`, `content_id`
/// (none when `None`) and `version` (none when `None`, as a DLC has none).
#[must_use]
pub fn param_sfo(
    title_id: &str,
    category: &str,
    title: &str,
    content_id: Option<&str>,
    version: Option<&str>,
) -> Vec<u8> {
    let mut entries = vec![
        ("CATEGORY", Sfo::Text(category)),
        ("TITLE", Sfo::Text(title)),
        ("TITLE_ID", Sfo::Text(title_id)),
    ];
    if let Some(content_id) = content_id {
        entries.push(("CONTENT_ID", Sfo::Text(content_id)));
    }
    if let Some(version) = version {
        entries.push(("APP_VER", Sfo::Text(version)));
    }
    sfo(&entries)
}

/// A PS4 package: `\x7FCNT` and `size` bytes in all.
#[must_use]
pub fn pkg(size: usize) -> Vec<u8> {
    let mut out = b"\x7FCNT".to_vec();
    out.resize(size.max(4), 0xAB);
    out
}

/// A file that starts as a PS3 package does.
#[must_use]
pub fn ps3_pkg() -> Vec<u8> {
    let mut out = b"\x7FPKG".to_vec();
    out.resize(0x100, 0);
    out
}

/// Where `pkg_holding` puts its entry table and its `param.sfo`.
const TABLE: usize = 0x1000;
const SFO_AT: usize = 0x2000;

/// A PS4 package of `size` bytes (at least enough for what it holds) whose entry table lists one
/// entry, `param.sfo` (id `0x1000`) holding `sfo`, as shadPS4's reader laid it out: the entry
/// count at `0x10` and the table's offset at `0x18`, big-endian; each entry 32 bytes of id, name
/// offset, two flags, offset and size.
#[must_use]
pub fn pkg_holding(sfo: &[u8], size: usize) -> Vec<u8> {
    let mut out = pkg(SFO_AT + sfo.len());
    out.fill(0);
    out[..4].copy_from_slice(b"\x7FCNT");
    out[0x10..0x14].copy_from_slice(&1u32.to_be_bytes());
    out[0x18..0x1C].copy_from_slice(&u32::try_from(TABLE).expect("fits").to_be_bytes());
    let entry = [
        0x1000u32,
        0,
        0,
        0,
        u32::try_from(SFO_AT).expect("fits"),
        u32::try_from(sfo.len()).expect("an sfo fits"),
    ];
    for (i, word) in entry.iter().enumerate() {
        out[TABLE + i * 4..TABLE + i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out[SFO_AT..SFO_AT + sfo.len()].copy_from_slice(sfo);
    if out.len() < size {
        out.resize(size, 0);
    }
    out
}
