use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::doctor;
use emukeep_core::update::{self, SystemFlatpak};

pub fn run(registry: &AdapterRegistry, intent_flag: Option<&Path>) -> ExitCode {
    let env = |name: &str| std::env::var_os(name);
    let intent = match doctor::load_intent(intent_flag, &env, registry) {
        Ok(intent) => intent,
        Err(check) => {
            eprint!("{}", doctor::check_text(&check));
            return ExitCode::FAILURE;
        }
    };
    let handled = update::handled_flatpaks(&intent, &|name| {
        let target = intent.targets().get(name)?;
        registry.adapter(name, target)
    });
    let never = || false;
    let others = match update::other_flatpaks(&SystemFlatpak::new(&never), &handled) {
        Ok(others) => others,
        Err(why) => {
            eprintln!("the installed Flatpaks cannot be listed: {why}");
            return ExitCode::FAILURE;
        }
    };
    for withheld in &others.withheld {
        eprintln!(
            "flatpak {}: left off the list: {}",
            withheld.app.line(),
            withheld.why
        );
    }
    let lines: String = others
        .listed
        .iter()
        .map(|app| format!("{}\n", app.line()))
        .collect();
    match std::io::stdout().write_all(lines.as_bytes()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("the list cannot be written: {why}");
            ExitCode::FAILURE
        }
    }
}
