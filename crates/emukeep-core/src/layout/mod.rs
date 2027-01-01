mod element;
mod entry;
mod hotkey;
mod plan;
mod systems;

pub use element::Element;
pub use entry::{LayoutEntry, Motion, Nintendo, Override};
pub use hotkey::{Hotkey, HotkeySet};
pub use plan::{
    ConnectedFacts, FaceLabels, LayoutPlan, PlayerPad, PlayerPlan, ResolvedLayout, SystemPlan,
};
pub use systems::{
    Control, Face, Kind, SYSTEMS, System, default_motion, element_problem, has_motion,
    motion_systems, system, system_names,
};

pub const FAMILIES: [&str; 4] = ["playstation", "xbox", "nintendo", "steam"];

pub fn family_problem(name: &str) -> Option<String> {
    if FAMILIES.contains(&name) {
        return None;
    }
    let hex4 = |part: &str| part.len() == 4 && part.chars().all(|c| c.is_ascii_hexdigit());
    if name
        .split_once(':')
        .is_some_and(|(vendor, product)| hex4(vendor) && hex4(product))
    {
        return None;
    }
    Some(format!(
        "`{name}` is not a family of pads: expected {}, or a vendor and product such as 054c:09cc",
        FAMILIES.join(", ")
    ))
}
