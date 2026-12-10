//! The version tables compiled into the binary.

use std::sync::OnceLock;

use super::{VersionScheme, VersionTables};

/// A table file shipped with the binary, and how its adapter reads versions.
pub struct ShippedTable {
    pub name: &'static str,
    pub scheme: VersionScheme,
    pub text: &'static str,
}

/// Every table file shipped.
pub const SHIPPED: &[ShippedTable] = &[ShippedTable {
    name: "eden",
    scheme: VersionScheme::DottedRc,
    text: include_str!("data/eden.toml"),
}];

/// Eden's tables.
pub fn eden() -> &'static VersionTables {
    static EDEN: OnceLock<VersionTables> = OnceLock::new();
    EDEN.get_or_init(|| {
        VersionTables::parse(SHIPPED[0].scheme, SHIPPED[0].text)
            .expect("the shipped Eden tables parse; a test checks it")
    })
}

#[cfg(test)]
mod tests;
