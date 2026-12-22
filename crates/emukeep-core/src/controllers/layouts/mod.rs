//! Layouts as the controllers context resolves them: the defaults emukeep ships, the layout of
//! one player on one pad, and which pad is which player.

mod defaults;
mod order;
mod plan;
mod resolve;

pub use defaults::{default_controls, default_hotkeys, hotkeys};
pub use order::{Order, Players, forced_order, order, under_steam};
pub use plan::{Wanted, plan};
pub use resolve::resolve;
