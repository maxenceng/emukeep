//! The freedesktop Trash, written by emukeep itself (the Trash specification's `files/` and
//! `info/<name>.trashinfo`), so a consumed file can be put back from a file manager and nothing
//! depends on GLib's tools being installed.
//!
//! A file on the filesystem of the home trash goes there; a file on another one goes to the
//! `.Trash-<uid>` folder at the top of its own. When neither can be written the file stays where it
//! is and the reason is given back: nothing is ever deleted outright.

use std::fs;
use std::io::Write as _;
use std::os::unix::fs::DirBuilderExt as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::numbered::numbered;
use crate::civil::Civil;

/// Which device a path is on; `None` when it cannot be told.
pub type DeviceOf<'a> = dyn Fn(&Path) -> Option<u64> + 'a;

/// A Trash to move files into.
pub struct Trash<'a> {
    home: PathBuf,
    uid: u32,
    device_of: &'a DeviceOf<'a>,
    now: &'a dyn Fn() -> SystemTime,
}

impl<'a> Trash<'a> {
    /// The home trash at `home` (`$XDG_DATA_HOME/Trash`) of user `uid`. `device_of` says which
    /// filesystem a path is on, and `now` stamps the deletion.
    pub fn at(
        home: &Path,
        uid: u32,
        device_of: &'a DeviceOf<'a>,
        now: &'a dyn Fn() -> SystemTime,
    ) -> Self {
        Self {
            home: home.to_owned(),
            uid,
            device_of,
            now,
        }
    }

    /// Moves `path` (a file, a folder or a link, which goes as the link) into the Trash and says
    /// where it is now. `Err` with the reason when no Trash can take it, and then it is where it was.
    pub fn trash(&self, path: &Path) -> Result<PathBuf, String> {
        let at = absolute(path)?;
        let device = (self.device_of)(&at)
            .ok_or_else(|| format!("{}: its filesystem cannot be told", path.display()))?;
        let home_device = self
            .nearest_existing(&self.home)
            .and_then(|near| (self.device_of)(&near));
        if home_device == Some(device) {
            return self
                .place(&self.home, &at, &at.to_string_lossy())
                .map_err(|why| format!("{} cannot be moved to the Trash: {why}", path.display()));
        }
        let top = self.topdir(&at, device);
        let trash = top.join(format!(".Trash-{}", self.uid));
        let relative = at
            .strip_prefix(&top)
            .map_or_else(|_| at.to_string_lossy(), |rest| rest.to_string_lossy());
        self.place(&trash, &at, &relative).map_err(|why| {
            format!(
                "{} cannot be moved to the Trash ({}): {why}",
                path.display(),
                trash.display()
            )
        })
    }

    /// The top of the filesystem `at` is on: the highest folder above it still on `device`.
    fn topdir(&self, at: &Path, device: u64) -> PathBuf {
        let mut top = at.parent().unwrap_or(at);
        while let Some(above) = top.parent() {
            if (self.device_of)(above) != Some(device) {
                break;
            }
            top = above;
        }
        top.to_owned()
    }

    fn nearest_existing(&self, path: &Path) -> Option<PathBuf> {
        path.ancestors()
            .find(|candidate| candidate.symlink_metadata().is_ok())
            .map(Path::to_path_buf)
    }

    /// Moves `at` into `trash`, recording `recorded` as the path it came from.
    fn place(&self, trash: &Path, at: &Path, recorded: &str) -> Result<PathBuf, String> {
        let (files, info) = (trash.join("files"), trash.join("info"));
        for folder in [trash, &files, &info] {
            make_private(folder).map_err(|err| format!("{}: {err}", folder.display()))?;
        }
        let name = at
            .file_name()
            .ok_or_else(|| format!("{} has no name", at.display()))?
            .to_string_lossy()
            .into_owned();
        let text = format!(
            "[Trash Info]\nPath={}\nDeletionDate={}\n",
            encoded(recorded),
            stamp((self.now)())
        );
        let (kept, info_file) = (1..)
            .map(|attempt| numbered(&name, attempt))
            .find_map(|candidate| {
                // A file with no trashinfo (left by another tool) takes its name too.
                if files.join(&candidate).symlink_metadata().is_ok() {
                    return None;
                }
                // The trashinfo is made first, and only if it is new: it is what claims the name.
                let claim = info.join(format!("{candidate}.trashinfo"));
                let made = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&claim);
                match made {
                    Ok(mut file) => Some(
                        file.write_all(text.as_bytes())
                            .map(|()| (files.join(&candidate), claim.clone()))
                            .map_err(|err| {
                                // A claim that could not be written claims nothing.
                                let _ = fs::remove_file(&claim);
                                format!("{}: {err}", claim.display())
                            }),
                    ),
                    Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => None,
                    Err(err) => Some(Err(format!("{}: {err}", claim.display()))),
                }
            })
            .ok_or_else(|| "no free name".to_owned())??;
        fs::rename(at, &kept).map_err(|err| {
            let _ = fs::remove_file(&info_file);
            format!("{}: {err}", at.display())
        })?;
        Ok(kept)
    }
}

/// `path` with its folder made absolute and canonical: the file itself is not followed, so a link
/// is trashed as a link.
fn absolute(path: &Path) -> Result<PathBuf, String> {
    let name = path
        .file_name()
        .ok_or_else(|| format!("{} has no name", path.display()))?;
    let folder = match path.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder.to_owned(),
        _ => PathBuf::from("."),
    };
    let folder = fs::canonicalize(&folder).map_err(|err| format!("{}: {err}", folder.display()))?;
    let at = folder.join(name);
    at.symlink_metadata()
        .map_err(|err| format!("{}: {err}", path.display()))?;
    Ok(at)
}

/// A folder only its owner reads, as the specification asks of a trash; one that is there is kept.
fn make_private(folder: &Path) -> std::io::Result<()> {
    match fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)
    {
        Err(_) if folder.is_dir() => Ok(()),
        done => done,
    }
}

/// `path` percent-encoded as a URL path is: everything but unreserved characters and `/`.
fn encoded(path: &str) -> String {
    let mut out = String::new();
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~' | b'/') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// `2026-12-24T10:00:00`: the time in UTC, which is the one clock the standard library has.
fn stamp(time: SystemTime) -> String {
    Civil::of(
        time.duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs()),
    )
    .iso()
}

/// The user id of this process, which names a mount's `.Trash-<uid>`.
pub fn current_uid() -> u32 {
    rustix::process::getuid().as_raw()
}

/// The filesystem `path` is on, by its device number (the file itself, not what a link points at).
pub fn device_of_path(path: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt as _;
    path.symlink_metadata().ok().map(|meta| meta.dev())
}
