//! Watching the scratch's config folders for a write, with inotify.

use std::mem::MaybeUninit;
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::time::Duration;

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags};

use crate::update::ports::{Watch, Watcher};

/// inotify.
pub struct SystemWatcher;

impl Watcher for SystemWatcher {
    fn watch(&self, dirs: &[PathBuf]) -> Result<Box<dyn Watch>, String> {
        let fd = inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC)
            .map_err(|err| format!("inotify cannot start: {err}"))?;
        for dir in dirs {
            inotify::add_watch(
                &fd,
                dir,
                WatchFlags::CLOSE_WRITE | WatchFlags::MOVED_TO | WatchFlags::CREATE,
            )
            .map_err(|err| format!("{} cannot be watched: {err}", dir.display()))?;
        }
        Ok(Box::new(Inotify { fd }))
    }
}

struct Inotify {
    fd: OwnedFd,
}

impl Inotify {
    /// Whether anything was written since the last look, without waiting.
    fn drain(&self) -> bool {
        let mut buffer = [MaybeUninit::<u8>::uninit(); 4096];
        let mut reader = inotify::Reader::new(&self.fd, &mut buffer);
        let mut wrote = false;
        while let Ok(event) = reader.next() {
            wrote |= event
                .events()
                .intersects(ReadFlags::CLOSE_WRITE | ReadFlags::MOVED_TO | ReadFlags::CREATE);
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
