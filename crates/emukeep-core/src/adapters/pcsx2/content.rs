//! Placing `.pnach` files for a game and enabling patches and cheats by name in its settings.
//!
//! A `.pnach` placed for a game is a file of its own, `<serial>_<crc>.pnach`, in PCSX2's patches
//! folder or its cheats folder; enabling is a line in the game's settings file. PCSX2 reads
//! `Enable` from `[Patches]` and `[Cheats]` and then drops from the patches what `Disable` in
//! `[Patches]` lists; cheats only run when `EnableCheats` is true.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use super::pnach::{self, PnachFile};
use super::{GAME_FILE, ini, installs};
use crate::adapters::codec::{self, Format};
use crate::adapters::inilines::{append, remove_lines};
use crate::adapters::zip::Zip;
use crate::adapters::{AdapterError, GameFiles, OpenFile};
use crate::intent::{Content, NativeKey, Value};

/// What a game's content is, which decides where it goes: patches change the game, cheats are
/// the player's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Patch,
    Cheat,
}

impl Kind {
    fn section(self) -> &'static str {
        match self {
            Self::Patch => "Patches",
            Self::Cheat => "Cheats",
        }
    }
}

/// Why the patches PCSX2 ships cannot be read, and from where.
#[derive(Debug, Clone)]
pub(super) struct Unreadable {
    pub path: PathBuf,
    pub message: String,
}

/// The patches PCSX2 ships, or why they cannot be read.
pub(super) type Shipped = Result<Arc<Zip>, Unreadable>;

/// What staging a game's content needs of the install: its folders, and the patches it ships.
pub(super) struct Game<'a> {
    pub target: &'a str,
    pub id: &'a str,
    pub folders: installs::Folders,
    /// Reads the patches PCSX2 ships. Asked for only when the game's own files do not settle it,
    /// as reading them may run an AppImage's runtime.
    pub shipped: &'a dyn Fn() -> Shipped,
}

pub(super) fn stage(
    game: &Game<'_>,
    files: &mut GameFiles,
    source: &Path,
    content: &Content,
) -> Result<(), AdapterError> {
    match content {
        Content::Place(relative) => place(game, files, source, relative),
        Content::Enable(name) => enable(game, files, name),
    }
}

fn io_error(path: &Path, message: impl ToString) -> AdapterError {
    AdapterError::Io {
        path: path.to_owned(),
        message: message.to_string(),
    }
}

/// Stages the file `relative` of `files/` as the game's `.pnach`, in the cheats folder when its
/// parent folder is called `cheats` and in the patches folder otherwise. The file the game has
/// there is replaced, so a patch corrected in `files/` reaches PCSX2: merging by name would keep
/// the old one, and a second file beside it would be applied as well. For the same reason two
/// different files placed at one destination are refused: only one of them could be kept.
fn place(
    game: &Game<'_>,
    files: &mut GameFiles,
    source: &Path,
    relative: &Path,
) -> Result<(), AdapterError> {
    let path = source.join(relative);
    let inside = relative
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    if !inside {
        return Err(io_error(&path, "a content file is a path inside files/"));
    }
    let is_pnach = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pnach"));
    if !is_pnach {
        return Err(AdapterError::Unsupported(crate::adapters::Unsupported {
            what: "content that is not a .pnach file",
        }));
    }
    let text = fs::read_to_string(&path).map_err(|err| io_error(&path, err))?;
    let folder = if relative
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|parent| parent == "cheats")
    {
        &game.folders.cheats
    } else {
        &game.folders.patches
    };
    let destination = folder.join(format!("{}.pnach", game.id));
    // Only compared with what replaces it, so a file that is not UTF-8 is still replaced.
    let original = match fs::read(&destination) {
        Ok(existing) => String::from_utf8_lossy(&existing).into_owned(),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(io_error(&destination, err)),
    };
    let staged = OpenFile {
        path: destination.clone(),
        original,
        codec: Box::new(PnachFile::new(&destination.display().to_string(), &text)),
    };
    match files.beside.iter().find(|file| file.path == destination) {
        Some(known) if known.codec.render() == text => Ok(()),
        Some(_) => Err(AdapterError::ContentConflict {
            target: game.target.to_owned(),
            game: game.id.to_owned(),
            source: path,
            destination,
        }),
        None => {
            files.beside.push(staged);
            Ok(())
        }
    }
}

/// Turns `name` on in the game's settings: under `[Patches]` when a patch of the game has the
/// name, else under `[Cheats]`, which also turns cheats on for the game.
fn enable(game: &Game<'_>, files: &mut GameFiles, name: &str) -> Result<(), AdapterError> {
    let kind = find(game, files, name)?;
    let mut text = files.settings.codec.render().to_owned();
    if kind == Kind::Patch {
        // PCSX2 drops what `Disable` lists after reading `Enable`, so a name in both stays off.
        for section in ini::spellings(&text, "Patches") {
            text = remove_lines(&text, &section, |line| ini::is_entry(line, "Disable", name));
        }
    }
    let listed = ini::values(&text, kind.section(), "Enable").any(|value| value == name);
    if !listed {
        let (section, _) = ini::place_of(&text, kind.section(), "Enable");
        text = append(&text, &section, &[format!("Enable = {name}")]);
    }
    let path = files.settings.path.display().to_string();
    files.settings.codec = codec::open(Format::Ini, &path, &text)?;
    if kind == Kind::Cheat {
        // PCSX2 ignores `[Cheats]` unless the game says so.
        let (section, key) = ini::place_of(&text, "EmuCore", "EnableCheats");
        let key = NativeKey::new(GAME_FILE, Some(&section), &key);
        files.settings.codec.set(&key, &Value::Boolean(true))?;
    }
    Ok(())
}

/// Which kind of content `name` is for the game: a patch when one is named so, else a cheat.
/// What a placed file stages stands for the file at its path, and the patches PCSX2 ships count
/// unless a file of the game has an unnamed patch, as PCSX2 does. Shipped patches that cannot be
/// read only matter when the name is nowhere else: the refusal then says so, as the name may be
/// one of theirs.
fn find(game: &Game<'_>, files: &GameFiles, name: &str) -> Result<Kind, AdapterError> {
    let has = |texts: &[String]| {
        texts
            .iter()
            .any(|text| pnach::names(text).iter().any(|n| n == name))
    };
    let patches = texts_in(game, files, &game.folders.patches);
    if has(&patches) {
        return Ok(Kind::Patch);
    }
    let mut unreadable = None;
    if !patches.iter().any(|text| pnach::has_unlabelled_patch(text)) {
        match shipped_text(game) {
            Ok(text) if has(text.as_slice()) => return Ok(Kind::Patch),
            Ok(_) => {}
            Err(why) => unreadable = Some(why),
        }
    }
    if has(&texts_in(game, files, &game.folders.cheats)) {
        return Ok(Kind::Cheat);
    }
    let (target, game, name) = (game.target.to_owned(), game.id.to_owned(), name.to_owned());
    Err(match unreadable {
        Some(Unreadable { path, message }) => AdapterError::ShippedContentUnreadable {
            target,
            game,
            name,
            path,
            message,
        },
        None => AdapterError::ContentNotFound { target, game, name },
    })
}

/// The text of each file of the game in `folder`: the staged ones, and those on disk that are
/// not replaced by a staged one.
fn texts_in(game: &Game<'_>, files: &GameFiles, folder: &Path) -> Vec<String> {
    let (serial, crc) = game.id.split_once('_').unwrap_or((game.id, ""));
    let staged = files
        .beside
        .iter()
        .filter(|file| file.path.parent() == Some(folder));
    let mut texts: Vec<String> = staged
        .clone()
        .map(|file| file.codec.render().to_owned())
        .collect();
    let mut on_disk: Vec<PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            path.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| pnach::is_for_game(n, serial, crc))
        })
        .collect();
    on_disk.sort();
    for path in on_disk {
        if staged.clone().all(|file| file.path != path)
            && let Ok(bytes) = fs::read(&path)
        {
            texts.push(String::from_utf8_lossy(&bytes).into_owned());
        }
    }
    texts
}

/// The text of the game's entry in the patches PCSX2 ships: the one named with the serial, else
/// the one named with the CRC alone, as PCSX2 looks for them.
fn shipped_text(game: &Game<'_>) -> Result<Option<String>, Unreadable> {
    let zip = (game.shipped)()?;
    let crc = game.id.split_once('_').map_or("", |(_, crc)| crc);
    for entry in [format!("{}.pnach", game.id), format!("{crc}.pnach")] {
        let bytes = zip.read(&entry).map_err(|err| Unreadable {
            path: PathBuf::from(format!("patches.zip/{entry}")),
            message: err.to_string(),
        })?;
        if let Some(bytes) = bytes {
            return Ok(Some(String::from_utf8_lossy(&bytes).into_owned()));
        }
    }
    Ok(None)
}
