use std::fs;
use std::path::{Component, Path, PathBuf};

use super::Serial;
use super::patch_config::{self, Chain};
use super::patch_file::{self, Listing};
use crate::adapters::adapter::{AdapterError, GameFiles, GlobalFiles, OpenFile, Run};
use crate::adapters::codec::{self, Format};
use crate::adapters::content::{inside, stage_text, stage_text_in};
use crate::adapters::serial::SerialForm;
use crate::intent::{Content, Enabling};

pub(super) const PATCHES: &str = "patches";

const DOWNLOADED: &str = "patch.yml";
const IMPORTED: &str = "imported_patch.yml";

pub(super) struct Game<'a> {
    pub target: &'a str,
    pub serial: &'a Serial,
    pub patches: &'a Path,
    pub config: &'a Path,
}

fn refused(target: &str, name: &Path, reason: String) -> AdapterError {
    AdapterError::ContentRefused {
        target: target.to_owned(),
        name: name.display().to_string(),
        reason,
    }
}

fn io_error(path: &Path, message: impl ToString) -> AdapterError {
    AdapterError::Io {
        path: path.to_owned(),
        message: message.to_string(),
    }
}

pub(super) fn file_name(target: &str, relative: &Path) -> Result<String, AdapterError> {
    relative
        .components()
        .next_back()
        .and_then(|part| match part {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .map(str::to_owned)
        .ok_or_else(|| refused(target, relative, "is not a file name".to_owned()))
}

pub(super) fn placed_serial(
    target: &str,
    relative: &Path,
    name: &str,
) -> Result<Serial, AdapterError> {
    let own = |what: &str| {
        refused(
            target,
            relative,
            format!(
                "`{name}` is {what}: place the patches of a game as `<serial>_patch.yml`, such as `NPUA80706_patch.yml`"
            ),
        )
    };
    match name {
        DOWNLOADED => Err(own("RPCS3's own downloaded patch file, which it replaces each time it downloads patches")),
        IMPORTED => Err(own("RPCS3's own file for the patches it imports")),
        _ => name
            .strip_suffix("_patch.yml")
            .and_then(|stem| Serial::parse(SerialForm::Ps3, stem))
            .ok_or_else(|| {
                refused(
                    target,
                    relative,
                    format!(
                        "RPCS3 applies only `{DOWNLOADED}`, `{IMPORTED}` and `<serial>_patch.yml` of the game it boots, so `{name}` would never be applied: name it `<serial>_patch.yml`, the serial being nine capital letters or digits, such as `NPUA80706_patch.yml`"
                    ),
                )
            }),
    }
}

struct PatchFile {
    name: String,
    serial: Serial,
    source: PathBuf,
    text: String,
}

fn read_patch_file(
    target: &str,
    source: &Path,
    relative: &Path,
) -> Result<PatchFile, AdapterError> {
    let relative = inside(source, relative)?;
    let name = file_name(target, &relative)?;
    let serial = placed_serial(target, &relative, &name)?;
    let path = source.join(&relative);
    let text = fs::read_to_string(&path).map_err(|err| io_error(&path, err))?;
    patch_file::listings(&path.display().to_string(), &text, &serial)?;
    Ok(PatchFile {
        name,
        serial,
        source: path,
        text,
    })
}

pub(super) fn stage_global(
    target: &str,
    patches: &Path,
    files: &mut GlobalFiles,
    source: &Path,
    item: &Content,
) -> Result<(), AdapterError> {
    match item {
        Content::Enable(Enabling { name, .. }) => Err(AdapterError::ContentRefused {
            target: target.to_owned(),
            name: name.clone(),
            reason: "RPCS3 matches every patch by the serial of a game: enable it for a game, in `[game.<serial>]`".to_owned(),
        }),
        Content::Place(relative) => {
            let file = read_patch_file(target, source, relative)?;
            stage_text_in(
                target,
                "",
                &mut files.own,
                None,
                file.source,
                &file.text,
                patches.join(&file.name),
            )
        }
    }
}

pub(super) fn stage(
    game: &Game<'_>,
    files: &mut GameFiles,
    source: &Path,
    item: &Content,
    run: &Run<'_>,
) -> Result<(), AdapterError> {
    match item {
        Content::Place(relative) => place(game, files, source, relative),
        Content::Enable(Enabling { name, .. }) => enable(game, files, run, name),
    }
}

fn place(
    game: &Game<'_>,
    files: &mut GameFiles,
    source: &Path,
    relative: &Path,
) -> Result<(), AdapterError> {
    let file = read_patch_file(game.target, source, relative)?;
    if file.serial != *game.serial {
        return Err(refused(
            game.target,
            relative,
            format!(
                "is the patch file of {}, not of game {}: RPCS3 applies `<serial>_patch.yml` to the game of that serial",
                file.serial, game.serial
            ),
        ));
    }
    stage_text(
        game.target,
        game.serial.as_str(),
        files,
        file.source,
        &file.text,
        game.patches.join(file.name),
    )
}

fn listed(game: &Game<'_>, files: &GameFiles, run: &Run<'_>) -> Result<Vec<Listing>, AdapterError> {
    let own = format!("{}_patch.yml", game.serial.as_str());
    let mut found = Vec::new();
    for name in [DOWNLOADED, IMPORTED, own.as_str()] {
        let path: PathBuf = game.patches.join(name);
        let text = if let Some(staged) = files.beside.iter().find(|file| file.path == path) {
            staged.codec.render().to_owned()
        } else if let Some(staged) = run.staged(&path) {
            staged.to_owned()
        } else {
            match fs::read_to_string(&path) {
                Ok(text) => text,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
                Err(err) => return Err(io_error(&path, err)),
            }
        };
        found.extend(patch_file::listings(
            &path.display().to_string(),
            &text,
            game.serial,
        )?);
    }
    Ok(found)
}

fn enable(
    game: &Game<'_>,
    files: &mut GameFiles,
    run: &Run<'_>,
    name: &str,
) -> Result<(), AdapterError> {
    let chains: Vec<Chain> = listed(game, files, run)?
        .iter()
        .filter(|listing| listing.name == name)
        .flat_map(Chain::of)
        .collect();
    if chains.is_empty() {
        return Err(AdapterError::ContentNotFound {
            target: game.target.to_owned(),
            game: game.serial.as_str().to_owned(),
            name: name.to_owned(),
        });
    }
    let path = game.config.join(patch_config::FILE);
    if let Some(open) = files.beside.iter_mut().find(|file| file.path == path) {
        patch_config::add(open.codec.as_mut(), game.serial, &chains)?;
        return Ok(());
    }
    let original = match run.staged(&path) {
        Some(staged) => staged.to_owned(),
        None => match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(err) => return Err(io_error(&path, err)),
        },
    };
    let held = if original.trim() == "{}" {
        ""
    } else {
        original.as_str()
    };
    let mut codec = codec::open(Format::Yaml, &path.display().to_string(), held)?;
    patch_config::start(codec.as_mut(), game.serial, &chains)?;
    files.beside.push(OpenFile {
        path,
        original,
        codec,
    });
    Ok(())
}
