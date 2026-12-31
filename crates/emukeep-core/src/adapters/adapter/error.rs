//! Why an adapter could not reach or edit a file.

use std::fmt;
use std::path::PathBuf;

use super::{Earlier, Unsupported};
use crate::adapters::codec::CodecError;
use crate::adapters::version::TableError;

/// Why an adapter could not reach or edit a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdapterError {
    /// The target has no logical file of this name.
    UnknownFile {
        target: String,
        file: String,
    },
    /// The file is declared but is not there. Nothing is created in its place.
    NotFound {
        target: String,
        file: String,
        path: PathBuf,
    },
    /// The file is there but could not be read or written.
    Io {
        path: PathBuf,
        message: String,
    },
    /// The file's codec refused it or an edit.
    Codec(CodecError),
    /// The target has no install to edit.
    NoInstall {
        target: String,
    },
    /// A code, patch or graphic pack to enable is not among those the target knows for the game.
    ContentNotFound {
        target: String,
        game: String,
        name: String,
    },
    /// Content to enable is not among the game's files, and what the target ships, which may
    /// hold it, could not be read from `path`.
    ShippedContentUnreadable {
        target: String,
        game: String,
        name: String,
        path: PathBuf,
        message: String,
    },
    /// The content file `source` belongs at `destination`, where the same run already places a
    /// different one.
    ContentConflict {
        target: String,
        game: String,
        source: PathBuf,
        /// What was placed there first.
        with: Box<Earlier>,
        destination: PathBuf,
    },
    /// The game is a later disc of a set, and the target keeps a set's settings in its first
    /// disc's file: a setting for this disc would be written where the target does not look.
    LaterDisc {
        target: String,
        game: String,
        first: String,
    },
    /// The target's list of disc sets could not be read from `path`, so whether `game` is a later
    /// disc is not known.
    DiscSetsUnreadable {
        target: String,
        game: String,
        path: PathBuf,
        message: String,
    },
    /// The intent sets `key`, whose value the target copies into `twin`, and sets `twin` too: two
    /// inputs for one destination, of which one would silently win.
    MirrorConflict {
        target: String,
        /// The keys as the intent names them, as text.
        key: String,
        twin: String,
    },
    /// Logical file `file` of `target` is refused, for the reason given.
    FileRefused {
        target: String,
        file: String,
        reason: String,
    },
    /// Content `name` of `target` cannot be placed or turned on, for the reason given.
    ContentRefused {
        target: String,
        name: String,
        reason: String,
    },
    Unsupported(Unsupported),
    /// A version table compiled into emukeep does not parse.
    Tables(TableError),
    /// A game that should have one settings file was built with `count` of them.
    SettingsFiles {
        count: usize,
    },
}

impl fmt::Display for AdapterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownFile { target, file } => {
                write!(f, "`{file}` is not a file of `{target}`")
            }
            Self::NotFound { target, file, path } => write!(
                f,
                "`{file}` of `{target}` was not found at {}",
                path.display()
            ),
            Self::Io { path, message } => write!(f, "{}: {message}", path.display()),
            Self::Codec(err) => err.fmt(f),
            Self::NoInstall { target } => write!(f, "no install of `{target}` was found"),
            Self::ContentNotFound { target, game, name } => write!(
                f,
                "`{name}` is not content `{target}` knows for game `{game}`: place it from files/ or name one the game has"
            ),
            Self::ShippedContentUnreadable {
                target,
                game,
                name,
                path,
                message,
            } => write!(
                f,
                "`{name}` is not in the files of game `{game}`, and what `{target}` ships could not be read from {}: {message}",
                path.display()
            ),
            Self::ContentConflict {
                target,
                game,
                source,
                with,
                destination,
            } => match &**with {
                Earlier::Folder(known) => write!(
                    f,
                    "{} cannot be placed for game `{game}` of `{target}`: {} is already placed at {}, which holds one folder; merge them into one",
                    source.display(),
                    known.display(),
                    destination.display()
                ),
                Earlier::File(first) => {
                    let whose = if game.is_empty() {
                        format!("for `{target}`")
                    } else {
                        format!("for game `{game}` of `{target}`")
                    };
                    write!(
                        f,
                        "{} cannot be placed {whose}: another content file is already placed at {}",
                        source.display(),
                        destination.display()
                    )?;
                    if let Some(first) = first {
                        write!(f, " ({})", first.display())?;
                    }
                    write!(f, ", which holds one file; merge them into one")
                }
            },
            Self::LaterDisc {
                target,
                game,
                first,
            } => write!(
                f,
                "`{game}` is a later disc of a set: `{target}` keeps the settings of the set in the file of its first disc, `{first}`; put the entry on `{first}`, or set `[Main] UseSeparateConfigForDiscSet = true` on `{first}` to give `{game}` a file of its own"
            ),
            Self::DiscSetsUnreadable {
                target,
                game,
                path,
                message,
            } => write!(
                f,
                "whether `{game}` is a later disc of a set of `{target}` is not known, as its disc sets could not be read from {}: {message}",
                path.display()
            ),
            Self::MirrorConflict { target, key, twin } => write!(
                f,
                "{key} of `{target}` is also written to {twin}, which the intent sets too: set only {key}"
            ),
            Self::FileRefused {
                target,
                file,
                reason,
            } => write!(f, "`{file}` of `{target}`: {reason}"),
            Self::ContentRefused {
                target,
                name,
                reason,
            } => write!(f, "`{name}` of `{target}`: {reason}"),
            Self::Unsupported(err) => err.fmt(f),
            Self::Tables(err) => err.fmt(f),
            Self::SettingsFiles { count } => write!(
                f,
                "a game of this target has one settings file, not {count}"
            ),
        }
    }
}

impl std::error::Error for AdapterError {}

impl From<CodecError> for AdapterError {
    fn from(err: CodecError) -> Self {
        Self::Codec(err)
    }
}

impl From<TableError> for AdapterError {
    fn from(err: TableError) -> Self {
        Self::Tables(err)
    }
}

impl From<Unsupported> for AdapterError {
    fn from(err: Unsupported) -> Self {
        Self::Unsupported(err)
    }
}
