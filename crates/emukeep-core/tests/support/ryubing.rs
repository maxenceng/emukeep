//! Shared by the Ryubing tests: adapters on fixture homes, the executable stand-in and the paths
//! the fixtures hold.

use std::sync::Arc;

use emukeep_core::adapters::{Host, RyubingAdapter};

use super::appimage::StandIn;
use super::homes::Home;

/// The base folder of the fixtures but the Flatpak's, under the home.
pub const CONFIG: &str = ".config/Ryujinx";

/// The Flatpak's base folder, under the home.
pub const FLATPAK_CONFIG: &str = ".var/app/io.github.ryubing.Ryujinx/config/Ryujinx";

/// A game of the fixtures with its own file, mods and cheats.
pub const GAME: &str = "01007300020fa000";

/// A second game of the fixtures with its own file.
pub const OTHER_GAME: &str = "0100000000010000";

fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// The version resource of an assembly as the executable holds it: UTF-16, the names and the
/// header bytes between them.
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

/// An executable that holds the version resource of a build of `version` (`1.4.0+a2b8127`), between
/// the resources of two other assemblies. Not a program.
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

/// An adapter on the home with only the tarball and the Flatpak in reach: the home's own host.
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

/// Sets the tarball's executable to a build of `version`.
pub fn build(home: &Home, version: &str) {
    std::fs::write(
        home.path().join("Applications/publish/Ryujinx"),
        binary(version),
    )
    .expect("write the executable");
}

/// Sets the native fixture's executable to a build of `version`.
pub fn build_native(home: &Home, version: &str) {
    std::fs::write(home.path().join("usr/bin/ryujinx"), binary(version))
        .expect("write the executable");
}
