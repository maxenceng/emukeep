use std::collections::BTreeSet;
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;

use super::version::{Version, VersionScheme};

#[derive(Debug, Clone, Copy)]
pub(super) struct BuildName {
    pub prefix: &'static str,
    pub suffix: &'static str,
    pub scheme: VersionScheme,
    pub dotted: bool,
    pub accepts: fn(&str) -> bool,
}

pub(super) fn any(_: &str) -> bool {
    true
}

const LONGEST: usize = 48;

pub(super) fn version_of(path: &Path, name: &BuildName) -> Option<Version> {
    scan(
        BufReader::with_capacity(64 * 1024, File::open(path).ok()?),
        name,
    )
}

pub(super) fn scan(mut reader: impl Read, name: &BuildName) -> Option<Version> {
    let mut found = BTreeSet::new();
    let mut token: Vec<u8> = Vec::with_capacity(4 * LONGEST);
    let mut chunk = [0_u8; 64 * 1024];
    loop {
        let read = match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => read,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        };
        for &byte in &chunk[..read] {
            if byte == 0 {
                if let Some(version) = release(&token, name) {
                    found.insert(version);
                }
                token.clear();
            } else {
                if token.len() == 4 * LONGEST {
                    token.drain(..3 * LONGEST);
                }
                token.push(byte);
            }
        }
    }
    if let Some(version) = release(&token, name) {
        found.insert(version);
    }
    let mut releases = found.into_iter();
    match (releases.next(), releases.next()) {
        (Some(version), None) => Some(version),
        _ => None,
    }
}

fn release(text: &[u8], name: &BuildName) -> Option<Version> {
    let prefix = name.prefix.as_bytes();
    let start = if prefix.is_empty() {
        0
    } else {
        text.windows(prefix.len())
            .rposition(|window| window == prefix)?
    };
    if start
        .checked_sub(1)
        .is_some_and(|before| text[before].is_ascii_graphic() || text[before] == b' ')
    {
        return None;
    }
    let version = std::str::from_utf8(&text[start + prefix.len()..])
        .ok()?
        .strip_suffix(name.suffix)?;
    if (name.dotted && !version.contains('.')) || !(name.accepts)(version) {
        return None;
    }
    name.scheme.parse(version)
}
