//! The `Intent` aggregate and its value objects.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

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
    pub(super) game_launches: Vec<GameLaunchEntries>,
    pub(super) updates: BTreeMap<String, UpdateChannel>,
    pub(super) disc_groups: Vec<DiscGroup>,
    /// `[import.watch]`: the folder of each system as written; `None` when the intent has no such
    /// table, which watches `~/Downloads/<system>` for every system.
    pub(super) watch: Option<BTreeMap<String, String>>,
    /// `[import.switch] keep_old_updates`.
    pub(super) keep_old_updates: bool,
    /// `[import.tools] nsz` as written.
    pub(super) nsz: Option<String>,
    /// `[import.tools] ps4-pkg-tool` as written.
    pub(super) ps4_pkg_tool: Option<String>,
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

    /// What launching `target` adds whatever the game: its `[launch]` table, empty when it has
    /// none or the intent does not name the target.
    pub fn launch_of(&self, target: &str) -> &LaunchEntries {
        static NONE: LaunchEntries = LaunchEntries::none();
        self.targets.get(target).map_or(&NONE, |t| &t.launch)
    }

    /// The channel `emulator` updates from: its `[update.<emulator>]` table, else `stable` with no
    /// pin.
    pub fn update_channel(&self, emulator: &str) -> UpdateChannel {
        self.updates
            .get(emulator)
            .cloned()
            .unwrap_or_else(UpdateChannel::default)
    }

    /// The sets the intent lists under `[multidisc.groups.<system>]` for `system`, in file order.
    pub fn disc_groups(&self, system: &str) -> Vec<&DiscGroup> {
        self.disc_groups
            .iter()
            .filter(|group| group.system == system)
            .collect()
    }

    /// Whether the intent lists any set under `[multidisc.groups]`.
    pub fn has_disc_groups(&self) -> bool {
        !self.disc_groups.is_empty()
    }

    /// The folder `import` reads each system's downloads from, in the order of
    /// [`IMPORT_SYSTEMS`]: what `[import.watch]` lists, or `~/Downloads/<system>` for every system
    /// when the intent has none. A folder is as written, an absolute path or one under `~/`.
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

    /// Whether the intent lists its watch folders in `[import.watch]`, and so uses `import`
    /// whatever is in `~/Downloads`.
    pub fn names_watch_folders(&self) -> bool {
        self.watch.is_some()
    }

    /// Whether `[import.switch] keep_old_updates` is on: an update that is not the newest is
    /// kept. Off unless the intent says so.
    pub fn keep_old_updates(&self) -> bool {
        self.keep_old_updates
    }

    /// The `nsz` program `[import.tools]` names, as written: an absolute path or one under `~/`.
    /// `None` when the intent names none, which is `nsz` on `PATH`.
    pub fn nsz_path(&self) -> Option<String> {
        self.nsz.clone()
    }

    /// The program `[import.tools] nsz` names on this machine: a leading `~/` is `home`.
    pub fn nsz_program(&self, home: &Path) -> Option<PathBuf> {
        program_at(self.nsz.as_deref()?, home)
    }

    /// The program `[import.tools] ps4-pkg-tool` names on this machine: a leading `~/` is `home`.
    /// `None` when the intent names none, which is `ps4-pkg-tool` on `PATH`.
    pub fn ps4_pkg_tool_program(&self, home: &Path) -> Option<PathBuf> {
        program_at(self.ps4_pkg_tool.as_deref()?, home)
    }

    /// The `[game.<id>.launch]` tables of `target`, in file order.
    pub fn game_launches(&self, target: &str) -> Vec<&GameLaunchEntries> {
        self.game_launches
            .iter()
            .filter(|game| game.target == target)
            .collect()
    }
}

/// The systems `import` has a watch folder for.
pub const IMPORT_SYSTEMS: [&str; 4] = ["switch", "ps3", "ps4", "wiiu"];

/// [`IMPORT_SYSTEMS`] as a message lists them: `switch, ps3, ps4 or wiiu`.
pub fn import_systems_text() -> String {
    match IMPORT_SYSTEMS.split_last() {
        Some((last, [])) => (*last).to_owned(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// A folder `import` reads one system's downloads from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchFolder {
    pub system: String,
    /// As written in the intent: an absolute path or one under `~/`.
    pub folder: String,
}

impl WatchFolder {
    /// The folder on this machine: a leading `~/` is `home`.
    pub fn path(&self, home: &Path) -> PathBuf {
        match self.folder.strip_prefix("~/") {
            Some(rest) => home.join(rest),
            None => PathBuf::from(&self.folder),
        }
    }
}

/// A set of discs the user lists as one game: `[multidisc.groups.<system>]`, set name → files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscGroup {
    pub system: String,
    /// What the merged `Game.m3u/` is called.
    pub name: String,
    /// The disc files as they are named in the system's folder, in the order the playlist lists them.
    pub discs: Vec<String>,
    pub at: Place,
}

/// The channel an emulator updates from, as `[update.<emulator>]` sets it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateChannel {
    /// The release line: `stable`, `nightly`, `canary`, and so on. What each emulator offers is
    /// the update source's to say.
    pub name: String,
    /// The one version to update to, when the intent pins it.
    pub pin: Option<String>,
    /// Whether the intent names the channel, as opposed to the default. A Flatpak follows the
    /// branch it is installed on unless the intent names another.
    pub named: bool,
}

impl UpdateChannel {
    /// The channel of an emulator that names none.
    pub const DEFAULT: &'static str = "stable";

    /// Whether the intent names a channel that is not `branch`, the branch a Flatpak is installed
    /// on: such a channel is refused, never followed instead of the branch.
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

/// What starting a target, or one game of it, adds: set in a `[launch]` table.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LaunchEntries {
    /// Environment variables the emulator is started with.
    pub env: BTreeMap<String, String>,
    /// Arguments added before the ones `launch` is given.
    pub args: Vec<String>,
    /// Variables handed into a Flatpak's sandbox with `--env`, which the host's environment does
    /// not reach.
    pub flatpak_env: BTreeMap<String, String>,
    /// The pre-launch hook: a command and its arguments, run before the emulator starts.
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

/// A game's `[game.<id>.launch]` table: what launching it adds, and how its ROM is told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameLaunchEntries {
    pub target: String,
    /// The game's native id, which is how the adapter's reader of the ROM matches it.
    pub id: String,
    /// A glob of the ROM's path (`/` or `~/` first) that matches the game when its id cannot be
    /// read from the ROM.
    pub rom: Option<String>,
    pub launch: LaunchEntries,
    pub at: Place,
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
    /// The command that starts a generic target: the program and its arguments, as written.
    pub start: Option<Vec<String>>,
    /// What launching the target adds, from its `[launch]` table.
    pub launch: LaunchEntries,
    /// How `apply` starts a generic target that has no config yet, from its `[first_run]` table.
    pub first_run: Option<FirstRunStart>,
}

/// What `apply` starts to have a generic target write its config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FirstRunStart {
    /// A program and its arguments, as written.
    Command(Vec<String>),
    /// A Flatpak app id.
    Flatpak(String),
}

impl Target {
    /// A target of `kind` that the intent says nothing more of: what an adapter is built from when
    /// no intent names the target.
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

/// `written`, a path as `[import.tools]` has it, on a machine whose home is `home`.
fn program_at(written: &str, home: &Path) -> Option<PathBuf> {
    Some(match written.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(written),
    })
}
