//! The display context: what the display and the GPU are, read at each `apply` or launch, and
//! which display profile that matches.
//!
//! [`detect`] reads the machine through [`Sources`], a seam passed as a value, so a test hands it
//! fixtures: environment, a sysfs root, the X server and Hyprland. Each reading of a
//! [`Detection`] is known or unknown with its reason, and [`match_profile`] turns a detection and
//! the intent's profiles into the [`Matched`] profile, with why it matched. This context uses
//! `intent` only.
//!
//! Decisions someone could reverse without knowing why:
//!
//! - **`default` is the fallback, tried last wherever the file puts it**; its own `match` table,
//!   if any, is not read.
//! - **A Steam Deck outside gamescope has an unknown device**, not `desktop`: only gamescope says
//!   whether the Deck is handheld or docked, and Desktop Mode could be either.
//! - **A rule on an input that is unknown does not match**, so a Deck whose gamescope atom cannot
//!   be read falls back to `default` and says why, and never to `deck-handheld`.

mod gpu;
mod matching;
mod read;
mod system;

use std::ffi::OsString;
use std::path::Path;

pub use matching::{Forced, Matched, match_profile};
pub use read::detect;
pub use system::{SystemHyprland, SystemX11};

use crate::intent::{Device, GpuClass};

/// One thing detected: what it is, or why it is not known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reading<T> {
    Known(T),
    Unknown(String),
}

impl<T: Copy> Reading<T> {
    /// The value, when it is known.
    pub fn known(&self) -> Option<T> {
        match self {
            Self::Known(value) => Some(*value),
            Self::Unknown(_) => None,
        }
    }
}

impl<T> Reading<T> {
    /// The reason, when it is not known.
    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::Known(_) => None,
            Self::Unknown(reason) => Some(reason),
        }
    }

    /// The value, when it is known.
    pub fn value(&self) -> Option<&T> {
        match self {
            Self::Known(value) => Some(value),
            Self::Unknown(_) => None,
        }
    }
}

/// The active output: its size in pixels, and how it was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub width: u32,
    pub height: u32,
    /// Where the size came from, such as `the focused monitor DP-1 of Hyprland`.
    pub source: String,
}

/// What the machine's display is: the device, the active output and the GPU class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detection {
    pub device: Reading<Device>,
    pub output: Reading<Output>,
    pub gpu: Reading<GpuClass>,
}

/// An X server's screen or output size in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

/// One output of an X server's RandR.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XOutput {
    pub name: String,
    pub connected: bool,
    /// The size of its current mode; `None` when it has none (it is off).
    pub mode: Option<Size>,
}

/// The outputs of an X server, and which one is primary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XOutputs {
    /// The name of the primary output; `None` when none is set.
    pub primary: Option<String>,
    pub outputs: Vec<XOutput>,
}

/// What an X server says, asked of the display named `display` (`$DISPLAY`).
pub trait X11 {
    /// The RandR screen size.
    fn screen_size(&self, display: &str) -> Result<Size, String>;

    /// The root atom `GAMESCOPE_DISPLAY_IS_EXTERNAL`: whether gamescope shows on an external
    /// display. `None` when the atom is not set.
    fn display_is_external(&self, display: &str) -> Result<Option<bool>, String>;

    /// The RandR outputs and the primary one.
    fn outputs(&self, display: &str) -> Result<XOutputs, String>;
}

/// What Hyprland says.
pub trait Hyprland {
    /// The focused monitor's current mode, asked through the socket of the instance `signature`,
    /// found under `runtime_dir` (`$XDG_RUNTIME_DIR`) or `/tmp`: its name and size.
    fn focused_monitor(
        &self,
        signature: &str,
        runtime_dir: Option<&Path>,
    ) -> Result<(String, Size), String>;
}

/// Everything detection reads, so no test reads the real machine.
pub struct Sources<'a> {
    /// Looks up an environment variable.
    pub env: &'a dyn Fn(&str) -> Option<OsString>,
    /// The root of sysfs (`/sys`): DRM cards, PCI devices and hwmon.
    pub sysfs: &'a Path,
    /// Whether the machine is a Steam Deck, which the adapters' `Host` tells from its firmware:
    /// one rule for every context, handed in by the command line.
    pub deck: bool,
    pub x11: &'a dyn X11,
    pub hyprland: &'a dyn Hyprland,
}
