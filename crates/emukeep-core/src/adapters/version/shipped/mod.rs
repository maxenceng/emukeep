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
pub const SHIPPED: &[ShippedTable] = &[
    ShippedTable {
        name: "azahar",
        scheme: VersionScheme::DottedPre,
        text: include_str!("data/azahar.toml"),
    },
    ShippedTable {
        name: "cemu",
        scheme: VersionScheme::Dotted,
        text: include_str!("data/cemu.toml"),
    },
    ShippedTable {
        name: "eden",
        scheme: VersionScheme::DottedRc,
        text: include_str!("data/eden.toml"),
    },
    ShippedTable {
        name: "dolphin",
        scheme: VersionScheme::YearMonth,
        text: include_str!("data/dolphin.toml"),
    },
    ShippedTable {
        name: "duckstation",
        scheme: VersionScheme::CommitsSinceTag,
        text: include_str!("data/duckstation.toml"),
    },
    ShippedTable {
        name: "emudeck",
        scheme: VersionScheme::Dotted,
        text: include_str!("data/emudeck.toml"),
    },
    ShippedTable {
        name: "retroarch",
        scheme: VersionScheme::Dotted,
        text: include_str!("data/retroarch.toml"),
    },
    ShippedTable {
        name: "rpcs3",
        scheme: VersionScheme::NumberedBuild,
        text: include_str!("data/rpcs3.toml"),
    },
    ShippedTable {
        name: "ryubing",
        scheme: VersionScheme::Dotted,
        text: include_str!("data/ryubing.toml"),
    },
    ShippedTable {
        name: "pcsx2",
        scheme: VersionScheme::DottedTag,
        text: include_str!("data/pcsx2.toml"),
    },
];

/// Azahar's tables.
pub fn azahar() -> &'static VersionTables {
    static AZAHAR: OnceLock<VersionTables> = OnceLock::new();
    AZAHAR.get_or_init(|| shipped("azahar"))
}

/// Cemu's tables, which hold only the SDL it reads input through.
pub fn cemu() -> &'static VersionTables {
    static CEMU: OnceLock<VersionTables> = OnceLock::new();
    CEMU.get_or_init(|| shipped("cemu"))
}

/// Eden's tables.
pub fn eden() -> &'static VersionTables {
    static EDEN: OnceLock<VersionTables> = OnceLock::new();
    EDEN.get_or_init(|| shipped("eden"))
}

/// Dolphin's tables.
pub fn dolphin() -> &'static VersionTables {
    static DOLPHIN: OnceLock<VersionTables> = OnceLock::new();
    DOLPHIN.get_or_init(|| shipped("dolphin"))
}

/// EmuDeck's tables.
pub fn emudeck() -> &'static VersionTables {
    static EMUDECK: OnceLock<VersionTables> = OnceLock::new();
    EMUDECK.get_or_init(|| shipped("emudeck"))
}

/// PCSX2's tables.
pub fn pcsx2() -> &'static VersionTables {
    static PCSX2: OnceLock<VersionTables> = OnceLock::new();
    PCSX2.get_or_init(|| shipped("pcsx2"))
}

/// DuckStation's tables.
pub fn duckstation() -> &'static VersionTables {
    static DUCKSTATION: OnceLock<VersionTables> = OnceLock::new();
    DUCKSTATION.get_or_init(|| shipped("duckstation"))
}

/// RetroArch's tables.
pub fn retroarch() -> &'static VersionTables {
    static RETROARCH: OnceLock<VersionTables> = OnceLock::new();
    RETROARCH.get_or_init(|| shipped("retroarch"))
}

/// RPCS3's tables, which hold only what `import` asks: the disc images it boots as they are.
pub fn rpcs3() -> &'static VersionTables {
    static RPCS3: OnceLock<VersionTables> = OnceLock::new();
    RPCS3.get_or_init(|| shipped("rpcs3"))
}

/// Ryubing's tables.
pub fn ryubing() -> &'static VersionTables {
    static RYUBING: OnceLock<VersionTables> = OnceLock::new();
    RYUBING.get_or_init(|| shipped("ryubing"))
}

fn shipped(name: &str) -> VersionTables {
    let table = SHIPPED
        .iter()
        .find(|table| table.name == name)
        .expect("the tables are shipped");
    VersionTables::parse(table.scheme, table.text)
        .expect("the shipped tables parse; a test checks it")
}

#[cfg(test)]
mod azahar_tests;
#[cfg(test)]
mod dolphin_tests;
#[cfg(test)]
mod duckstation_tests;
#[cfg(test)]
mod eden_tests;
#[cfg(test)]
mod pcsx2_tests;
#[cfg(test)]
mod retroarch_tests;
#[cfg(test)]
mod rpcs3_tests;
#[cfg(test)]
mod ryubing_tests;
#[cfg(test)]
mod tests;
