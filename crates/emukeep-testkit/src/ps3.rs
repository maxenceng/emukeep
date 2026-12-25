//! PS3 files built from parts, for tests: a `PARAM.SFO`, the header of a PSN package and an ISO 9660
//! disc image. They hold what a reader looks at and nothing else.

/// A value of a `PARAM.SFO`.
#[derive(Debug, Clone, Copy)]
pub enum Sfo<'a> {
    Text(&'a str),
    Number(u32),
}

/// A `PARAM.SFO` holding `entries`, in order, as the PS3 lays one out: a header, an index, the keys
/// and the values, little endian.
#[must_use]
pub fn sfo(entries: &[(&str, Sfo<'_>)]) -> Vec<u8> {
    let mut keys = Vec::new();
    let mut data = Vec::new();
    let mut index = Vec::new();
    for (key, value) in entries {
        let key_offset = u16::try_from(keys.len()).expect("small");
        keys.extend_from_slice(key.as_bytes());
        keys.push(0);
        let (format, bytes): (u16, Vec<u8>) = match value {
            Sfo::Text(text) => {
                let mut bytes = text.as_bytes().to_vec();
                bytes.push(0);
                (0x0204, bytes)
            }
            Sfo::Number(n) => (0x0404, n.to_le_bytes().to_vec()),
        };
        let max = bytes.len().next_multiple_of(4);
        index.extend_from_slice(&key_offset.to_le_bytes());
        index.extend_from_slice(&format.to_le_bytes());
        index.extend_from_slice(&u32::try_from(bytes.len()).expect("small").to_le_bytes());
        index.extend_from_slice(&u32::try_from(max).expect("small").to_le_bytes());
        index.extend_from_slice(&u32::try_from(data.len()).expect("small").to_le_bytes());
        data.extend_from_slice(&bytes);
        data.resize(data.len() + max - bytes.len(), 0);
    }
    while keys.len() % 4 != 0 {
        keys.push(0);
    }
    let key_table = 20 + index.len();
    let data_table = key_table + keys.len();
    let mut out = b"\0PSF".to_vec();
    out.extend_from_slice(&0x0101_u32.to_le_bytes());
    out.extend_from_slice(&u32::try_from(key_table).expect("small").to_le_bytes());
    out.extend_from_slice(&u32::try_from(data_table).expect("small").to_le_bytes());
    out.extend_from_slice(&u32::try_from(entries.len()).expect("small").to_le_bytes());
    out.extend_from_slice(&index);
    out.extend_from_slice(&keys);
    out.extend_from_slice(&data);
    out
}

/// The `PARAM.SFO` of a game: its title id, title, category (`HG`, `GD`, `DG`) and version.
#[must_use]
pub fn game_sfo(title_id: &str, title: &str, category: &str, version: &str) -> Vec<u8> {
    sfo(&[
        ("APP_VER", Sfo::Text(version)),
        ("ATTRIBUTE", Sfo::Number(0)),
        ("CATEGORY", Sfo::Text(category)),
        ("TITLE", Sfo::Text(title)),
        ("TITLE_ID", Sfo::Text(title_id)),
    ])
}

/// What a PSN package's metadata says it holds: a game (`GameExec`, 5) or game data such as an
/// update or DLC (`GameData`, 4).
pub const GAME_EXEC: u32 = 5;
pub const GAME_DATA: u32 = 4;

/// A PS3 package: its `\x7FPKG` header naming `content_id`, metadata saying `content_type` (none
/// when `None`), and filler, the whole as long as the header says. `truncated` cuts the last bytes
/// off, as an unfinished download is.
#[must_use]
pub fn pkg(content_id: &str, content_type: Option<u32>, truncated: bool) -> Vec<u8> {
    let mut meta = Vec::new();
    let mut packets = 0u32;
    let mut packet = |id: u32, value: u32| {
        meta.extend_from_slice(&id.to_be_bytes());
        meta.extend_from_slice(&4u32.to_be_bytes());
        meta.extend_from_slice(&value.to_be_bytes());
        packets += 1;
    };
    packet(1, 3);
    if let Some(content_type) = content_type {
        packet(2, content_type);
    }
    let size = 0xC0 + meta.len() + 0x100;
    let mut out = vec![0u8; 0xC0];
    out[..4].copy_from_slice(b"\x7FPKG");
    out[4..6].copy_from_slice(&0u16.to_be_bytes());
    out[6..8].copy_from_slice(&1u16.to_be_bytes());
    out[8..12].copy_from_slice(&0xC0u32.to_be_bytes());
    out[12..16].copy_from_slice(&packets.to_be_bytes());
    out[16..20].copy_from_slice(&u32::try_from(meta.len()).expect("small").to_be_bytes());
    out[0x18..0x20].copy_from_slice(&(size as u64).to_be_bytes());
    let id = content_id.as_bytes();
    out[0x30..0x30 + id.len()].copy_from_slice(id);
    out.extend_from_slice(&meta);
    out.resize(size, 0xAB);
    if truncated {
        out.truncate(size - 16);
    }
    out
}

/// The first bytes of a PS4 package.
#[must_use]
pub fn ps4_pkg() -> Vec<u8> {
    let mut out = b"\x7FCNT".to_vec();
    out.resize(0x100, 0);
    out
}

const SECTOR: usize = 2048;

/// An ISO 9660 image holding `files`, each a path (`PS3_GAME/PARAM.SFO`) and its bytes. Folders are
/// made from the paths. Names are written as given, with no `;1`.
#[must_use]
pub fn iso(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut tree = Folder::default();
    for (path, bytes) in files {
        tree.add(&path.split('/').collect::<Vec<_>>(), bytes);
    }
    // Sectors 0-15 are the system area, 16 the primary volume descriptor, 17 the terminator; the
    // tree is laid out after.
    let mut image = vec![0u8; 18 * SECTOR];
    let root = tree.lay_out(&mut image);
    let mut pvd = vec![0u8; SECTOR];
    pvd[0] = 1;
    pvd[1..6].copy_from_slice(b"CD001");
    pvd[6] = 1;
    let both16 = |n: u16| [n.to_le_bytes(), n.to_be_bytes()].concat();
    let both32 = |n: u32| [n.to_le_bytes(), n.to_be_bytes()].concat();
    let sectors = u32::try_from(image.len() / SECTOR).expect("small");
    pvd[80..88].copy_from_slice(&both32(sectors));
    pvd[120..124].copy_from_slice(&both16(1));
    pvd[124..128].copy_from_slice(&both16(1));
    pvd[128..132].copy_from_slice(&both16(u16::try_from(SECTOR).expect("small")));
    pvd[881] = 1;
    let record = record(b"\0", root.0, root.1, true);
    pvd[156..156 + record.len()].copy_from_slice(&record);
    image[16 * SECTOR..17 * SECTOR].copy_from_slice(&pvd);
    image[17 * SECTOR] = 255;
    image[17 * SECTOR + 1..17 * SECTOR + 6].copy_from_slice(b"CD001");
    image[17 * SECTOR + 6] = 1;
    image
}

#[derive(Default)]
struct Folder {
    folders: Vec<(String, Folder)>,
    files: Vec<(String, Vec<u8>)>,
}

impl Folder {
    fn add(&mut self, path: &[&str], bytes: &[u8]) {
        match path {
            [name] => self.files.push(((*name).to_owned(), bytes.to_vec())),
            [name, rest @ ..] => {
                if !self.folders.iter().any(|(known, _)| known == name) {
                    self.folders.push(((*name).to_owned(), Self::default()));
                }
                let folder = self
                    .folders
                    .iter_mut()
                    .find(|(known, _)| known == name)
                    .map(|(_, folder)| folder)
                    .expect("just added");
                folder.add(rest, bytes);
            }
            [] => {}
        }
    }

    /// Writes this folder's files and subfolders, then its own record list, at the end of
    /// `image`. Its sector and size.
    fn lay_out(&self, image: &mut Vec<u8>) -> (u32, u32) {
        let mut records = Vec::new();
        for (name, folder) in &self.folders {
            let (sector, size) = folder.lay_out(image);
            records.push(record(name.as_bytes(), sector, size, true));
        }
        for (name, bytes) in &self.files {
            let sector = append(image, bytes);
            records.push(record(
                name.as_bytes(),
                sector,
                u32::try_from(bytes.len()).expect("small"),
                false,
            ));
        }
        let mut list = record(b"\0", 0, 0, true);
        list.extend(record(b"\x01", 0, 0, true));
        for one in records {
            list.extend(one);
        }
        let size = u32::try_from(list.len().next_multiple_of(SECTOR)).expect("small");
        let sector = append(image, &list);
        // The `.` record names the folder itself.
        let at = sector as usize * SECTOR;
        image[at + 2..at + 6].copy_from_slice(&sector.to_le_bytes());
        image[at + 6..at + 10].copy_from_slice(&sector.to_be_bytes());
        image[at + 10..at + 14].copy_from_slice(&size.to_le_bytes());
        image[at + 14..at + 18].copy_from_slice(&size.to_be_bytes());
        (sector, size)
    }
}

/// Appends `bytes` at the next sector of `image`, taking at least one sector; that sector.
fn append(image: &mut Vec<u8>, bytes: &[u8]) -> u32 {
    let sector = u32::try_from(image.len() / SECTOR).expect("small");
    let taken = bytes.len().div_ceil(SECTOR).max(1) * SECTOR;
    image.extend_from_slice(bytes);
    image.resize(sector as usize * SECTOR + taken, 0);
    sector
}

/// A directory record.
fn record(name: &[u8], sector: u32, size: u32, folder: bool) -> Vec<u8> {
    let length = 33 + name.len() + (1 - name.len() % 2);
    let mut out = vec![0u8; length];
    out[0] = u8::try_from(length).expect("short name");
    out[2..6].copy_from_slice(&sector.to_le_bytes());
    out[6..10].copy_from_slice(&sector.to_be_bytes());
    out[10..14].copy_from_slice(&size.to_le_bytes());
    out[14..18].copy_from_slice(&size.to_be_bytes());
    out[25] = if folder { 2 } else { 0 };
    out[28..32].copy_from_slice(&[1, 0, 0, 1]);
    out[32] = u8::try_from(name.len()).expect("short name");
    out[33..33 + name.len()].copy_from_slice(name);
    out
}

/// A disc image of a game: `PS3_GAME/PARAM.SFO` and an `EBOOT.BIN` that starts `SCE\0` when
/// `decrypted`, and random-looking bytes when not.
#[must_use]
pub fn disc_iso(title_id: &str, title: &str, decrypted: bool) -> Vec<u8> {
    let sfo = game_sfo(title_id, title, "DG", "01.00");
    let eboot = eboot(decrypted);
    iso(&[
        ("PS3_DISC.SFB", b".SFB"),
        ("PS3_GAME/PARAM.SFO", &sfo),
        ("PS3_GAME/USRDIR/EBOOT.BIN", &eboot),
    ])
}

/// An `EBOOT.BIN`: a decrypted one starts `SCE\0`.
#[must_use]
pub fn eboot(decrypted: bool) -> Vec<u8> {
    if decrypted {
        b"SCE\0eboot".to_vec()
    } else {
        b"\x8f\x13\x77\x02eboot".to_vec()
    }
}
