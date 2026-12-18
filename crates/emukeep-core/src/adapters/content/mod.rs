//! What the adapters of emulators that keep a game's patches and cheats in files of their own
//! have in common: placing a file from `files/` for a game, turning a patch or cheat on with an
//! `Enable` line in the game's settings, and reading what the install ships. What a file is
//! called, which folders it goes to and what a name inside it looks like is each adapter's.

mod destination;
mod enable;
mod folder;
mod game;
mod place;
mod shipped;
mod text;

pub(super) use destination::{copy_over, inside};
pub(super) use enable::{IniDialect, reopen, with_enable_line};
pub(super) use folder::holds as folder_holds;
pub use folder::{Placed, PlacedFolder};
pub(super) use folder::{source_folder, stage_folder};
pub(super) use game::{Kind, not_found, texts_in};
pub(super) use place::{Placement, place, stage_text};
pub(super) use shipped::{Resource, Resources, Shipped, Unreadable, entry_text};
pub(super) use text::TextFile;
