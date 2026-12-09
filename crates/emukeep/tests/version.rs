use std::process::Command;

#[test]
fn version_flag_prints_the_cargo_version() {
    let output = Command::new(env!("CARGO_BIN_EXE_emukeep"))
        .arg("--version")
        .output()
        .expect("run emukeep");

    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        format!("emukeep {}", env!("CARGO_PKG_VERSION"))
    );
}
