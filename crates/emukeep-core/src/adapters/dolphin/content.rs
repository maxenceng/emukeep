use std::fs;
use std::path::{Component, Path};

use super::codes;
use super::installs::Found;
use crate::adapters::codec::{self, Format};
use crate::adapters::{AdapterError, OpenFile};
use crate::intent::{Content, Enabling};

pub(super) fn stage(
    target: &str,
    found: &Found,
    game: &str,
    file: &mut OpenFile,
    files: &Path,
    content: &Content,
) -> Result<(), AdapterError> {
    let text = match content {
        Content::Place(relative) => {
            codes::place(file.codec.render(), &content_file(files, relative)?)
        }
        Content::Enable(Enabling { name, .. }) => {
            let own = file.codec.render().to_owned();
            let kind = codes::code_section(&own, name)
                .or_else(|| shipped_section(found, game, name))
                .ok_or_else(|| AdapterError::ContentNotFound {
                    target: target.to_owned(),
                    game: game.to_owned(),
                    name: name.clone(),
                })?;
            codes::enable(&own, kind, name)
        }
    };
    file.codec = codec::open(Format::Ini, &file.path.display().to_string(), &text)?;
    Ok(())
}

fn content_file(files: &Path, relative: &Path) -> Result<String, AdapterError> {
    let path = files.join(relative);
    let inside = relative
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    let io = |message: String| AdapterError::Io {
        path: path.clone(),
        message,
    };
    if !inside {
        return Err(io("a content file is a path inside files/".to_owned()));
    }
    fs::read_to_string(&path).map_err(|err| io(err.to_string()))
}

fn shipped_section(found: &Found, game: &str, name: &str) -> Option<&'static codes::Sections> {
    let dir = found.sys_game_settings.as_ref()?;
    let prefix = game.get(..3)?;
    [game, prefix].iter().find_map(|stem| {
        codes::code_section(
            &fs::read_to_string(dir.join(format!("{stem}.ini"))).ok()?,
            name,
        )
    })
}
