//! The checks of `import` that are about Switch files: `nsz` and whether Eden still needs it, Eden's
//! keys, and Eden's external content folder, which is where updates and DLC go.

use std::path::Path;

use super::{Check, Machine, Status};
use crate::import::switch::{Facts, facts_of};
use crate::intent::Intent;

/// The Switch checks. The checks about Eden are about the target `eden`, and are warnings: an Eden
/// with no content folder fails each update and DLC, and does not stop the import of base games or
/// of another system.
pub(super) fn checks(machine: &Machine<'_>, intent: &Intent, home: &Path) -> Vec<Check> {
    let facts = facts_of(
        machine.adapters.esde().as_ref(),
        machine.adapters.eden().as_ref(),
    );
    let configured = intent.nsz_program(home);
    vec![
        nsz(machine, configured.as_deref(), &facts),
        keys(&facts),
        content_folder(&facts),
    ]
}

/// Whether compressed files still need `nsz`, as a sentence that goes in the check.
fn needed(facts: &Facts) -> String {
    let Ok(eden) = &facts.eden else {
        return "compressed files need it: Eden was not found, so what it reads is not known"
            .to_owned();
    };
    if !eden.reads_compressed {
        let which = eden.version.as_ref().map_or_else(
            || "Eden's version cannot be read, so it counts as not reading".to_owned(),
            |version| format!("Eden {version} does not read"),
        );
        let from = eden
            .reads_compressed_from
            .as_ref()
            .map_or_else(String::new, |from| format!(" (Eden does from {from})"));
        return format!(
            "needed for compressed files: {which} .nsz or .xcz files as they are{from}"
        );
    }
    if facts.es_de_lists(".nsz") && facts.es_de_lists(".xcz") {
        return "not needed: Eden reads .nsz and .xcz files as they are and ES-DE's switch system lists them".to_owned();
    }
    "needed for compressed base games: Eden reads .nsz and .xcz files as they are, but ES-DE's switch system does not list them (compressed updates and DLC need nothing)".to_owned()
}

fn nsz(machine: &Machine<'_>, configured: Option<&Path>, facts: &Facts) -> Check {
    let needed = needed(facts);
    match machine.import.nsz(configured) {
        Ok(program) => Check::new(
            "nsz",
            Status::Ready,
            format!("found at {}; {needed}", program.display()),
        ),
        Err(why) => Check::new("nsz", Status::Warning, format!("{why}; {needed}")).fix(
            "install nsz (your distribution's package or pipx), or set [import.tools] nsz in emukeep.toml to its path",
        ),
    }
}

fn keys(facts: &Facts) -> Check {
    let name = "Eden keys";
    let eden = match &facts.eden {
        Ok(eden) => eden,
        Err(why) => return Check::new(name, Status::Warning, why.clone()).of("eden"),
    };
    let file = eden.keys.join("prod.keys");
    if file.is_file() {
        return Check::new(name, Status::Ready, file.display().to_string()).of("eden");
    }
    Check::new(
        name,
        Status::Warning,
        format!(
            "{} was not found: nsz cannot decompress without it, and Eden cannot run games",
            file.display()
        ),
    )
    .fix(format!(
        "put prod.keys, dumped from your own Switch, in {}",
        eden.keys.display()
    ))
    .of("eden")
}

fn content_folder(facts: &Facts) -> Check {
    let name = "Eden external content folder";
    let eden = match &facts.eden {
        Ok(eden) => eden,
        Err(why) => {
            return Check::new(
                name,
                Status::Warning,
                format!("{why}: updates and DLC have nowhere to go"),
            )
            .fix("install Eden and run it once")
            .of("eden");
        }
    };
    match &eden.content_folder {
        None => Check::new(
            name,
            Status::Warning,
            "Eden lists none: updates and DLC fail, base games still import",
        )
        .fix("add one in Eden's Settings \u{2192} General \u{2192} External Content")
        .of("eden"),
        Some(folder) if folder.is_dir() => {
            Check::new(name, Status::Ready, folder.display().to_string()).of("eden")
        }
        Some(folder) => Check::new(
            name,
            Status::Warning,
            format!("{} was not found", folder.display()),
        )
        .fix("connect its drive, or change the folder in Eden's Settings \u{2192} General \u{2192} External Content")
        .of("eden"),
    }
}
