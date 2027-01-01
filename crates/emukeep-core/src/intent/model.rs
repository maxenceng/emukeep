use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use super::problem::Place;
use crate::layout::LayoutEntry;
pub use crate::layout::{Element, Hotkey, Motion, Nintendo, Override};

pub const DEFAULT_PROFILE: &str = "default";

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
    pub(super) game_launches: Vec<GameLaunchEntries>,
    pub(super) updates: BTreeMap<String, UpdateChannel>,
    pub(super) disc_groups: Vec<DiscGroup>,
    pub(super) watch: Option<BTreeMap<String, String>>,
    pub(super) keep_old_updates: bool,
    pub(super) nsz: Option<String>,
    pub(super) ps4_pkg_tool: Option<String>,
}

impl Intent {
    pub fn files_dir(&self) -> PathBuf {
        self.dir.join("files")
    }

    pub fn targets(&self) -> &BTreeMap<String, Target> {
        &self.targets
    }

    pub fn entries(&self) -> &[NativeEntry] {
        &self.entries
    }

    pub fn entries_of(&self, target: &str) -> Vec<&NativeEntry> {
        self.entries
            .iter()
            .filter(|entry| {
                entry.target == target && matches!(entry.scope, Scope::Global | Scope::Game { .. })
            })
            .collect()
    }

    pub fn profiles(&self) -> &[DisplayProfile] {
        &self.profiles
    }

    pub fn layouts(&self) -> &[Layout] {
        &self.layouts
    }

    pub fn hotkeys(&self) -> Option<&HotkeyEntry> {
        self.hotkeys.as_ref()
    }

    pub fn players(&self) -> &[String] {
        &self.players
    }

    pub fn layout_entries(&self) -> Vec<crate::layout::LayoutEntry> {
        self.layouts.iter().map(Layout::entry).collect()
    }

    pub fn content(&self) -> &[ContentRef] {
        &self.content
    }

    pub fn launch_of(&self, target: &str) -> &LaunchEntries {
        static NONE: LaunchEntries = LaunchEntries::none();
        self.targets.get(target).map_or(&NONE, |t| &t.launch)
    }

    pub fn update_channel(&self, emulator: &str) -> UpdateChannel {
        self.updates
            .get(emulator)
            .cloned()
            .unwrap_or_else(UpdateChannel::default)
    }

    pub fn disc_groups(&self, system: &str) -> Vec<&DiscGroup> {
        self.disc_groups
            .iter()
            .filter(|group| group.system == system)
            .collect()
    }

    pub fn has_disc_groups(&self) -> bool {
        !self.disc_groups.is_empty()
    }

    pub fn watch_folders(&self) -> Vec<WatchFolder> {
        IMPORT_SYSTEMS
            .iter()
            .filter_map(|system| {
                let folder = match &self.watch {
                    Some(listed) => listed.get(*system)?.clone(),
                    None => format!("~/Downloads/{system}"),
                };
                Some(WatchFolder {
                    system: (*system).to_owned(),
                    folder,
                })
            })
            .collect()
    }

    pub fn names_watch_folders(&self) -> bool {
        self.watch.is_some()
    }

    pub fn keep_old_updates(&self) -> bool {
        self.keep_old_updates
    }

    pub fn nsz_path(&self) -> Option<String> {
        self.nsz.clone()
    }

    pub fn nsz_program(&self, home: &Path) -> Option<PathBuf> {
        program_at(self.nsz.as_deref()?, home)
    }

    pub fn ps4_pkg_tool_program(&self, home: &Path) -> Option<PathBuf> {
        program_at(self.ps4_pkg_tool.as_deref()?, home)
    }

    pub fn game_launches(&self, target: &str) -> Vec<&GameLaunchEntries> {
        self.game_launches
            .iter()
            .filter(|game| game.target == target)
            .collect()
    }
}

pub const IMPORT_SYSTEMS: [&str; 4] = ["switch", "ps3", "ps4", "wiiu"];

pub fn import_systems_text() -> String {
    match IMPORT_SYSTEMS.split_last() {
        Some((last, [])) => (*last).to_owned(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
        None => String::new(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchFolder {
    pub system: String,
    pub folder: String,
}

impl WatchFolder {
    pub fn path(&self, home: &Path) -> PathBuf {
        match self.folder.strip_prefix("~/") {
            Some(rest) => home.join(rest),
            None => PathBuf::from(&self.folder),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscGroup {
    pub system: String,
    pub name: String,
    pub discs: Vec<String>,
    pub at: Place,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateChannel {
    pub name: String,
    pub pin: Option<String>,
    pub named: bool,
}

impl UpdateChannel {
    pub const DEFAULT: &'static str = "stable";

    pub fn off_branch(&self, branch: &str) -> bool {
        self.named && self.name != branch
    }
}

impl Default for UpdateChannel {
    fn default() -> Self {
        Self {
            name: Self::DEFAULT.to_owned(),
            pin: None,
            named: false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LaunchEntries {
    pub env: BTreeMap<String, String>,
    pub args: Vec<String>,
    pub flatpak_env: BTreeMap<String, String>,
    pub before: Option<Vec<String>>,
}

impl LaunchEntries {
    const fn none() -> Self {
        Self {
            env: BTreeMap::new(),
            args: Vec::new(),
            flatpak_env: BTreeMap::new(),
            before: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameLaunchEntries {
    pub target: String,
    pub id: String,
    pub rom: Option<String>,
    pub launch: LaunchEntries,
    pub at: Place,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetKind {
    Emulator,
    Frontend,
    Generic,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub kind: TargetKind,
    pub paths: BTreeMap<String, GenericFile>,
    pub process: Option<ProcessSpec>,
    pub content_dir: Option<String>,
    pub start: Option<Vec<String>>,
    pub launch: LaunchEntries,
    pub first_run: Option<FirstRunStart>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FirstRunStart {
    Command(Vec<String>),
    Flatpak(String),
}

impl Target {
    pub fn bare(kind: TargetKind) -> Self {
        Self::new(kind)
    }

    pub(super) fn new(kind: TargetKind) -> Self {
        Self {
            kind,
            paths: BTreeMap::new(),
            process: None,
            content_dir: None,
            start: None,
            launch: LaunchEntries::none(),
            first_run: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessSpec {
    pub name: Option<String>,
    pub flatpak: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenericFile {
    pub path: String,
    pub format: FileFormat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileFormat {
    Ini,
    Yaml,
    Json,
    Toml,
}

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

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Scope {
    Global,
    Profile(String),
    Game { id: String, label: Option<String> },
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

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    String(String),
    Integer(i64),
    Float(f64),
    Boolean(bool),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Setting {
    Set(Value),
    Unset,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NativeEntry {
    pub target: String,
    pub scope: Scope,
    pub key: NativeKey,
    pub setting: Setting,
    pub at: Place,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayProfile {
    pub name: String,
    pub matcher: ProfileMatch,
    pub target: Option<RenderTarget>,
    pub aspect: Option<Aspect>,
    pub docked: Option<bool>,
    pub at: Place,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProfileMatch {
    pub device: Option<Device>,
    pub min_height: Option<u32>,
    pub max_height: Option<u32>,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub system: String,
    pub nintendo: Option<Nintendo>,
    pub keep_keyboard: Option<bool>,
    pub motion: Option<Motion>,
    pub controls: BTreeMap<String, Element>,
    pub families: BTreeMap<String, Override>,
    pub games: BTreeMap<String, Override>,
    pub at: Place,
}

impl Layout {
    pub fn names_motion(&self) -> bool {
        self.motion.is_some()
            || self
                .families
                .values()
                .chain(self.games.values())
                .any(|changes| changes.motion.is_some())
    }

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeyEntry {
    pub combos: BTreeMap<Hotkey, Vec<Element>>,
    pub at: Place,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentRef {
    pub target: String,
    pub scope: Scope,
    pub content: Content,
    pub at: Place,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    Place(PathBuf),
    Enable(Enabling),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Enabling {
    pub name: String,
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

fn program_at(written: &str, home: &Path) -> Option<PathBuf> {
    Some(match written.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(written),
    })
}
