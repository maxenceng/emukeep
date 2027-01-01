use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::Serial;
use super::index::{self, Index};
use super::patch_xml;
use crate::adapters::adapter::{AdapterError, GameFiles, GlobalFiles, OpenFile, Run};
use crate::adapters::codec::{self, Codec, Format};
use crate::adapters::content::{TextFile, inside, stage_text_in};
use crate::intent::{Content, Enabling};

pub(super) const PATCHES: &str = "patches";

pub(super) struct Game<'a> {
    pub target: &'a str,
    pub serial: &'a Serial,
    pub patches: &'a Path,
}

fn refused(target: &str, name: impl ToString, reason: String) -> AdapterError {
    AdapterError::ContentRefused {
        target: target.to_owned(),
        name: name.to_string(),
        reason,
    }
}

fn io_error(path: &Path, message: impl ToString) -> AdapterError {
    AdapterError::Io {
        path: path.to_owned(),
        message: message.to_string(),
    }
}

pub(super) fn destination_of(
    target: &str,
    files: &Path,
    relative: &Path,
) -> Result<(String, String), AdapterError> {
    let relative = inside(files, relative)?;
    let name_of = |path: &Path| {
        path.file_name()
            .and_then(std::ffi::OsStr::to_str)
            .map(str::to_owned)
    };
    let name = name_of(&relative).unwrap_or_default();
    if !Path::new(&name)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("xml"))
    {
        return Err(refused(
            target,
            relative.display(),
            "shadPS4 reads patch files in XML only: place a `.xml` file".to_owned(),
        ));
    }
    let folder = relative.parent().and_then(name_of).ok_or_else(|| {
        refused(
            target,
            relative.display(),
            "a patch file goes in a patch folder, named by its parent folder in files/: put it as `<folder>/<file>.xml`".to_owned(),
        )
    })?;
    Ok((folder, name))
}

struct PatchXml {
    folder: String,
    name: String,
    source: PathBuf,
    text: String,
    serials: Vec<String>,
}

fn read_patch_xml(target: &str, source: &Path, relative: &Path) -> Result<PatchXml, AdapterError> {
    let (folder, name) = destination_of(target, source, relative)?;
    let path = source.join(inside(source, relative)?);
    let text = fs::read_to_string(&path).map_err(|err| io_error(&path, err))?;
    let serials = patch_xml::title_ids(&patch_xml::open(&path.display().to_string(), &text)?)?;
    if serials.is_empty() {
        return Err(refused(
            target,
            relative.display(),
            "lists no `<TitleID>`, so its patch folder's index would load it for no game"
                .to_owned(),
        ));
    }
    Ok(PatchXml {
        folder,
        name,
        source: path,
        text,
        serials,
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
        Content::Enable(Enabling { name, .. }) => Err(refused(
            target,
            name,
            "shadPS4 matches every patch by the serial of a game: enable it for a game, in `[game.<serial>]`".to_owned(),
        )),
        Content::Place(relative) => {
            let file = read_patch_xml(target, source, relative)?;
            place(target, "", &mut files.own, None, &|_| None, patches, file)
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
        Content::Place(relative) => {
            let file = read_patch_xml(game.target, source, relative)?;
            let staged = |path: &Path| run.staged(path).map(str::to_owned);
            place(
                game.target,
                game.serial.as_str(),
                &mut files.beside,
                Some(&mut files.sources),
                &staged,
                game.patches,
                file,
            )
        }
        Content::Enable(Enabling { name, .. }) => enable(game, files, run, name),
    }
}

fn place(
    target: &str,
    game: &str,
    staged: &mut Vec<OpenFile>,
    sources: Option<&mut Vec<(PathBuf, PathBuf)>>,
    elsewhere: &dyn Fn(&Path) -> Option<String>,
    patches: &Path,
    file: PatchXml,
) -> Result<(), AdapterError> {
    let folder = patches.join(&file.folder);
    stage_text_in(
        target,
        game,
        staged,
        sources,
        file.source,
        &file.text,
        folder.join(&file.name),
    )?;
    let path = folder.join(index::FILE);
    let label = path.display().to_string();
    let at = match staged.iter().position(|open| open.path == path) {
        Some(at) => at,
        None => {
            let original = match elsewhere(&path) {
                Some(text) => text,
                None => match fs::read_to_string(&path) {
                    Ok(text) => text,
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
                    Err(err) => return Err(io_error(&path, err)),
                },
            };
            let held = if original.is_empty() {
                "{}\n"
            } else {
                &original
            };
            let codec = codec::open(Format::Json, &label, held)?;
            staged.push(OpenFile {
                path,
                original,
                codec,
            });
            staged.len() - 1
        }
    };
    let open = &mut staged[at];
    index::record(open.codec.as_mut(), &label, &file.name, &file.serials)?;
    let listed = Index::read(&label, open.codec.render())?;
    for serial in &file.serials {
        if let Some(other) = listed
            .files_for(serial)
            .into_iter()
            .find(|listed| *listed != file.name)
        {
            return Err(ambiguous(target, &label, serial, &[&file.name, other]));
        }
    }
    Ok(())
}

fn ambiguous(target: &str, index: &str, serial: &str, files: &[&str]) -> AdapterError {
    refused(
        target,
        index,
        format!(
            "lists {serial} for {}: shadPS4 loads only the first of them, so which patches apply would depend on their names",
            files.join(" and ")
        ),
    )
}

fn current(files: &GameFiles, run: &Run<'_>, path: &Path) -> Result<Option<String>, AdapterError> {
    if let Some(open) = files.beside.iter().find(|open| open.path == path) {
        return Ok(Some(open.codec.render().to_owned()));
    }
    if let Some(staged) = run.staged(path) {
        return Ok(Some(staged.to_owned()));
    }
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(io_error(path, err)),
    }
}

fn folders(game: &Game<'_>, files: &GameFiles, run: &Run<'_>) -> BTreeSet<PathBuf> {
    let mut found: BTreeSet<PathBuf> = fs::read_dir(game.patches)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    let staged = run
        .own
        .iter()
        .chain(run.games.iter().flat_map(|(_, game)| &game.beside))
        .chain(&files.beside);
    for open in staged {
        if open
            .path
            .file_name()
            .is_some_and(|name| name == index::FILE)
            && let Some(folder) = open.path.parent()
            && folder.parent() == Some(game.patches)
        {
            found.insert(folder.to_owned());
        }
    }
    found
}

struct Listed {
    folder: String,
    path: PathBuf,
    text: String,
}

fn listed(game: &Game<'_>, files: &GameFiles, run: &Run<'_>) -> Result<Vec<Listed>, AdapterError> {
    let mut found = Vec::new();
    for folder in folders(game, files, run) {
        let path = folder.join(index::FILE);
        let Some(text) = current(files, run, &path)? else {
            continue;
        };
        let label = path.display().to_string();
        let index = Index::read(&label, &text)?;
        let names = index.files_for(game.serial.as_str());
        let [file] = names.as_slice() else {
            if names.len() > 1 {
                return Err(ambiguous(game.target, &label, game.serial.as_str(), &names));
            }
            continue;
        };
        let patch_path = folder.join(file);
        if let Some(text) = current(files, run, &patch_path)? {
            found.push(Listed {
                folder: folder
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                path: patch_path,
                text,
            });
        }
    }
    Ok(found)
}

fn enable(
    game: &Game<'_>,
    files: &mut GameFiles,
    run: &Run<'_>,
    name: &str,
) -> Result<(), AdapterError> {
    let candidates = listed(game, files, run)?;
    let mut having: Vec<&Listed> = Vec::new();
    for candidate in &candidates {
        let label = candidate.path.display().to_string();
        let doc = patch_xml::open(&label, &candidate.text)?;
        if patch_xml::names(&doc)?.iter().any(|held| held == name) {
            having.push(candidate);
        }
    }
    if having.len() > 1 {
        let folders: Vec<&str> = having.iter().map(|found| found.folder.as_str()).collect();
        return Err(refused(
            game.target,
            name,
            format!(
                "is in the patch files of game {} in more than one patch folder ({}): shadPS4 would apply it from each; keep one",
                game.serial,
                folders.join(", ")
            ),
        ));
    }
    if having.is_empty() {
        return Err(AdapterError::ContentNotFound {
            target: game.target.to_owned(),
            game: game.serial.as_str().to_owned(),
            name: name.to_owned(),
        });
    }
    let wanted =
        |held: &str| held == name || files.enabled.iter().any(|enabled| enabled.name == held);
    let mut decided = Vec::new();
    for candidate in &candidates {
        let label = candidate.path.display().to_string();
        let mut doc = patch_xml::open(&label, &candidate.text)?;
        patch_xml::decide(&mut doc, &label, &wanted)?;
        decided.push((candidate, label, doc));
    }
    for (candidate, label, doc) in decided {
        match files
            .beside
            .iter_mut()
            .find(|open| open.path == candidate.path)
        {
            Some(open) if open.codec.is_content() => {
                open.codec = Box::new(TextFile::new(&label, doc.render()));
            }
            Some(open) => open.codec = Box::new(doc),
            None => files.beside.push(OpenFile {
                path: candidate.path.clone(),
                original: candidate.text.clone(),
                codec: Box::new(doc),
            }),
        }
    }
    files.enabled.push(Enabling::from(name));
    Ok(())
}

pub(super) fn check_run(target: &str, run: &Run<'_>) -> Result<Vec<String>, AdapterError> {
    let deciding: BTreeSet<&str> = run
        .games
        .iter()
        .filter(|(_, files)| !files.enabled.is_empty())
        .map(|(game, _)| game.as_str())
        .collect();
    let mut seen: Vec<(&Path, &str, Vec<String>)> = Vec::new();
    let mut warnings = Vec::new();
    for (game, files) in run.games {
        for open in files.beside.iter().filter(|open| {
            open.path
                .extension()
                .is_some_and(|extension| extension == "xml")
        }) {
            let label = open.path.display().to_string();
            let doc = patch_xml::open(&label, open.codec.render())?;
            let mut on = patch_xml::enabled(&doc)?;
            on.sort();
            if let Some((_, other, _)) = seen
                .iter()
                .find(|(path, _, wanted)| *path == open.path && *wanted != on)
            {
                return Err(refused(
                    target,
                    &label,
                    format!(
                        "is shared by games {other} and {game}, which the intent gives different patches: a patch file holds one isEnabled for each patch, whichever game boots"
                    ),
                ));
            }
            let first = !seen.iter().any(|(path, ..)| *path == open.path);
            seen.push((&open.path, game, on));
            if !first || !deciding.contains(game.as_str()) {
                continue;
            }
            let unnamed: Vec<String> = patch_xml::title_ids(&doc)?
                .into_iter()
                .filter(|serial| !deciding.contains(serial.as_str()))
                .collect();
            if !unnamed.is_empty() {
                warnings.push(format!(
                    "{label} also lists {}, which the intent names no patches for: shadPS4 keeps one isEnabled for each patch of a file, so they get the patches of {game}",
                    unnamed.join(", ")
                ));
            }
        }
    }
    Ok(warnings)
}
