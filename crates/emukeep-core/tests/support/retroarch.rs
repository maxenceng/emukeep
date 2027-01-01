use std::fs;
use std::sync::Arc;

use emukeep_core::adapters::{Host, RetroArchAdapter};

use super::appimage::StandIn;
use super::homes::Home;

pub const CONFIG: &str = ".config/retroarch";

pub fn native_host(home: &Home) -> Host {
    Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    }
}

pub fn native(home: &Home) -> RetroArchAdapter {
    RetroArchAdapter::new("retroarch", native_host(home))
}

pub fn flatpak(home: &Home) -> RetroArchAdapter {
    RetroArchAdapter::new("retroarch", Host::at(home.path()))
}

pub fn appimage(home: &Home, runtime: StandIn) -> (RetroArchAdapter, Arc<StandIn>) {
    let runtime = Arc::new(runtime);
    let adapter =
        RetroArchAdapter::with_runtime("retroarch", Host::at(home.path()), runtime.clone());
    (adapter, runtime)
}

pub fn build(home: &Home, version: &str) {
    fs::write(
        home.path().join("usr/bin/retroarch"),
        format!("\0%s: %s\n[INFO] Version: {version}\n[INFO] Git: %s\n[INFO] Built: %s\n\0"),
    )
    .expect("write the binary");
}

pub fn append_to_config(home: &Home, extra: &str) {
    let path = home.path().join(CONFIG).join("retroarch.cfg");
    let mut text = fs::read_to_string(&path).expect("read the config");
    text.push_str(extra);
    fs::write(path, text).expect("write the config");
}

pub fn replace_config(home: &Home, text: &str) {
    fs::write(home.path().join(CONFIG).join("retroarch.cfg"), text).expect("write the config");
}

pub fn set_in_config(home: &Home, key: &str, value: &str) {
    let path = home.path().join(CONFIG).join("retroarch.cfg");
    let text = fs::read_to_string(&path).expect("read the config");
    let line = format!("{key} = \"{value}\"");
    let mut found = false;
    let mut lines: Vec<String> = text
        .lines()
        .map(|l| {
            if l.starts_with(&format!("{key} = ")) {
                found = true;
                line.clone()
            } else {
                l.to_owned()
            }
        })
        .collect();
    if !found {
        lines.push(line);
    }
    fs::write(path, lines.join("\n") + "\n").expect("write the config");
}
