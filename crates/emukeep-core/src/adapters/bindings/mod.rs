//! The pad ids an install's configs hold: read for `pads`, and rewritten by `pads --fix`.
//!
//! An adapter lists the bindings of an install ([`Adapter::bindings`](super::Adapter::bindings)):
//! the file, the place in it, the player slot (none for a saved profile) and the id it holds. It
//! says what id a set of connected pads is written as in its install's form
//! ([`Adapter::written_id`](super::Adapter::written_id)), and rewrites the ids that are to change
//! ([`Adapter::stage_binding_fixes`](super::Adapter::stage_binding_fixes)). Which binding is ok,
//! drifted or stale is the controllers context's to say: the CLI passes the bindings there as
//! values and the chosen ids back, so nothing here names a `controllers` type.
//!
//! A file is read and rewritten as bytes, whatever they are: a Cemu profile may not be UTF-8, and
//! only the bytes of an id change. A binding that cannot be interpreted is listed as it is, with
//! the reason: the smallest unit is refused and the rest of its file is read on.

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

/// A connected pad, as an adapter needs it to write its id: its SDL GUID and name, in the order
/// SDL listed the pads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PadFacts {
    pub guid: [u8; 16],
    pub name: String,
}

/// What a stored id names of its pad.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredId {
    /// An SDL GUID, as far as the stored id holds it: the vendor and product are, the CRC may
    /// not be.
    Guid([u8; 16]),
    /// A left and a right Joy-Con used together.
    JoyConPair,
    /// The pad's SDL name only.
    Name(String),
    /// A position among the connected pads, which names no pad.
    Index(usize),
    /// An id that names no pad emukeep can match, with why: a device of another input backend,
    /// or an id that could not be read.
    Opaque(String),
}

/// One id a config holds, the same in every place of its slot of its file that holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredBinding {
    pub file: PathBuf,
    /// Where the id is in the file, as a person finds it: a section, a controller or a profile.
    pub place: String,
    /// The player slot, from 0, when the file is an active config; a saved profile has none.
    pub slot: Option<usize>,
    pub id: StoredId,
    /// The id as the file holds it, in the form [`Adapter::written_id`](super::Adapter::written_id)
    /// writes, to tell an id that is up to date from one that is not.
    pub written: String,
    /// How many entries of the file hold it: a Qt config repeats a pad's id in every button.
    pub uses: usize,
    /// Whether the config says the binding's player is unplugged, so the emulator does not read
    /// its pad.
    pub unplugged: bool,
}

/// A file the bindings of which could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreadable {
    pub file: PathBuf,
    pub reason: String,
}

/// Every binding of an install.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bindings {
    pub found: Vec<StoredBinding>,
    /// The files that are there and could not be read, which are not "no binding".
    pub unreadable: Vec<Unreadable>,
}

/// One binding to rewrite to `new`, an id [`Adapter::written_id`](super::Adapter::written_id) gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindingFix {
    pub binding: StoredBinding,
    pub new: String,
}

#[cfg(test)]
mod tests;
