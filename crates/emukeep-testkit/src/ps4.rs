use crate::ps3::{Sfo, sfo};

pub const GAME: &str = "gd";
pub const UPDATE: &str = "gp";
pub const DLC: &str = "ac";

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

#[must_use]
pub fn pkg(size: usize) -> Vec<u8> {
    let mut out = b"\x7FCNT".to_vec();
    out.resize(size.max(4), 0xAB);
    out
}

#[must_use]
pub fn ps3_pkg() -> Vec<u8> {
    let mut out = b"\x7FPKG".to_vec();
    out.resize(0x100, 0);
    out
}

const TABLE: usize = 0x1000;
const SFO_AT: usize = 0x2000;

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
