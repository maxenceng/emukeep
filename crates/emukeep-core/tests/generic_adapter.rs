//! The generic file adapter beyond the contract: its install, what it declines, the running
//! check without a declared process, placing content, and an apply that is all or nothing.

mod support;

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use emukeep_core::adapters::{
    Adapter, AdapterError, GenericFileAdapter, InstallKind, ProcessList, RunState, stage_entries,
};
use emukeep_core::intent::{NativeKey, ProcessSpec, Target, TargetKind, Value};
use support::contract::FakeProcesses;
use support::homes::{Home, adapter_for, apply, set};

const RPCS3: &str =
    "[paths]\n\"config.yml\" = { path = \"~/.config/rpcs3/config.yml\", format = \"yaml\" }\n";

/// PPSSPP stays a generic target: its settings file is declared, and nothing else is known of it.
const PPSSPP: &str = "[paths]\n\"ppsspp.ini\" = { path = \"~/.config/ppsspp/PSP/SYSTEM/ppsspp.ini\", format = \"ini\" }\n";

#[test]
fn the_install_of_a_generic_target_is_its_declared_files_with_the_home_expanded() {
    let home = Home::from_fixture("rpcs3");
    let adapter = adapter_for("rpcs3", RPCS3, home.path());

    let installs = adapter.installs();

    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].kind, InstallKind::Declared);
    assert_eq!(installs[0].version, None, "a generic target has no version");
    assert_eq!(
        installs[0].files["config.yml"],
        home.path().join(".config/rpcs3/config.yml")
    );
    assert!(adapter.version_scheme().is_none());
}

#[test]
fn only_a_leading_tilde_slash_is_the_home() {
    let home = Home::from_fixture("rpcs3");
    let toml = "[paths]\n\"a.ini\" = { path = \"/etc/a.ini\", format = \"ini\" }\n\
                \"b.ini\" = { path = \"~other/b.ini\", format = \"ini\" }\n\
                \"c.ini\" = { path = \"a~/c.ini\", format = \"ini\" }\n\
                \"d.ini\" = { path = \"~\", format = \"ini\" }\n";
    let files = adapter_for("odd", toml, home.path())
        .installs()
        .remove(0)
        .files;
    assert_eq!(files["a.ini"], Path::new("/etc/a.ini"));
    assert_eq!(files["b.ini"], Path::new("~other/b.ini"));
    assert_eq!(files["c.ini"], Path::new("a~/c.ini"));
    assert_eq!(files["d.ini"], home.path());
}

#[test]
fn a_target_with_a_missing_file_does_not_stop_another_target() {
    let home = Home::from_fixture("rpcs3");
    let lost = adapter_for(
        "lost",
        "[paths]\n\"a.ini\" = { path = \"~/nowhere/a.ini\", format = \"ini\" }\n",
        home.path(),
    );
    let rpcs3 = adapter_for("rpcs3", RPCS3, home.path());
    let frame_limit = NativeKey::new("config.yml", Some("Video"), "Resolution Scale");
    let entries = [
        set(
            "lost",
            &NativeKey::new("a.ini", None, "x"),
            Value::Integer(1),
        ),
        set("rpcs3", &frame_limit, Value::Integer(150)),
    ];

    let lost_result = apply(lost.as_ref(), &entries);
    let rpcs3_result = apply(rpcs3.as_ref(), &entries);

    assert!(matches!(lost_result, Err(AdapterError::NotFound { .. })));
    assert_eq!(rpcs3_result.expect("applied").len(), 1);
    assert!(
        !home.path().join("nowhere").exists(),
        "no file or dir is created"
    );
}

#[test]
fn a_file_the_target_does_not_declare_is_refused_before_anything_is_written() {
    let home = Home::from_fixture("rpcs3");
    let before = home.read(".config/rpcs3/config.yml");
    let adapter = adapter_for("rpcs3", RPCS3, home.path());
    let entries = [
        set(
            "rpcs3",
            &NativeKey::new("config.yml", Some("Video"), "Resolution Scale"),
            Value::Integer(150),
        ),
        set(
            "rpcs3",
            &NativeKey::new("vfs.yml", None, "x"),
            Value::Integer(1),
        ),
    ];

    let err = apply(adapter.as_ref(), &entries).expect_err("refused");

    assert!(matches!(err, AdapterError::UnknownFile { .. }), "{err:?}");
    assert_eq!(home.read(".config/rpcs3/config.yml"), before);
}

#[test]
fn a_file_its_codec_refuses_stops_the_target_with_nothing_written() {
    let home = Home::from_fixture("rpcs3");
    fs::write(home.path().join("good.ini"), "[S]\nk = 1\n").expect("write");
    fs::write(home.path().join("bad.json"), "{ not json").expect("write");
    let toml = "[paths]\n\"good.ini\" = { path = \"~/good.ini\", format = \"ini\" }\n\
                \"bad.json\" = { path = \"~/bad.json\", format = \"json\" }\n";
    let adapter = adapter_for("pair", toml, home.path());
    let entries = [
        set(
            "pair",
            &NativeKey::new("good.ini", Some("S"), "k"),
            Value::Integer(2),
        ),
        set(
            "pair",
            &NativeKey::new("bad.json", None, "k"),
            Value::Integer(2),
        ),
    ];

    let err = apply(adapter.as_ref(), &entries).expect_err("refused");

    assert!(matches!(err, AdapterError::Codec(_)), "{err:?}");
    assert_eq!(
        home.read("good.ini"),
        "[S]\nk = 1\n",
        "the good file is not written"
    );
}

#[test]
fn without_a_declared_process_the_adapter_cannot_check_whether_it_runs() {
    let home = Home::from_fixture("ppsspp");
    let adapter = adapter_for("ppsspp", PPSSPP, home.path());
    let everything = FakeProcesses {
        names: vec!["PPSSPPSDL"],
        flatpak: vec!["org.ppsspp.PPSSPP"],
    };
    assert_eq!(adapter.is_running(&everything), RunState::Undeclared);
}

#[test]
fn a_process_declared_with_neither_name_nor_app_id_is_not_a_not_running() {
    let target = Target {
        kind: TargetKind::Generic,
        paths: BTreeMap::new(),
        process: Some(ProcessSpec {
            name: None,
            flatpak: None,
        }),
        content_dir: None,
        start: None,
        launch: Default::default(),
        first_run: None,
    };
    let adapter = GenericFileAdapter::new("odd", &target, Path::new("/path/to/home"));
    let nothing = FakeProcesses {
        names: vec![],
        flatpak: vec![],
    };
    assert_eq!(adapter.is_running(&nothing), RunState::Undeclared);
}

/// A process list that cannot be read.
struct Unlistable;

impl ProcessList for Unlistable {
    fn process_names(&self) -> io::Result<Vec<String>> {
        Err(io::Error::other("no /proc"))
    }

    fn flatpak_apps(&self) -> io::Result<Vec<String>> {
        Err(io::Error::other("no flatpak"))
    }
}

#[test]
fn a_process_list_that_cannot_be_read_is_not_a_not_running() {
    let home = Home::from_fixture("rpcs3");
    let both = format!("{RPCS3}[process]\nname = \"rpcs3\"\nflatpak = \"net.rpcs3.RPCS3\"\n");
    let adapter = adapter_for("rpcs3", &both, home.path());

    assert_eq!(adapter.is_running(&Unlistable), RunState::CannotList);
    // What could be listed and found still counts: it is running whatever the other list says.
    let found = FakeProcesses {
        names: vec!["rpcs3"],
        flatpak: vec![],
    };
    assert_eq!(adapter.is_running(&found), RunState::Running);
}

#[test]
fn a_long_process_name_matches_the_name_linux_cuts_to_15_bytes() {
    let home = Home::from_fixture("rpcs3");
    let toml = format!("{RPCS3}[process]\nname = \"duckstation-qt-x64-ReleaseLTCG\"\n");
    let adapter = adapter_for("rpcs3", &toml, home.path());
    let cut = FakeProcesses {
        names: vec!["duckstation-qt-"],
        flatpak: vec![],
    };
    let other = FakeProcesses {
        names: vec!["duckstation-qt"],
        flatpak: vec![],
    };
    assert_eq!(adapter.is_running(&cut), RunState::Running);
    assert_eq!(adapter.is_running(&other), RunState::NotRunning);
}

#[test]
fn what_a_generic_target_has_no_knowledge_of_is_unsupported() {
    let home = Home::from_fixture("rpcs3");
    let adapter = adapter_for("rpcs3", RPCS3, home.path());
    let install = &adapter.installs()[0];

    assert!(
        adapter
            .game_file(install, "BLES00001", "config.yml")
            .is_err()
    );
    assert!(adapter.probe_recipe(install).is_err());
    assert!(adapter.id_rules(install).is_err());
    let err = adapter
        .game_file(install, "BLES00001", "config.yml")
        .expect_err("unsupported");
    assert_eq!(
        err.to_string(),
        "per-game files is not supported for this target"
    );
}

#[test]
fn every_fixture_home_names_its_source() {
    let root = support::fixtures().join("homes");
    let mut homes = 0;
    for entry in fs::read_dir(&root).expect("read the homes") {
        let dir = entry.expect("a home").path();
        let source = fs::read_to_string(dir.join("SOURCE"))
            .unwrap_or_else(|_| panic!("{} has no SOURCE", dir.display()));
        let files = support::files_under(&dir.join("home"));
        assert!(!files.is_empty(), "{} is empty", dir.display());
        for file in files {
            let relative = file.strip_prefix(dir.join("home")).expect("under home");
            assert!(
                source.contains(&relative.display().to_string()),
                "SOURCE of {} does not list {}",
                dir.display(),
                relative.display()
            );
        }
        homes += 1;
    }
    assert_eq!(homes, 43);
}

fn files_dir(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("temp dir");
    for (path, text) in files {
        let path = dir.path().join(path);
        fs::create_dir_all(path.parent().expect("a parent")).expect("create a dir");
        fs::write(path, text).expect("write a content file");
    }
    dir
}

#[test]
fn place_copies_a_file_into_the_content_dir_keeping_its_path_under_files() {
    let home = Home::from_fixture("ppsspp");
    let toml = format!("content_dir = \"~/.config/ppsspp/patches\"\n{PPSSPP}");
    let adapter = adapter_for("ppsspp", &toml, home.path());
    let files = files_dir(&[
        ("patch.yml", "Version: 1.2\n"),
        ("BLES00001/mod.yml", "x: 1\n"),
    ]);

    let flat = adapter
        .place_content(files.path(), Path::new("patch.yml"))
        .expect("placed");
    let nested = adapter
        .place_content(files.path(), Path::new("BLES00001/mod.yml"))
        .expect("placed");

    let content = home.path().join(".config/ppsspp/patches");
    assert_eq!(flat, content.join("patch.yml"));
    assert_eq!(nested, content.join("BLES00001/mod.yml"));
    assert_eq!(fs::read_to_string(flat).expect("read"), "Version: 1.2\n");
    assert_eq!(fs::read_to_string(nested).expect("read"), "x: 1\n");
}

#[test]
fn placing_again_replaces_the_copy() {
    let home = Home::from_fixture("ppsspp");
    let toml = format!("content_dir = \"~/patches\"\n{PPSSPP}");
    let adapter = adapter_for("ppsspp", &toml, home.path());
    let first = files_dir(&[("p.yml", "old\n")]);
    let second = files_dir(&[("p.yml", "new\n")]);

    adapter
        .place_content(first.path(), Path::new("p.yml"))
        .expect("placed");
    let placed = adapter
        .place_content(second.path(), Path::new("p.yml"))
        .expect("placed");

    assert_eq!(fs::read_to_string(placed).expect("read"), "new\n");
}

#[test]
fn place_without_a_content_dir_or_a_file_or_out_of_files_is_refused() {
    let home = Home::from_fixture("ppsspp");
    let files = files_dir(&[("p.yml", "x\n")]);
    let without = adapter_for("ppsspp", PPSSPP, home.path());
    assert!(matches!(
        without.place_content(files.path(), Path::new("p.yml")),
        Err(AdapterError::Unsupported(_))
    ));

    let toml = format!("content_dir = \"~/patches\"\n{PPSSPP}");
    let with = adapter_for("ppsspp", &toml, home.path());
    assert!(matches!(
        with.place_content(files.path(), Path::new("missing.yml")),
        Err(AdapterError::Io { .. })
    ));
    for escape in ["../p.yml", "/etc/passwd"] {
        assert!(
            matches!(
                with.place_content(files.path(), Path::new(escape)),
                Err(AdapterError::Io { .. })
            ),
            "{escape}"
        );
    }
    assert!(!home.path().join("patches").exists(), "nothing was placed");
}

#[test]
fn a_place_written_with_a_leading_dot_slash_is_placed_like_one_without() {
    let home = Home::from_fixture("ppsspp");
    let toml = format!("content_dir = \"~/patches\"\n{PPSSPP}");
    let adapter = adapter_for("ppsspp", &toml, home.path());
    let files = files_dir(&[("sub/p.yml", "x\n")]);

    let placed = adapter
        .place_content(files.path(), Path::new("./sub/./p.yml"))
        .expect("placed");

    assert_eq!(placed, home.path().join("patches/sub/p.yml"));
    assert_eq!(fs::read_to_string(placed).expect("read"), "x\n");
}

#[test]
fn a_symlinked_config_is_written_through_and_stays_a_link() {
    let home = Home::from_fixture("rpcs3");
    let config = home.path().join(".config/rpcs3/config.yml");
    let elsewhere = home.path().join("sdcard/config.yml");
    fs::create_dir_all(elsewhere.parent().expect("a parent")).expect("create a dir");
    fs::rename(&config, &elsewhere).expect("move the config");
    std::os::unix::fs::symlink(&elsewhere, &config).expect("link the config");
    let adapter = adapter_for("rpcs3", RPCS3, home.path());
    let entries = [set(
        "rpcs3",
        &NativeKey::new("config.yml", Some("Video"), "Resolution Scale"),
        Value::Integer(150),
    )];

    apply(adapter.as_ref(), &entries).expect("applied");

    assert!(
        fs::symlink_metadata(&config)
            .expect("stat the link")
            .file_type()
            .is_symlink(),
        "the link is kept"
    );
    let written = fs::read_to_string(&elsewhere).expect("read the linked file");
    assert!(written.contains("Resolution Scale: 150"), "{written}");
}

#[test]
fn staging_edits_in_memory_and_writes_nothing() {
    let home = Home::from_fixture("rpcs3");
    let before = home.read(".config/rpcs3/config.yml");
    let adapter = adapter_for("rpcs3", RPCS3, home.path());
    let entries = [set(
        "rpcs3",
        &NativeKey::new("config.yml", Some("Video"), "Resolution Scale"),
        Value::Integer(150),
    )];

    let staged = stage_entries(adapter.as_ref(), &adapter.installs()[0], &entries).expect("staged");

    assert_eq!(staged.len(), 1);
    assert!(staged[0].codec.render().contains("Resolution Scale: 150"));
    assert_eq!(
        home.read(".config/rpcs3/config.yml"),
        before,
        "nothing is written"
    );
}

#[test]
fn the_destination_of_a_content_file_is_known_without_placing_it() {
    let home = Home::from_fixture("ppsspp");
    let toml = format!("content_dir = \"~/patches\"\n{PPSSPP}");
    let adapter = adapter_for("ppsspp", &toml, home.path());
    let files = files_dir(&[("sub/p.yml", "x\n")]);

    let destination = adapter
        .content_destination(files.path(), Path::new("./sub/p.yml"))
        .expect("a destination");

    assert_eq!(destination, home.path().join("patches/sub/p.yml"));
    assert!(!home.path().join("patches").exists(), "nothing was placed");
    // The refusals are the ones placing makes, so a dry run refuses what a run would.
    for refused in ["missing.yml", "../p.yml"] {
        assert!(
            matches!(
                adapter.content_destination(files.path(), Path::new(refused)),
                Err(AdapterError::Io { .. })
            ),
            "{refused}"
        );
    }
}
