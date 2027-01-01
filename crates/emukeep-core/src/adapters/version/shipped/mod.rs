use std::sync::OnceLock;

use super::{TableError, VersionScheme, VersionTables};

pub struct ShippedTable {
    pub name: &'static str,
    pub scheme: VersionScheme,
    pub text: &'static str,
    parsed: OnceLock<Result<VersionTables, TableError>>,
}

impl ShippedTable {
    const fn new(name: &'static str, scheme: VersionScheme, text: &'static str) -> Self {
        Self {
            name,
            scheme,
            text,
            parsed: OnceLock::new(),
        }
    }

    pub fn tables(&self) -> Result<&VersionTables, TableError> {
        self.parsed
            .get_or_init(|| {
                VersionTables::parse(self.scheme, self.text).map_err(|err| TableError {
                    message: format!(
                        "{} (in the version table shipped for {})",
                        err.message, self.name
                    ),
                    ..err
                })
            })
            .as_ref()
            .map_err(Clone::clone)
    }
}

pub static AZAHAR: ShippedTable = ShippedTable::new(
    "azahar",
    VersionScheme::DottedPre,
    include_str!("data/azahar.toml"),
);
pub static CEMU: ShippedTable = ShippedTable::new(
    "cemu",
    VersionScheme::Dotted,
    include_str!("data/cemu.toml"),
);
pub static EDEN: ShippedTable = ShippedTable::new(
    "eden",
    VersionScheme::DottedRc,
    include_str!("data/eden.toml"),
);
pub static DOLPHIN: ShippedTable = ShippedTable::new(
    "dolphin",
    VersionScheme::YearMonth,
    include_str!("data/dolphin.toml"),
);
pub static DUCKSTATION: ShippedTable = ShippedTable::new(
    "duckstation",
    VersionScheme::CommitsSinceTag,
    include_str!("data/duckstation.toml"),
);
pub static EMUDECK: ShippedTable = ShippedTable::new(
    "emudeck",
    VersionScheme::Dotted,
    include_str!("data/emudeck.toml"),
);
pub static RETROARCH: ShippedTable = ShippedTable::new(
    "retroarch",
    VersionScheme::Dotted,
    include_str!("data/retroarch.toml"),
);
pub static RPCS3: ShippedTable = ShippedTable::new(
    "rpcs3",
    VersionScheme::NumberedBuild,
    include_str!("data/rpcs3.toml"),
);
pub static RYUBING: ShippedTable = ShippedTable::new(
    "ryubing",
    VersionScheme::Dotted,
    include_str!("data/ryubing.toml"),
);
pub static PCSX2: ShippedTable = ShippedTable::new(
    "pcsx2",
    VersionScheme::DottedTag,
    include_str!("data/pcsx2.toml"),
);

pub const SHIPPED: &[&ShippedTable] = &[
    &AZAHAR,
    &CEMU,
    &EDEN,
    &DOLPHIN,
    &DUCKSTATION,
    &EMUDECK,
    &RETROARCH,
    &RPCS3,
    &RYUBING,
    &PCSX2,
];

pub fn azahar() -> Result<&'static VersionTables, TableError> {
    AZAHAR.tables()
}

pub fn cemu() -> Result<&'static VersionTables, TableError> {
    CEMU.tables()
}

pub fn eden() -> Result<&'static VersionTables, TableError> {
    EDEN.tables()
}

pub fn dolphin() -> Result<&'static VersionTables, TableError> {
    DOLPHIN.tables()
}

pub fn emudeck() -> Result<&'static VersionTables, TableError> {
    EMUDECK.tables()
}

pub fn pcsx2() -> Result<&'static VersionTables, TableError> {
    PCSX2.tables()
}

pub fn duckstation() -> Result<&'static VersionTables, TableError> {
    DUCKSTATION.tables()
}

pub fn retroarch() -> Result<&'static VersionTables, TableError> {
    RETROARCH.tables()
}

pub fn rpcs3() -> Result<&'static VersionTables, TableError> {
    RPCS3.tables()
}

pub fn ryubing() -> Result<&'static VersionTables, TableError> {
    RYUBING.tables()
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
