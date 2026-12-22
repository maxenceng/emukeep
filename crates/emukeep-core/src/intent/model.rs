//! The `Intent` aggregate and its value objects.

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

use super::problem::Place;
use crate::layout::LayoutEntry;
pub use crate::layout::{Element, Hotkey, Motion, Nintendo, Override};

/// The display profile used when none matches and none is named.
pub const DEFAULT_PROFILE: &str = "default";

/// The user's settings, loaded from an intent dir and checked as a whole.
/// Only [`super::load`] builds one, so an `Intent` never holds a refused conflict.
#[derive(Debug, Clone)]
pub struct Intent {
    pub(super) dir: PathBuf,
    pub(super) targets: BTreeMap<String, Target>,
    pub(super) entries: Vec<NativeEntry>,
    pub(super) profiles: Vec<DisplayProfile>,
    pub(super) layouts: Vec<Layout>,
    pub(super) hotkeys: Option<HotkeyEntry>,
    pub(super) players: Vec<String>,
    pub(super) content: Vec<ContentRef>,
}

impl Intent {
    /// The folder content files are placed from: `files/` of the intent dir.
    pub fn files_dir(&self) -> PathBuf {
        self.dir.join("files")
    }

    /// Every target the intent names, by name.
    pub fn targets(&self) -> &BTreeMap<String, Target> {
        &self.targets
    }

    /// Every native entry, in every scope.
    pub fn entries(&self) -> &[NativeEntry] {
        &self.entries
    }

    /// The native entries of `target` that hold whatever the display profile: its global ones and
    /// its games'. What an adapter judges before anything is written.
    pub fn entries_of(&self, target: &str) -> Vec<&NativeEntry> {
        self.entries
            .iter()
            .filter(|entry| {
                entry.target == target && matches!(entry.scope, Scope::Global | Scope::Game { .. })
            })
            .collect()
    }

    /// Display profiles in file order, which is the order they are matched in.
    pub fn profiles(&self) -> &[DisplayProfile] {
        &self.profiles
    }

    /// Whether the display profile `name` is docked. A profile the intent does not have, or one
    /// with no flag, is not.
    pub fn docked(&self, name: &str) -> bool {
        self.profiles
            .iter()
            .find(|profile| profile.name == name)
            .and_then(|profile| profile.docked)
            .unwrap_or(false)
    }

    /// Why the intent has no display profile `name`, when it has none. [`DEFAULT_PROFILE`] is
    /// always there, as the profile used when none is named, even with no such table.
    pub fn profile_problem(&self, name: &str) -> Option<String> {
        if name == DEFAULT_PROFILE || self.profiles.iter().any(|profile| profile.name == name) {
            return None;
        }
        let known: Vec<&str> = self.profiles.iter().map(|p| p.name.as_str()).collect();
        Some(format!(
            "the intent has no display profile `{name}`: expected {}",
            if known.is_empty() {
                "none, it has no profile".to_owned()
            } else {
                known.join(", ")
            }
        ))
    }

    /// Controller layouts, one per emulated system.
    pub fn layouts(&self) -> &[Layout] {
        &self.layouts
    }

    /// The hotkey set, when the intent has a `[hotkeys]` table: the combos it overrides, the
    /// others being the defaults.
    pub fn hotkeys(&self) -> Option<&HotkeyEntry> {
        self.hotkeys.as_ref()
    }

    /// The families of pads the order of the players is forced to, as `players` names them;
    /// empty when it forces none.
    pub fn players(&self) -> &[String] {
        &self.players
    }

    /// The layouts as the contexts that resolve and render them read them, one per system.
    pub fn layout_entries(&self) -> Vec<crate::layout::LayoutEntry> {
        self.layouts.iter().map(Layout::entry).collect()
    }

    /// Content files placed or enabled.
    pub fn content(&self) -> &[ContentRef] {
        &self.content
    }
}

/// What kind of thing a target is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetKind {
    Emulator,
    Frontend,
    /// No named adapter knows it: the generic file adapter handles the files its `[paths]` gives.
    Generic,
}

/// A target the intent names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub kind: TargetKind,
    /// Logical file name → where it is and its format. Only a generic target has any: a named
    /// adapter knows its own files.
    pub paths: BTreeMap<String, GenericFile>,
    /// The process to look for to know the target runs, as a generic target declares it.
    pub process: Option<ProcessSpec>,
    /// Where a generic target reads content files from, as written (`~` is expanded when used).
    pub content_dir: Option<String>,
}

impl Target {
    pub(super) fn new(kind: TargetKind) -> Self {
        Self {
            kind,
            paths: BTreeMap::new(),
            process: None,
            content_dir: None,
        }
    }
}

/// How to tell a generic target runs: by process name, by Flatpak app id, or either.
/// At least one is set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessSpec {
    pub name: Option<String>,
    pub flatpak: Option<String>,
}

/// A generic target's file, as declared in its `[paths]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenericFile {
    /// As written; `~` is expanded when the file is read, not at load.
    pub path: String,
    pub format: FileFormat,
}

/// The formats a generic target's file may be in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileFormat {
    Ini,
    Yaml,
    Json,
    Toml,
}

/// A key in a target's own format: logical file, optional section, key.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NativeKey {
    pub file: String,
    pub section: Option<String>,
    pub key: String,
}

impl NativeKey {
    pub fn new(file: &str, section: Option<&str>, key: &str) -> Self {
        Self {
            file: file.to_owned(),
            section: section.map(str::to_owned),
            key: key.to_owned(),
        }
    }
}

impl fmt::Display for NativeKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.section {
            Some(section) => write!(f, "{} › {} › {}", self.file, section, self.key),
            None => write!(f, "{} › {}", self.file, self.key),
        }
    }
}

/// Where an intent entry applies. Per game beats profile and global.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Scope {
    Global,
    /// A display profile, by name.
    Profile(String),
    /// A game, by the emulator's native id, with the label the user gave it.
    Game {
        id: String,
        label: Option<String>,
    },
}

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Global => write!(f, "globally"),
            Self::Profile(name) => write!(f, "in profile `{name}`"),
            Self::Game { id, .. } => write!(f, "for game `{id}`"),
        }
    }
}

/// A native value as TOML can write it. Datetimes, arrays and tables are not values.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    String(String),
    Integer(i64),
    Float(f64),
    Boolean(bool),
}

/// What a native entry asks of its key.
#[derive(Debug, Clone, PartialEq)]
pub enum Setting {
    Set(Value),
    /// `{ unset = true }`: the key must be absent.
    Unset,
}

/// One native entry of one target.
#[derive(Debug, Clone, PartialEq)]
pub struct NativeEntry {
    pub target: String,
    pub scope: Scope,
    pub key: NativeKey,
    pub setting: Setting,
    pub at: Place,
}

/// A named display profile, matched at launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayProfile {
    pub name: String,
    pub matcher: ProfileMatch,
    pub target: Option<RenderTarget>,
    pub aspect: Option<Aspect>,
    pub docked: Option<bool>,
    pub at: Place,
}

/// What a display profile matches on. An empty match matches everything.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProfileMatch {
    pub device: Option<Device>,
    pub min_height: Option<u32>,
    pub max_height: Option<u32>,
    /// Width and height of the aspect class, such as 21:9.
    pub aspect: Option<(u32, u32)>,
    pub gpu: Option<GpuClass>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    DeckHandheld,
    DeckDocked,
    Desktop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuClass {
    DeckLcd,
    DeckOled,
    Discrete,
    Integrated,
}

/// The output a profile wants: the display's own height, or a fixed one such as 1440p.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderTarget {
    Display,
    Height(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aspect {
    Display,
    Native,
}

/// One emulated system's controls mapped to SDL3 positional elements.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub system: String,
    pub nintendo: Option<Nintendo>,
    pub keep_keyboard: Option<bool>,
    pub motion: Option<Motion>,
    /// Emulated control → element.
    pub controls: BTreeMap<String, Element>,
    /// Controller family → the controls and motion it changes.
    pub families: BTreeMap<String, Override>,
    /// Native game id → the controls and motion it changes.
    pub games: BTreeMap<String, Override>,
    pub at: Place,
}

impl Layout {
    /// Whether the layout, one of its families or one of its games names a motion source.
    pub fn names_motion(&self) -> bool {
        self.motion.is_some()
            || self
                .families
                .values()
                .chain(self.games.values())
                .any(|changes| changes.motion.is_some())
    }

    /// The layout as the contexts that resolve and render it read it.
    pub fn entry(&self) -> LayoutEntry {
        LayoutEntry {
            system: self.system.clone(),
            nintendo: self.nintendo.unwrap_or(Nintendo::Positions),
            keep_keyboard: self.keep_keyboard.unwrap_or(false),
            motion: self.motion,
            controls: self.controls.clone(),
            families: self.families.clone(),
            games: self.games.clone(),
        }
    }
}

/// The `[hotkeys]` table: the actions whose combo the intent sets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeyEntry {
    /// Action → the buttons of its combo, in the order they are pressed.
    pub combos: BTreeMap<Hotkey, Vec<Element>>,
    pub at: Place,
}

/// A content file placed, or a code, patch or graphic pack enabled, by one target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentRef {
    pub target: String,
    pub scope: Scope,
    pub content: Content,
    pub at: Place,
}

/// What a content reference does: place a file, or enable something by name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    /// A path under `files/`, copied where the target reads it.
    Place(PathBuf),
    /// A code, patch or graphic pack to turn on.
    Enable(Enabling),
}

/// What `enable` names: a code, a patch, a mod or a graphic pack, and for a pack the presets to
/// choose in it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Enabling {
    pub name: String,
    /// The preset to choose in each category of the pack, by category; the category `""` is the
    /// pack's uncategorised presets. Empty for a target that has no presets, which the loader
    /// refuses to have any, and for a pack whose presets are left as they are.
    pub presets: BTreeMap<String, String>,
}

impl From<&str> for Enabling {
    fn from(name: &str) -> Self {
        Self::from(name.to_owned())
    }
}

impl From<String> for Enabling {
    fn from(name: String) -> Self {
        Self {
            name,
            presets: BTreeMap::new(),
        }
    }
}
