mod forms;
mod ids;
mod ini;
mod pack;
mod qt;
mod scan;
mod sdl_index;
mod staged;

pub use forms::ControllerIdForm;
pub(super) use forms::written;
pub(super) use ids::guid_from_hex;
pub(super) use ini::{lines, unquoted};
pub(super) use pack::{sdl_pad, with_pad};
pub(super) use qt::controls;
pub(super) use scan::{Occurrence, entries, read_all, stage};
pub(super) use sdl_index::read as read_sdl_index;
pub use staged::StagedFile;

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PadFacts {
    pub guid: [u8; 16],
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredId {
    Guid([u8; 16]),
    JoyConPair,
    Name(String),
    Index(usize),
    Opaque(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredBinding {
    pub file: PathBuf,
    pub place: String,
    pub slot: Option<usize>,
    pub id: StoredId,
    pub written: String,
    pub uses: usize,
    pub unplugged: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreadable {
    pub file: PathBuf,
    pub reason: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bindings {
    pub found: Vec<StoredBinding>,
    pub unreadable: Vec<Unreadable>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindingFix {
    pub binding: StoredBinding,
    pub new: String,
}

#[cfg(test)]
mod tests;
