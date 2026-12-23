//! Watching the config files of the scratch for a write, with inotify: the folder is watched, and
//! only an event on one of the named files counts, so a log written first does not end the wait.
//! A file counts once it is closed after a write or renamed into place, never when it is created:
//! a build closed at that moment would leave it cut short.

use std::ffi::OsString;
use std::mem::MaybeUninit;
use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStrExt as _;
use std::path::PathBuf;
use std::time::Duration;

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags};

use crate::update::ports::{Watch, Watcher};

/// inotify.
pub struct SystemWatcher;

impl Watcher for SystemWatcher {
    fn watch(&self, files: &[PathBuf]) -> Result<Box<dyn Watch>, String> {
        let fd = inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC)
            .map_err(|err| format!("inotify cannot start: {err}"))?;
        let mut names = Vec::new();
        let mut dirs: Vec<&std::path::Path> = Vec::new();
        for file in files {
            let (Some(dir), Some(name)) = (file.parent(), file.file_name()) else {
                return Err(format!("{} is no file to watch", file.display()));
            };
            names.push(name.to_owned());
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
        for dir in dirs {
            inotify::add_watch(&fd, dir, WatchFlags::CLOSE_WRITE | WatchFlags::MOVED_TO)
                .map_err(|err| format!("{} cannot be watched: {err}", dir.display()))?;
        }
        Ok(Box::new(Inotify { fd, names }))
    }
}

struct Inotify {
    fd: OwnedFd,
    /// The names of the files whose write counts.
    names: Vec<OsString>,
}

impl Inotify {
    /// Whether anything was written since the last look, without waiting.
    fn drain(&self) -> bool {
        let mut buffer = [MaybeUninit::<u8>::uninit(); 4096];
        let mut reader = inotify::Reader::new(&self.fd, &mut buffer);
        let mut wrote = false;
        while let Ok(event) = reader.next() {
            let written = event
                .events()
                .intersects(ReadFlags::CLOSE_WRITE | ReadFlags::MOVED_TO);
            let ours = event.file_name().is_some_and(|name| {
                self.names
                    .iter()
                    .any(|wanted| wanted.as_bytes() == name.to_bytes())
            });
            wrote |= written && ours;
        }
        wrote
    }
}

impl Watch for Inotify {
    fn written(&mut self, within: Duration) -> bool {
        if self.drain() {
            return true;
        }
        if within.is_zero() {
            return false;
        }
        let timeout = Timespec {
            tv_sec: i64::try_from(within.as_secs()).unwrap_or(i64::MAX),
            tv_nsec: i64::from(within.subsec_nanos()),
        };
        let mut fds = [PollFd::new(&self.fd, PollFlags::IN)];
        // An interrupted wait is a wait that ended: the caller looks again.
        let _ = poll(&mut fds, Some(&timeout));
        self.drain()
    }
}
