use std::fs;
use std::path::Path;

use super::steps::Step;

#[derive(Debug, Default)]
pub(super) struct Renames {
    pub steps: Vec<Step>,
    pub conflicts: Vec<String>,
}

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
