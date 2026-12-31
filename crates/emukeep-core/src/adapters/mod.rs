//! The adapters context: what is known about each target's own files.
//!
//! An [`Adapter`] finds a target's installs, opens each logical file with its [`codec`], says
//! whether the target runs and declines what it does not know. [`GenericFileAdapter`] handles
//! any target the intent declares with `[paths]`; [`DolphinAdapter`] knows Dolphin's installs,
//! files, per-game files and codes, and [`Pcsx2Adapter`] PCSX2's, with its patches and cheats, and [`DuckstationAdapter`]
//! DuckStation's, with its `.cht` patches and cheats, and [`EdenAdapter`] Eden's, with its per-game files and mod folders, and [`AzaharAdapter`] Azahar's, with its per-game files, cheat files, mods and textures, and [`CemuAdapter`] Cemu's, with its game profiles and graphic packs, and [`RyubingAdapter`] Ryubing's, with its global and per-game `Config.json`, mods and cheats. The frontends have theirs: [`EmuDeckAdapter`]
//! keeps the app's `settings.json` and the `settings.sh` its launchers read in step, and reads
//! AutoMap; [`EsDeAdapter`] places content files into ES-DE's `custom_systems/`. [`Rpcs3Adapter`] and [`Shadps4Adapter`] write each one's patches (RPCS3's `patch_config.yml`, shadPS4's `isEnabled` and patch index) and the files an intent declares for them; [`Rpcs3`] and [`Shadps4`] are what `import` asks, where an install is, where games go and whether they run.
//! What an AppImage holds is read through [`AppImageRuntime`]. The [`AdapterRegistry`] hands out the adapter
//! of each target and is the intent loader's catalog; the [`Host`] it is built on is the machine
//! the adapters read, injected so no test reads the real one. [`stage_entries`] edits a target's files in
//! memory and [`OpenFile::save`] writes one; when to write is `apply`'s call. What is true of a version range lives in the [`version`] tables,
//! compiled in as data.

mod adapter;
mod appimage;
mod azahar;
mod binary_version;
mod bindings;
mod build;
mod cemu;
pub mod codec;
mod content;
mod declared;
pub mod display;
mod dolphin;
mod duckstation;
mod eden;
mod emudeck;
mod esde;
mod files;
mod flatpak;
mod generic;
mod host;
mod inilines;
mod launched;
mod locate;
mod metainfo;
mod native_stage;
mod pcsx2;
mod player_slot;
mod probe_stage;
mod process;
mod prune;
mod refusal;
mod registry;
pub mod restore;
mod retroarch;
mod rpcs3;
mod ryubing;
mod sdl;
mod serial;
mod shadps4;
mod stage;
mod switch_title;
mod translate;
pub mod version;
mod wiiu_title;
mod zip;

pub use adapter::{
    Adapter, AdapterError, CloseMethod, Earlier, GameFiles, GameSettings, GlobalFiles, IdRules,
    Install, InstallKind, Mirrored, OpenFile, OtherConfig, Pins, ProbeLink, ProbeRecipe, Run,
    RunState, StartCommand, StartMode, Unplugged, Unsupported, WriteMoment,
};
pub use appimage::{
    AppImageRuntime, Extracted, RemembersImages, RunsImage, extract as extract_appimage,
};
pub use azahar::AzaharAdapter;
pub use bindings::{
    BindingFix, Bindings, ControllerIdForm, PadFacts, StagedFile, StoredBinding, StoredId,
    Unreadable,
};
pub use build::{Build, BuildRun};
pub use cemu::{
    AspectRatio, CemuAdapter, ChosenPresets, GraphicPackPreset, GraphicPackRules, PixelSize,
    PresetChoice, PresetPick, WiiuStorage,
};
pub use content::{Placed, PlacedFolder};
pub use dolphin::DolphinAdapter;
pub use duckstation::DuckstationAdapter;
pub use eden::{EdenAdapter, SwitchContent};
pub use emudeck::{AutoMap, AutoMapEmulator, EmuDeckAdapter};
pub use esde::{
    Active, CUSTOM_SYSTEMS_FILE, Emulator, EsCommand, EsDeAdapter, EsDeLibrary, EsSystem,
    GameEntry, Gamelist,
};
pub use flatpak::{Deployed, Deployment, Installation};
pub use generic::GenericFileAdapter;
pub use host::Host;
pub use native_stage::{GameStaged, GlobalStaged, Written, describe, stage_game, stage_global};
pub use pcsx2::Pcsx2Adapter;
pub use probe_stage::{ProbedEntry, StagedConfig, StagedProbe, stage_for_probe};
pub use process::{ProcessList, SystemProcesses};
pub use prune::{
    Fallback, GameFile, Keys, Override, PerGame, Reach, Reading, Reference, WhenEmpty, Whole,
    same_value,
};
pub use refusal::running_refusal;
pub use registry::AdapterRegistry;
pub use retroarch::{ContentFolder, ContentKind, RetroArchAdapter};
pub use rpcs3::{Rpcs3, Rpcs3Adapter, Rpcs3Install, RunOutput};
pub use ryubing::RyubingAdapter;
pub use sdl::{SandboxSource, SdlSource, Shipped};
pub use serial::{Serial, SerialForm};
pub use shadps4::{Shadps4, Shadps4Adapter, Shadps4Config, Shadps4Install};
pub use stage::stage_entries;
pub(crate) use stage::write_file;
pub use switch_title::{SwitchContentType, SwitchTitleId};
pub use translate::{Translated, translate_entries};
pub use wiiu_title::{WiiuContentType, WiiuTitleId};
