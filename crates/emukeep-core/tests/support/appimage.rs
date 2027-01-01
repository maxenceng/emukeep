use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use emukeep_core::adapters::AppImageRuntime;

#[derive(Debug, Default)]
pub struct StandIn {
    members: Vec<(String, Vec<u8>)>,
    unrunnable: bool,
    asked: Mutex<Vec<(PathBuf, String)>>,
}

impl StandIn {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn unrunnable() -> Self {
        Self {
            unrunnable: true,
            ..Self::default()
        }
    }

    pub fn member(mut self, path: &str, bytes: &[u8]) -> Self {
        self.members.push((path.to_owned(), bytes.to_vec()));
        self
    }

    pub fn release(self, version: &str) -> Self {
        let xml = format!(
            "<component><releases><release version=\"{version}\" date=\"2026-12-06\" /></releases></component>"
        );
        self.member(
            "usr/share/metainfo/net.pcsx2.PCSX2.appdata.xml",
            xml.as_bytes(),
        )
    }

    pub fn eden_release(self, version: &str) -> Self {
        let xml = format!(
            "<component><id>dev.eden_emu.eden</id><releases><release version=\"{version}\" date=\"2026-06-01\" /></releases></component>"
        );
        self.member(
            "usr/share/metainfo/dev.eden_emu.eden.metainfo.xml",
            xml.as_bytes(),
        )
    }

    pub fn azahar_release(self, version: &str) -> Self {
        let bytes = format!("\0HEAD\0abcdef0\0\0\0{version}\0{version}\0\0");
        self.member("usr/bin/azahar", bytes.as_bytes())
    }

    pub fn retroarch_release(self, version: &str) -> Self {
        let bytes =
            format!("\0%s: %s\n[INFO] Version: {version}\n[INFO] Git: %s\n[INFO] Built: %s\n\0");
        self.member("usr/bin/retroarch", bytes.as_bytes())
    }

    pub fn ryubing_release(self, version: &str) -> Self {
        self.member("usr/lib/Ryujinx", &super::ryubing::binary(version))
    }

    pub fn asked(&self) -> Vec<(PathBuf, String)> {
        self.asked.lock().expect("lock").clone()
    }
}

impl AppImageRuntime for StandIn {
    fn extract(&self, image: &Path, pattern: &str, into: &Path) -> io::Result<()> {
        self.asked
            .lock()
            .expect("lock")
            .push((image.to_owned(), pattern.to_owned()));
        if self.unrunnable {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "not executable",
            ));
        }
        for (path, bytes) in self
            .members
            .iter()
            .filter(|(path, _)| matches(pattern, path))
        {
            let file = into.join("squashfs-root").join(path);
            fs::create_dir_all(file.parent().expect("a parent"))?;
            fs::write(file, bytes)?;
        }
        Ok(())
    }
}

fn matches(pattern: &str, path: &str) -> bool {
    match pattern.split_once('*') {
        Some((head, tail)) => path.starts_with(head) && path.ends_with(tail),
        None => pattern == path,
    }
}
