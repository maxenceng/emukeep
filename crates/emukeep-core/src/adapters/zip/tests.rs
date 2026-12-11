use super::*;

/// A zip with `entries`, written by hand: each is stored (method 0) or holds `deflated` bytes
/// that are the entry compressed (method 8) for a fixed text.
struct Entry {
    name: &'static str,
    method: u16,
    data: Vec<u8>,
    size: u32,
}

fn archive(entries: &[Entry], comment: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for entry in entries {
        let offset = u32::try_from(out.len()).expect("small");
        let name = entry.name.as_bytes();
        let compressed = u32::try_from(entry.data.len()).expect("small");
        // Local file header.
        out.extend(b"PK\x03\x04");
        out.extend([20, 0, 0, 0]);
        out.extend(entry.method.to_le_bytes());
        out.extend([0; 4]); // time, date
        out.extend([0; 4]); // crc (not checked)
        out.extend(compressed.to_le_bytes());
        out.extend(entry.size.to_le_bytes());
        out.extend(u16::try_from(name.len()).expect("small").to_le_bytes());
        out.extend([0, 0]);
        out.extend(name);
        out.extend(&entry.data);
        // Central directory header.
        central.extend(b"PK\x01\x02");
        central.extend([20, 0, 20, 0, 0, 0]);
        central.extend(entry.method.to_le_bytes());
        central.extend([0; 4]);
        central.extend([0; 4]);
        central.extend(compressed.to_le_bytes());
        central.extend(entry.size.to_le_bytes());
        central.extend(u16::try_from(name.len()).expect("small").to_le_bytes());
        central.extend([0; 12]); // extra, comment, disk, internal and external attributes
        central.extend(offset.to_le_bytes());
        central.extend(name);
    }
    let directory_at = u32::try_from(out.len()).expect("small");
    let directory_len = u32::try_from(central.len()).expect("small");
    out.extend(&central);
    out.extend(b"PK\x05\x06");
    out.extend([0; 4]);
    let count = u16::try_from(entries.len()).expect("small");
    out.extend(count.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend(directory_len.to_le_bytes());
    out.extend(directory_at.to_le_bytes());
    out.extend(u16::try_from(comment.len()).expect("small").to_le_bytes());
    out.extend(comment);
    out
}

fn stored(name: &'static str, text: &str) -> Entry {
    Entry {
        name,
        method: 0,
        data: text.as_bytes().to_vec(),
        size: u32::try_from(text.len()).expect("small"),
    }
}

fn deflated(name: &'static str, text: &str) -> Entry {
    Entry {
        name,
        method: 8,
        data: miniz_oxide::deflate::compress_to_vec(text.as_bytes(), 6),
        size: u32::try_from(text.len()).expect("small"),
    }
}

#[test]
fn a_stored_and_a_deflated_entry_are_read_by_name() {
    let text = "[60 fps]\npatch=1,EE,00000000,word,00000000\n".repeat(20);
    let zip = Zip::open(archive(
        &[stored("a.pnach", "plain"), deflated("b.pnach", &text)],
        b"",
    ))
    .expect("a zip");

    assert_eq!(zip.read("a.pnach").expect("read"), Some(b"plain".to_vec()));
    assert_eq!(zip.read("b.pnach").expect("read"), Some(text.into_bytes()));
}

#[test]
fn an_entry_that_is_not_there_is_none_and_names_are_exact() {
    let zip = Zip::open(archive(&[stored("A.pnach", "x")], b"")).expect("a zip");
    assert_eq!(zip.read("missing.pnach").expect("read"), None);
    assert_eq!(
        zip.read("a.pnach").expect("read"),
        None,
        "names are case-sensitive"
    );
}

#[test]
fn an_archive_comment_does_not_hide_the_directory() {
    let zip = Zip::open(archive(
        &[stored("a", "x")],
        b"a comment that follows the directory",
    ))
    .expect("a zip");
    assert_eq!(zip.read("a").expect("read"), Some(b"x".to_vec()));
}

#[test]
fn bytes_that_are_not_a_zip_are_refused() {
    for bytes in [&b""[..], b"not a zip at all", b"PK\x05\x06"] {
        assert!(Zip::open(bytes.to_vec()).is_err(), "{bytes:?}");
    }
}

#[test]
fn an_entry_with_a_method_other_than_stored_or_deflated_is_refused_when_read() {
    let mut odd = stored("a", "x");
    odd.method = 14;
    let zip = Zip::open(archive(&[odd, stored("b", "y")], b"")).expect("a zip");
    assert!(zip.read("a").is_err());
    assert_eq!(
        zip.read("b").expect("read"),
        Some(b"y".to_vec()),
        "the others are fine"
    );
}

#[test]
fn an_entry_whose_size_lies_is_refused_not_trusted() {
    let mut liar = deflated("a", "some text some text some text");
    liar.size += 1;
    let zip = Zip::open(archive(&[liar], b"")).expect("a zip");
    assert!(zip.read("a").is_err());

    // A directory that points past the end of the file.
    let mut broken = archive(&[stored("a", "x")], b"");
    let at = broken.len() - 22 + 16;
    broken[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(Zip::open(broken).is_err());
}

#[test]
fn the_zip_a_real_pcsx2_ships_is_read_the_same() {
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/homes/pcsx2-native/home/usr/share/PCSX2/resources/patches.zip"
    ))
    .expect("the fixture");
    let zip = Zip::open(bytes).expect("a zip");

    let pnach = zip
        .read("SCUS-97113_6F8545DB.pnach")
        .expect("read")
        .expect("there");

    let text = String::from_utf8(pnach).expect("utf-8");
    assert!(text.contains("[60 fps]"), "{text}");
}
