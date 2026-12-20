//! The version of a Ryubing build, read from the text of its binary without starting it.
//!
//! Ryubing's builds are one native executable that carries the version resource of each assembly
//! in it, in UTF-16: `ProductName`, the assembly's name, `ProductVersion`, and the version as
//! `<major>.<minor>.<patch>+<commit>` (`1.4.15+5716537`), read from the tarballs of Canary 1.4.15,
//! stable 1.4.0 and 1.3.3. The libraries in it have their own, so only the block whose product is
//! `Ryujinx` is read. `ReleaseInformation.BuildVersion`, which names the build in the About window,
//! is a constant the build fills and is not told from other text in the file.

use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;

use crate::adapters::version::{Version, VersionScheme};

/// `ProductName` as the resource spells it, in UTF-16LE.
const MARKER: &[u8] = b"P\0r\0o\0d\0u\0c\0t\0N\0a\0m\0e\0";

/// How far past the marker the block's three names and the version are: the longest the
/// version resource of the build has is under 100 bytes.
const BLOCK: usize = 160;

/// The release the binary at `path` is, when it holds one release's name and no other.
pub(super) fn version_of(path: &Path) -> Option<Version> {
    scan(BufReader::with_capacity(64 * 1024, File::open(path).ok()?))
}

/// The release `reader` holds the name of. Two different releases are not one answer, so they are
/// none.
pub(super) fn scan(mut reader: impl Read) -> Option<Version> {
    let mut found = std::collections::BTreeSet::new();
    let mut window: Vec<u8> = Vec::new();
    let mut chunk = vec![0_u8; 256 * 1024];
    let mut done = false;
    while !done {
        let read = match reader.read(&mut chunk) {
            Ok(0) => {
                done = true;
                0
            }
            Ok(read) => read,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        };
        window.extend_from_slice(&chunk[..read]);
        // A block that starts in the last `BLOCK` bytes may go on in the next chunk: it is read
        // from the start of the next window.
        let readable = if done {
            window.len()
        } else {
            window.len().saturating_sub(BLOCK)
        };
        let mut from = 0;
        while let Some(at) = find(&window[from..], MARKER) {
            let start = from + at;
            if start >= readable {
                break;
            }
            if let Some(version) = block(&window[start..window.len().min(start + BLOCK)]) {
                found.insert(version);
            }
            from = start + MARKER.len();
        }
        if !done {
            let keep = window.len() - readable;
            window.drain(..window.len() - keep);
        }
    }
    let mut releases = found.into_iter();
    match (releases.next(), releases.next()) {
        (Some(version), None) => Some(version),
        _ => None,
    }
}

/// The version of the block that starts at `ProductName`, when the product is `Ryujinx`.
fn block(bytes: &[u8]) -> Option<Version> {
    let mut texts = utf16_runs(bytes).into_iter();
    let (name, product, label, version) =
        (texts.next()?, texts.next()?, texts.next()?, texts.next()?);
    if name != "ProductName" || product != "Ryujinx" || label != "ProductVersion" {
        return None;
    }
    let release = version.split_once('+').map_or(version.as_str(), |(v, _)| v);
    if !release.contains('.') {
        return None;
    }
    VersionScheme::Dotted.parse(release)
}

/// The runs of three printable ASCII characters or more that `bytes` holds as UTF-16LE, read from
/// the start, whatever header bytes lie between them.
fn utf16_runs(bytes: &[u8]) -> Vec<String> {
    let mut runs = Vec::new();
    let mut current = String::new();
    let mut i = 0;
    while i + 1 < bytes.len() {
        let (low, high) = (bytes[i], bytes[i + 1]);
        if high == 0 && (0x20..0x7f).contains(&low) {
            current.push(char::from(low));
            i += 2;
        } else {
            if current.len() >= 3 {
                runs.push(std::mem::take(&mut current));
            }
            current.clear();
            // A header byte may sit on either parity: step by one when a run is not going.
            i += 1;
        }
    }
    if current.len() >= 3 {
        runs.push(current);
    }
    runs
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    /// The resource block of an assembly as the tarballs hold it: names and the header bytes
    /// between them.
    fn block_of(product: &str, version: &str) -> Vec<u8> {
        let mut bytes = utf16("ProductName");
        bytes.extend([0, 0, 0, 0]);
        bytes.extend(utf16(product));
        bytes.extend([0, 0, b'@', 0, 0x0e, 0, 1, 0]);
        bytes.extend(utf16("ProductVersion"));
        bytes.extend([0, 0, 0, 0]);
        bytes.extend(utf16(version));
        bytes.extend([0, 0, b':', 0, 9, 0, 1, 0]);
        bytes.extend(utf16("Assembly Version"));
        bytes
    }

    fn version(text: &str) -> Option<Version> {
        VersionScheme::Dotted.parse(text)
    }

    fn scan_bytes(bytes: &[u8]) -> Option<Version> {
        scan(bytes)
    }

    #[test]
    fn the_product_version_of_the_ryujinx_block_is_the_build() {
        for (text, release) in [
            ("1.4.15+5716537", "1.4.15"),
            ("1.4.0+a2b8127", "1.4.0"),
            ("1.3.3+e2143d4", "1.3.3"),
            ("1.3.3", "1.3.3"),
        ] {
            let mut bytes = b"\x7fELF\0".to_vec();
            bytes.extend(block_of("Ryujinx", text));
            bytes.extend(block_of("Ryujinx.Audio", "9.9.9+x"));
            assert_eq!(scan_bytes(&bytes), version(release), "{text}");
        }
    }

    #[test]
    fn a_library_a_non_version_and_two_releases_are_no_version() {
        assert_eq!(
            scan_bytes(&block_of("Humanizer", "3.0.10+90f0cb1d74")),
            None
        );
        assert_eq!(scan_bytes(&block_of("Ryujinx", "next+abc")), None);
        assert_eq!(scan_bytes(&block_of("Ryujinx", "1234+abc")), None);
        let mut two = block_of("Ryujinx", "1.4.0+a");
        two.extend(block_of("Ryujinx", "1.4.1+b"));
        assert_eq!(scan_bytes(&two), None);
        let mut twice = block_of("Ryujinx", "1.4.0+a");
        twice.extend(block_of("Ryujinx", "1.4.0+a"));
        assert_eq!(scan_bytes(&twice), version("1.4.0"));
        assert_eq!(scan_bytes(b""), None);
        assert_eq!(
            scan_bytes(b"ProductName Ryujinx ProductVersion 1.4.0"),
            None
        );
    }

    #[test]
    fn a_block_cut_by_the_end_of_a_read_is_still_read() {
        // The block starts a few bytes before the end of the first 256 KiB chunk.
        let mut bytes = vec![0xaa; 256 * 1024 - 20];
        bytes.extend(block_of("Ryujinx", "1.4.15+5716537"));
        bytes.extend(vec![0xbb; 1000]);
        assert_eq!(scan_bytes(&bytes), version("1.4.15"));
        // And a block at the very end of the file.
        let mut tail = vec![0xaa; 300_000];
        tail.extend(block_of("Ryujinx", "1.4.15+5716537"));
        assert_eq!(scan_bytes(&tail), version("1.4.15"));
    }
}
