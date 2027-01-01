use std::sync::Arc;

use emukeep_core::adapters::{Host, RyubingAdapter};

use super::appimage::StandIn;
use super::homes::Home;

pub const CONFIG: &str = ".config/Ryujinx";

pub const FLATPAK_CONFIG: &str = ".var/app/io.github.ryubing.Ryujinx/config/Ryujinx";

pub const GAME: &str = "01007300020fa000";

pub const OTHER_GAME: &str = "0100000000010000";

fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn resource(product: &str, version: &str) -> Vec<u8> {
    let mut bytes = utf16("ProductName");
    bytes.extend([0, 0, 0, 0]);
    bytes.extend(utf16(product));
    bytes.extend([0, 0, b'@', 0, 0x0e, 0, 1, 0]);
    bytes.extend(utf16("ProductVersion"));
    bytes.extend([0, 0, 0, 0]);
    bytes.extend(utf16(version));
    bytes.extend([0, 0]);
    bytes
}

pub fn binary(version: &str) -> Vec<u8> {
    let mut bytes = b"\x7fELF not a program\0".to_vec();
    bytes.extend(resource("Humanizer", "3.0.10+90f0cb1d74"));
    bytes.extend(resource("Ryujinx", version));
    bytes.extend(resource("Ryujinx.Audio", "9.9.9+x"));
    bytes
}

pub fn native_host(home: &Home) -> Host {
    Host {
        path: vec![home.path().join("usr/bin")],
        flatpak_system: None,
        ..Host::at(home.path())
    }
}

pub fn plain(home: &Home) -> RyubingAdapter {
    RyubingAdapter::new(
        "ryubing",
        Host {
            flatpak_system: None,
            ..Host::at(home.path())
        },
    )
}

pub fn native(home: &Home) -> RyubingAdapter {
    RyubingAdapter::new("ryubing", native_host(home))
}

pub fn appimage(home: &Home, runtime: StandIn) -> (RyubingAdapter, Arc<StandIn>) {
    let runtime = Arc::new(runtime);
    let adapter = RyubingAdapter::with_runtime(
        "ryubing",
        Host {
            flatpak_system: None,
            ..Host::at(home.path())
        },
        runtime.clone(),
    );
    (adapter, runtime)
}

pub fn build(home: &Home, version: &str) {
    std::fs::write(
        home.path().join("Applications/publish/Ryujinx"),
        binary(version),
    )
    .expect("write the executable");
}

pub fn build_native(home: &Home, version: &str) {
    std::fs::write(home.path().join("usr/bin/ryujinx"), binary(version))
        .expect("write the executable");
}
