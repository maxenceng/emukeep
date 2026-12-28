//! `docs/user-actions.md` says how to try each command, so a new command needs a row there.

use std::path::Path;
use std::process::Command;

fn commands() -> Vec<String> {
    let help = Command::new(env!("CARGO_BIN_EXE_emukeep"))
        .arg("--help")
        .output()
        .expect("run emukeep");
    String::from_utf8_lossy(&help.stdout)
        .lines()
        .skip_while(|line| *line != "Commands:")
        .skip(1)
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| *name != "help")
        .map(str::to_owned)
        .collect()
}

#[test]
fn every_command_has_a_row_that_tries_it() {
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/user-actions.md");
    let page = std::fs::read_to_string(page).expect("read docs/user-actions.md");
    let commands = commands();
    assert!(commands.len() > 5, "the help lists its commands");

    let untried: Vec<_> = commands
        .iter()
        .filter(|name| {
            !page.lines().any(|line| {
                line.starts_with('|')
                    && (line.contains(&format!("ARGS=\"{name}"))
                        || line.contains(&format!("`emukeep {name}")))
            })
        })
        .collect();

    assert!(
        untried.is_empty(),
        "add a row to docs/user-actions.md saying how to try: {untried:?}"
    );
}
