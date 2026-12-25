//! Switch container files built from parts, for tests: an NSP (PFS0), an NCZ and an XCI. They hold
//! what a reader looks at and nothing else, so a test file is a few hundred bytes (an NCZ is
//! 0x4000 bytes of header, and a little over).

/// A PFS0 holding `files`, each a name and its bytes, in order.
#[must_use]
pub fn pfs0(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut names = Vec::new();
    let mut entries = Vec::new();
    let mut offset = 0u64;
    for (name, bytes) in files {
        entries.extend_from_slice(&offset.to_le_bytes());
        entries.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
        entries.extend_from_slice(&u32::try_from(names.len()).expect("small").to_le_bytes());
        entries.extend_from_slice(&0u32.to_le_bytes());
        names.extend_from_slice(name.as_bytes());
        names.push(0);
        offset += bytes.len() as u64;
    }
    let mut out = b"PFS0".to_vec();
    out.extend_from_slice(&u32::try_from(files.len()).expect("small").to_le_bytes());
    out.extend_from_slice(&u32::try_from(names.len()).expect("small").to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&entries);
    out.extend_from_slice(&names);
    for (_, bytes) in files {
        out.extend_from_slice(bytes);
    }
    out
}

/// An NSP with a ticket named after `title_id` (as the rights id: the title id then 16 zeros), a
/// `.nca` and a `.cnmt.nca`, when a title id is given; else just the two NCAs.
#[must_use]
pub fn nsp(title_id: Option<&str>) -> Vec<u8> {
    let ticket = title_id.map(|id| format!("{id}0000000000000000.tik"));
    let mut files: Vec<(&str, &[u8])> = Vec::new();
    if let Some(ticket) = &ticket {
        files.push((ticket, b"ticket"));
    }
    files.push(("0123456789abcdef0123456789abcdef.nca", b"nca data"));
    files.push(("fedcba9876543210fedcba9876543210.cnmt.nca", b"cnmt data"));
    pfs0(&files)
}

/// An NCZ: the 0x4000 bytes of NCA header, `NCZSECTN`, `sections` sections, then `NCZBLOCK` and a
/// block header when `block` is set, and some data.
#[must_use]
pub fn ncz(block: bool, sections: u64) -> Vec<u8> {
    let mut out = vec![0u8; 0x4000];
    out.extend_from_slice(b"NCZSECTN");
    out.extend_from_slice(&sections.to_le_bytes());
    for _ in 0..sections {
        out.extend_from_slice(&[7u8; 0x40]);
    }
    if block {
        out.extend_from_slice(b"NCZBLOCK");
        // version, type, unused, block size exponent, number of blocks, decompressed size.
        out.extend_from_slice(&[2, 1, 0, 17]);
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&0x2_0000u64.to_le_bytes());
        out.extend_from_slice(&8u32.to_le_bytes());
    }
    out.extend_from_slice(b"zstd data");
    out
}

/// An NSZ: an NSP whose NCA is an NCZ, block-compressed or solid.
#[must_use]
pub fn nsz(title_id: Option<&str>, block: bool) -> Vec<u8> {
    let ticket = title_id.map(|id| format!("{id}0000000000000000.tik"));
    let data = ncz(block, 2);
    let mut files: Vec<(&str, &[u8])> = Vec::new();
    if let Some(ticket) = &ticket {
        files.push((ticket, b"ticket"));
    }
    files.push(("0123456789abcdef0123456789abcdef.ncz", &data));
    files.push(("fedcba9876543210fedcba9876543210.cnmt.nca", b"cnmt data"));
    pfs0(&files)
}

/// An HFS0 holding `files`, each a name and its bytes, in order.
#[must_use]
pub fn hfs0(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut names = Vec::new();
    let mut entries = Vec::new();
    let mut offset = 0u64;
    for (name, bytes) in files {
        entries.extend_from_slice(&offset.to_le_bytes());
        entries.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
        entries.extend_from_slice(&u32::try_from(names.len()).expect("small").to_le_bytes());
        entries.extend_from_slice(&0u32.to_le_bytes());
        entries.extend_from_slice(&[0u8; 8]);
        entries.extend_from_slice(&[0u8; 32]);
        names.extend_from_slice(name.as_bytes());
        names.push(0);
        offset += bytes.len() as u64;
    }
    let mut out = b"HFS0".to_vec();
    out.extend_from_slice(&u32::try_from(files.len()).expect("small").to_le_bytes());
    out.extend_from_slice(&u32::try_from(names.len()).expect("small").to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&entries);
    out.extend_from_slice(&names);
    for (_, bytes) in files {
        out.extend_from_slice(bytes);
    }
    out
}

/// An XCI (or XCZ, when `secure` holds an NCZ): the card header, then a root HFS0 whose `secure`
/// partition holds `secure`. `pad_to_valid_end` says whether the file is as long as its header
/// says its valid data is.
#[must_use]
pub fn xci(secure: &[(&str, &[u8])], complete: bool) -> Vec<u8> {
    let secure = hfs0(secure);
    let root = hfs0(&[("secure", &secure)]);
    let hfs0_offset = 0xF000u64;
    let mut out = vec![0u8; usize::try_from(hfs0_offset).expect("small")];
    out[0x100..0x104].copy_from_slice(b"HEAD");
    out[0x130..0x138].copy_from_slice(&hfs0_offset.to_le_bytes());
    out[0x138..0x140].copy_from_slice(&(root.len() as u64).to_le_bytes());
    out.extend_from_slice(&root);
    // The valid data ends at the end of the file, in 0x200 units, less one.
    let units = (out.len() as u64).div_ceil(0x200);
    out.resize(usize::try_from(units * 0x200).expect("small"), 0);
    out[0x118..0x11C].copy_from_slice(&u32::try_from(units - 1).expect("small").to_le_bytes());
    if !complete {
        out.truncate(out.len() - 0x400);
    }
    out
}

/// An XCI with an ordinary game inside.
#[must_use]
pub fn xci_game(complete: bool) -> Vec<u8> {
    xci(
        &[
            ("0123456789abcdef0123456789abcdef.nca", b"nca data"),
            ("fedcba9876543210fedcba9876543210.cnmt.nca", b"cnmt data"),
        ],
        complete,
    )
}

/// An XCZ: an XCI whose secure partition holds an NCZ, block-compressed or solid.
#[must_use]
pub fn xcz(block: bool) -> Vec<u8> {
    let data = ncz(block, 2);
    xci(&[("0123456789abcdef0123456789abcdef.ncz", &data)], true)
}
