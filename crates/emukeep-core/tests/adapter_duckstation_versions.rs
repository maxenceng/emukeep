//! Where DuckStation's version comes from: the text of the binary inside an AppImage, taken out
//! with the AppImage's own runtime and never by starting it; the metainfo of a Flatpak; and for
//! a native install its metainfo, else the text of its binary.

mod support;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use emukeep_core::adapters::version::{Version, VersionScheme};
use emukeep_core::adapters::{Adapter, AppImageRuntime, DuckstationAdapter, Host};
use support::appimage::StandIn;
use support::homes::Home;

fn build(text: &str) -> Option<Version> {
    VersionScheme::CommitsSinceTag.parse(text)
}

/// A binary that holds `strings`, each between NULs, as a compiler lays out string literals.
fn binary(strings: &[&str]) -> Vec<u8> {
    let mut bytes = b"\x7fELF\0".to_vec();
    for text in strings {
        bytes.extend_from_slice(text.as_bytes());
        bytes.push(0);
    }
    bytes
}

fn version_in_appimage(binary: &[u8]) -> Option<Version> {
    let home = Home::from_fixture("duckstation-appimage");
    let runtime = StandIn::new().member("usr/bin/duckstation-qt", binary);
    let adapter =
        DuckstationAdapter::with_runtime("duckstation", Host::at(home.path()), Arc::new(runtime));
    adapter.installs()[0].version.clone()
}

#[test]
fn an_appimages_version_is_the_build_text_of_its_binary() {
    let tag_and_describe = binary(&["libQt6Core.so.6", "0.1-13119-g77844bb79", "0.1-13119"]);
    assert_eq!(version_in_appimage(&tag_and_describe), build("0.1-13119"));

    let describe_only = binary(&["0.1-13119-g77844bb79"]);
    assert_eq!(version_in_appimage(&describe_only), build("0.1-13119"));

    let release = binary(&["v0.1-12640", "v0.1-12640"]);
    assert_eq!(version_in_appimage(&release), build("0.1-12640"));
}

#[test]
fn a_binary_with_no_build_text_a_cut_one_or_two_different_ones_leaves_the_version_unknown() {
    for strings in [
        vec!["libQt6Core.so.6", "1.5.4"],
        vec!["0.1", "0.1-", "0.1-x", "0.1-13119-dirty"],
        vec!["0.1-13119", "0.1-13120"],
    ] {
        assert_eq!(version_in_appimage(&binary(&strings)), None, "{strings:?}");
    }
}

#[test]
fn build_text_that_is_only_part_of_a_longer_string_is_not_a_version() {
    for text in [
        "libfoo-0.1-2",
        "0.1-13119.so",
        "see 0.1-13119",
        "0.1-13119 and more",
    ] {
        assert_eq!(version_in_appimage(&binary(&[text])), None, "{text}");
    }
}

#[test]
fn build_text_is_found_wherever_the_binary_holds_it_even_across_a_read_boundary() {
    let padding = |len: usize| vec![b'x'; len];
    for len in [0, 1, 4096, 65_530, 65_536, 200_000] {
        let mut bytes = padding(len);
        bytes.push(0);
        bytes.extend(binary(&["0.1-13119-g77844bb79"]));
        bytes.extend(padding(70_000));
        assert_eq!(version_in_appimage(&bytes), build("0.1-13119"), "{len}");
    }
}

#[test]
fn an_image_without_the_binary_or_that_cannot_be_run_has_a_version_unknown_and_its_files_known() {
    let home = Home::from_fixture("duckstation-appimage");
    for runtime in [StandIn::new(), StandIn::unrunnable()] {
        let adapter = DuckstationAdapter::with_runtime(
            "duckstation",
            Host::at(home.path()),
            Arc::new(runtime),
        );

        let installs = adapter.installs();

        assert_eq!(installs.len(), 1);
        assert_eq!(installs[0].version, None);
        assert!(installs[0].files.contains_key("settings.ini"));
    }
}

/// A runtime that unpacks like a stand-in and remembers the folder it was given.
#[derive(Debug)]
struct Remembering {
    inner: StandIn,
    folders: Mutex<Vec<PathBuf>>,
}

impl AppImageRuntime for Remembering {
    fn extract(&self, image: &Path, pattern: &str, into: &Path) -> io::Result<()> {
        self.folders.lock().expect("lock").push(into.to_owned());
        self.inner.extract(image, pattern, into)
    }
}

#[test]
fn the_folder_the_binary_was_taken_out_into_is_removed_afterwards() {
    let home = Home::from_fixture("duckstation-appimage");
    let runtime = Arc::new(Remembering {
        inner: StandIn::new().member("usr/bin/duckstation-qt", &binary(&["0.1-13119"])),
        folders: Mutex::default(),
    });
    let adapter =
        DuckstationAdapter::with_runtime("duckstation", Host::at(home.path()), runtime.clone());

    let installs = adapter.installs();

    assert_eq!(installs[0].version, build("0.1-13119"));
    let folders = runtime.folders.lock().expect("lock").clone();
    assert_eq!(folders.len(), 1);
    assert!(
        !folders[0].exists(),
        "{} is still there",
        folders[0].display()
    );
}

#[test]
fn the_flatpaks_version_is_the_newest_release_of_its_metainfo() {
    let home = Home::from_fixture("duckstation-flatpak");
    let adapter = DuckstationAdapter::new("duckstation", Host::at(home.path()));

    assert_eq!(adapter.installs()[0].version, build("0.1-12640"));

    let metainfo = home.path().join(
        ".local/share/flatpak/app/org.duckstation.DuckStation/current/active/files/share/metainfo/org.duckstation.DuckStation.metainfo.xml",
    );
    fs::write(
        metainfo,
        "<releases><release version=\"v0.1-12640\"/><release version=\"0.1-13119\"/></releases>",
    )
    .expect("write the metainfo");
    assert_eq!(
        adapter.installs()[0].version,
        build("0.1-13119"),
        "by build number"
    );
}

fn native_host(home: &Home) -> Host {
    Host {
        path: vec![home.path().join("usr/bin")],
        ..Host::at(home.path())
    }
}

fn write_metainfo(home: &Home, name: &str, version: &str) {
    let dir = home.path().join("usr/share/metainfo");
    fs::create_dir_all(&dir).expect("create the metainfo folder");
    fs::write(
        dir.join(name),
        format!("<releases><release version=\"{version}\"/></releases>"),
    )
    .expect("write a metainfo file");
}

#[test]
fn a_native_install_without_metainfo_reads_its_binary() {
    let home = Home::from_fixture("duckstation-native");
    let adapter = DuckstationAdapter::new("duckstation", native_host(&home));

    assert_eq!(adapter.installs()[0].version, build("0.1-13119"));
}

#[test]
fn a_native_installs_metainfo_comes_before_its_binary() {
    let home = Home::from_fixture("duckstation-native");
    write_metainfo(
        &home,
        "org.duckstation.DuckStation.metainfo.xml",
        "v0.1-12777",
    );
    let adapter = DuckstationAdapter::new("duckstation", native_host(&home));

    assert_eq!(adapter.installs()[0].version, build("0.1-12777"));
}

#[test]
fn a_native_installs_version_is_not_taken_from_another_apps_metainfo() {
    let home = Home::from_fixture("duckstation-native");
    for name in [
        "org.example.Calendar.metainfo.xml",
        "org.duckstation.DuckStationx.xml",
        "org.duckstation.DuckStation-Nightly.metainfo.xml",
    ] {
        write_metainfo(&home, name, "0.1-99999");
    }
    let adapter = DuckstationAdapter::new("duckstation", native_host(&home));

    assert_eq!(
        adapter.installs()[0].version,
        build("0.1-13119"),
        "another app's file is not DuckStation's, and the binary says the rest"
    );
}

#[test]
fn a_native_binary_that_is_a_link_is_read_where_it_points() {
    let home = Home::from_fixture("duckstation-native");
    let real = home.path().join("opt/duckstation");
    fs::create_dir_all(&real).expect("create the real folder");
    let bin = home.path().join("usr/bin");
    fs::rename(bin.join("duckstation-qt"), real.join("duckstation-qt")).expect("move the binary");
    std::os::unix::fs::symlink(real.join("duckstation-qt"), bin.join("duckstation-qt"))
        .expect("link the binary");
    let adapter = DuckstationAdapter::new("duckstation", native_host(&home));

    assert_eq!(adapter.installs()[0].version, build("0.1-13119"));
}
