use std::process::Command;

#[test]
fn intent_is_a_global_flag_taking_a_dir() {
    let output = Command::new(env!("CARGO_BIN_EXE_emukeep"))
        .arg("--help")
        .output()
        .expect("run emukeep");

    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("--intent <DIR>"));
}
