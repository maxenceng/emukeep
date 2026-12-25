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
