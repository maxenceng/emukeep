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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reading<T> {
    Known(T),
    Unknown(String),
}

impl<T: Copy> Reading<T> {
    pub fn known(&self) -> Option<T> {
        match self {
            Self::Known(value) => Some(*value),
            Self::Unknown(_) => None,
        }
    }
}

impl<T> Reading<T> {
    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::Known(_) => None,
            Self::Unknown(reason) => Some(reason),
        }
    }

    pub fn value(&self) -> Option<&T> {
        match self {
            Self::Known(value) => Some(value),
            Self::Unknown(_) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub width: u32,
    pub height: u32,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detection {
    pub device: Reading<Device>,
    pub output: Reading<Output>,
    pub gpu: Reading<GpuClass>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XOutput {
    pub name: String,
    pub connected: bool,
    pub mode: Option<Size>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XOutputs {
    pub primary: Option<String>,
    pub outputs: Vec<XOutput>,
}

pub trait X11 {
    fn screen_size(&self, display: &str) -> Result<Size, String>;

    fn display_is_external(&self, display: &str) -> Result<Option<bool>, String>;

    fn outputs(&self, display: &str) -> Result<XOutputs, String>;
}

pub trait Hyprland {
    fn focused_monitor(
        &self,
        signature: &str,
        runtime_dir: Option<&Path>,
    ) -> Result<(String, Size), String>;
}

pub struct Sources<'a> {
    pub env: &'a dyn Fn(&str) -> Option<OsString>,
    pub sysfs: &'a Path,
    pub deck: bool,
    pub x11: &'a dyn X11,
    pub hyprland: &'a dyn Hyprland,
}
