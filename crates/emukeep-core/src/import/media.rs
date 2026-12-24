//! ES-DE's media: one folder per type under a system's media folder (`covers`, `videos`...), each
//! holding files named after the game with the type's own extension.
//!
//! A game that is a folder shown as a file (`Game.m3u/`) has its media named with the extension
//! kept: `Game.m3u.png`.

use std::fs;
use std::path::Path;

use super::steps::Step;

/// The renames that give `from` the media of `to`, and what they leave.
#[derive(Debug, Default)]
pub(super) struct Renames {
    pub steps: Vec<Step>,
    /// A rename not made because its new name is taken: the pair is left as it is.
    pub conflicts: Vec<String>,
}

/// Renames every file `<from>.<ext>` of each media type folder in `media` to `<to>.<ext>`, unless
/// `skip` holds for the part after `from` (what is left of the name, which starts with the dot).
pub(super) fn rename(media: &Path, from: &str, to: &str, skip: &dyn Fn(&str) -> bool) -> Renames {
    let mut renames = Renames::default();
    let Ok(types) = fs::read_dir(media) else {
        return renames;
    };
    let mut types: Vec<_> = types
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect();
    types.sort();
    for dir in types {
        let Ok(files) = fs::read_dir(&dir) else {
            continue;
        };
        let mut names: Vec<String> = files
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_ok_and(|kind| !kind.is_dir()))
            .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
            .collect();
        names.sort();
        for name in &names {
            let Some(rest) = name.strip_prefix(from) else {
                continue;
            };
            if !rest.starts_with('.') || skip(rest) {
                continue;
            }
            let renamed = format!("{to}{rest}");
            if names.contains(&renamed) {
                renames.conflicts.push(format!(
                    "{} and {renamed} are both in {}: neither is touched",
                    name,
                    dir.display()
                ));
            } else {
                renames.steps.push(Step::Move {
                    from: dir.join(name),
                    to: dir.join(renamed),
                });
            }
        }
    }
    renames
}
