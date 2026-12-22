//! A matched display profile for a test, built from what the test says was detected: no real
//! display, sysfs or X server is read.

use std::path::{Path, PathBuf};

use emukeep_core::adapters::display::ProfileEntries;
use emukeep_core::adapters::{Adapter, Host, Install};
use emukeep_core::display::{Detection, Matched, Output, Reading};
use emukeep_core::intent::{
    Aspect, Device, GpuClass, NativeEntry, Place, RenderTarget, Setting, Value,
};

/// What a profile asks for and what was detected.
#[derive(Clone)]
pub struct Wanted {
    pub profile: &'static str,
    pub target: Option<RenderTarget>,
    pub aspect: Option<Aspect>,
    pub docked: Option<bool>,
    pub device: Reading<Device>,
    /// The detected output's width and height; `None` is an output that was not detected.
    pub output: Option<(u32, u32)>,
}

impl Wanted {
    /// A desktop with a 2560x1440 output and a profile that asks for nothing.
    pub fn nothing() -> Self {
        Self {
            profile: "tv",
            target: None,
            aspect: None,
            docked: None,
            device: Reading::Known(Device::Desktop),
            output: Some((2560, 1440)),
        }
    }

    pub fn profile(mut self, profile: &'static str) -> Self {
        self.profile = profile;
        self
    }

    pub fn height(mut self, height: u32) -> Self {
        self.target = Some(RenderTarget::Height(height));
        self
    }

    pub fn target(mut self, target: RenderTarget) -> Self {
        self.target = Some(target);
        self
    }

    pub fn aspect(mut self, aspect: Aspect) -> Self {
        self.aspect = Some(aspect);
        self
    }

    pub fn docked(mut self, docked: bool) -> Self {
        self.docked = Some(docked);
        self
    }

    pub fn device(mut self, device: Device) -> Self {
        self.device = Reading::Known(device);
        self
    }

    pub fn output(mut self, output: Option<(u32, u32)>) -> Self {
        self.output = output;
        self
    }

    /// The profile `tv` as matched on this detection.
    pub fn matched(&self) -> Matched {
        Matched {
            profile: self.profile.to_owned(),
            why: "a fixture".to_owned(),
            target: self.target,
            aspect: self.aspect,
            docked: self.docked,
            at: Place {
                file: PathBuf::from("emukeep.toml"),
                line: 3,
            },
            detection: Detection {
                device: self.device.clone(),
                output: match self.output {
                    Some((width, height)) => Reading::Known(Output {
                        width,
                        height,
                        source: "a fixture".to_owned(),
                    }),
                    None => Reading::Unknown("no display in the fixture".to_owned()),
                },
                gpu: Reading::Known(GpuClass::Discrete),
            },
        }
    }
}

/// What each entry sets, as `(file, section, key, value)`, in the order written.
pub fn written(shown: &ProfileEntries) -> Vec<(String, String, String, Value)> {
    shown
        .entries
        .iter()
        .map(|entry: &NativeEntry| {
            let Setting::Set(value) = &entry.setting else {
                panic!("a display entry sets a value: {entry:?}");
            };
            (
                entry.key.file.clone(),
                entry.key.section.clone().unwrap_or_default(),
                entry.key.key.clone(),
                value.clone(),
            )
        })
        .collect()
}

/// `written`'s tuple for an integer.
pub fn int(file: &str, section: &str, key: &str, value: i64) -> (String, String, String, Value) {
    (
        file.to_owned(),
        section.to_owned(),
        key.to_owned(),
        Value::Integer(value),
    )
}

/// `written`'s tuple for a string.
pub fn text(file: &str, section: &str, key: &str, value: &str) -> (String, String, String, Value) {
    (
        file.to_owned(),
        section.to_owned(),
        key.to_owned(),
        Value::String(value.to_owned()),
    )
}

/// The host of a fixture home whose binaries are in `usr/bin` of it.
pub fn native_host(home: &Path) -> Host {
    Host {
        path: vec![home.join("usr/bin")],
        flatpak_system: None,
        ..Host::at(home)
    }
}

/// The first install the adapter finds, on a fixture home.
pub fn install_of(adapter: &dyn Adapter) -> Install {
    adapter.installs().remove(0)
}
