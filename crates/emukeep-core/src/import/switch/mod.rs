//! Switch downloads: base games, updates and DLC, told apart by their title ids.

mod container;
mod title;

pub use title::{ContentType, TitleId, title_id_in, version_in};
