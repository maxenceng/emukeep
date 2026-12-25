//! Wii U files built from parts, for tests, shaped as the real ones are: `code/app.xml` and
//! `meta/meta.xml` of a decrypted title, and the `title.tmd` of a NUS dump.

/// Where a TMD keeps its title id and its title version: after the RSA-2048 signature block
/// (`0x140` bytes) and the issuer, version, CRL and system version fields of the header.
const TMD_TITLE_ID_AT: usize = 0x18C;
const TMD_VERSION_AT: usize = 0x1DC;
const TMD_CONTENT_COUNT_AT: usize = 0x1DE;
/// The header (signature block, header and the content info records) and each content record.
const TMD_HEADER: usize = 0xB04;
const TMD_CONTENT: usize = 0x30;

/// The `title.tmd` of `title_id` (sixteen hex digits) at `version`, holding `contents` content
/// records, as long as a real one: signature type RSA-2048 SHA-256, the title id (big-endian
/// `u64`) at `0x18C`, the version (`u16`) at `0x1DC` and the content count after it.
#[must_use]
pub fn tmd(title_id: &str, version: u16, contents: u16) -> Vec<u8> {
    let id = u64::from_str_radix(title_id, 16).expect("a title id");
    let mut out = vec![0; TMD_HEADER + TMD_CONTENT * usize::from(contents)];
    out[..4].copy_from_slice(&0x0001_0004u32.to_be_bytes());
    out[0x140..0x140 + 6].copy_from_slice(b"Root-C");
    out[TMD_TITLE_ID_AT..TMD_TITLE_ID_AT + 8].copy_from_slice(&id.to_be_bytes());
    out[TMD_VERSION_AT..TMD_VERSION_AT + 2].copy_from_slice(&version.to_be_bytes());
    out[TMD_CONTENT_COUNT_AT..TMD_CONTENT_COUNT_AT + 2].copy_from_slice(&contents.to_be_bytes());
    out
}

/// The `code/app.xml` of a title: `title_id` as the console writes it (capitals) and `version` in
/// decimal.
#[must_use]
pub fn app_xml(title_id: &str, version: u32) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<app type=\"complex\" access=\"777\">\n  <version type=\"unsignedInt\" length=\"4\">16</version>\n  <os_version type=\"hexBinary\" length=\"8\">000500101000400A</os_version>\n  <title_id type=\"hexBinary\" length=\"8\">{}</title_id>\n  <title_version type=\"unsignedInt\" length=\"4\">{version}</title_version>\n  <sdk_version type=\"unsignedInt\" length=\"4\">21215</sdk_version>\n  <app_type type=\"hexBinary\" length=\"4\">80000000</app_type>\n  <group_id type=\"hexBinary\" length=\"4\">00000400</group_id>\n</app>\n",
        title_id.to_ascii_uppercase()
    )
}

/// The `meta/meta.xml` of a title, with `longname_en` as given (it may hold a line break).
#[must_use]
pub fn meta_xml(long_name_en: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<menu type=\"complex\" access=\"777\">\n  <version type=\"unsignedInt\" length=\"4\">33</version>\n  <longname_ja type=\"string\" length=\"512\">Nihongo</longname_ja>\n  <longname_en type=\"string\" length=\"512\">{long_name_en}</longname_en>\n  <shortname_en type=\"string\" length=\"256\">Short</shortname_en>\n</menu>\n"
    )
}
