//! What is read from the text `flatpak` prints.

use crate::update::flatpak::Remote;

/// The refs a `list --app --columns=ref` listing of `<id>/<arch>/<branch>` lines names. One line
/// of another shape refuses the whole listing: what is missing from it cannot be told.
pub(super) fn apps_of(listing: &str) -> Result<Vec<String>, String> {
    listing
        .lines()
        .map(|line| {
            let parts: Vec<&str> = line.split('/').collect();
            let named = |part: &&str| {
                !part.is_empty()
                    && part
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
            };
            if parts.len() == 3 && parts.iter().all(named) {
                Ok(format!("app/{line}"))
            } else {
                Err(format!(
                    "flatpak list printed a line that is no app: {line:?}"
                ))
            }
        })
        .collect()
}

/// The branches `app_id` has in a `remote-ls` listing of `application<TAB>branch` lines.
pub(super) fn branches_of(listing: &str, app_id: &str) -> Vec<String> {
    listing
        .lines()
        .filter_map(|line| {
            let (id, branch) = line.split_once('\t')?;
            (id.trim() == app_id).then(|| branch.trim().to_owned())
        })
        .collect()
}

/// Whether `flatpak` failed because the remote has no such commit or ref, as against failing to
/// ask it. Flatpak 1.18 says `Server returned status 404` for a commit Flathub does not have and
/// `No such ref` for a ref; older ones `Can't find ref`. The status is matched whole: what Flatpak
/// says when Flathub cannot be reached names the commit's URL, whose digits may hold `404`.
pub(super) fn is_missing(why: &str) -> bool {
    why.contains("status 404") || why.contains("No such ref") || why.contains("Can't find ref")
}

/// The value of the `name:` line of a `remote-info` text.
pub(super) fn field<'t>(info: &'t str, name: &str) -> Option<&'t str> {
    info.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        (key.trim() == name).then(|| value.trim())
    })
}

/// The commit and runtime a `remote-info` text names.
pub(super) fn remote_of(info: &str) -> Option<Remote> {
    Some(Remote {
        commit: field(info, "Commit")?.to_owned(),
        runtime: field(info, "Runtime").map(str::to_owned),
    })
}

/// The bytes of a size as Flatpak writes it: `512 bytes`, `22.1 MB`, `1.1 GB`.
pub(super) fn parse_size(text: &str) -> Option<u64> {
    let (number, unit) = text.trim().split_once(' ')?;
    let number: f64 = number.parse().ok()?;
    let scale = match unit {
        "bytes" => 1.0,
        "kB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        _ => return None,
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some((number * scale).round() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    const INFO: &str = "Dolphin Emulator\n\n            ID: org.DolphinEmu.dolphin-emu\n Download Size: 22.1 MB\n       Runtime: org.kde.Platform/x86_64/6.11\n           Sdk: org.kde.Sdk/x86_64/6.11\n\n        Commit: 27b6ccc\n        Parent: d9d4e09\n";

    #[test]
    fn a_remote_info_text_names_its_commit_and_its_runtime() {
        assert_eq!(
            remote_of(INFO),
            Some(Remote {
                commit: "27b6ccc".to_owned(),
                runtime: Some("org.kde.Platform/x86_64/6.11".to_owned()),
            })
        );
        assert_eq!(remote_of("no commit here"), None);
    }

    #[test]
    fn only_a_missing_commit_or_ref_is_missing_and_not_a_url_holding_404() {
        assert!(is_missing("error: Server returned status 404"));
        assert!(is_missing(
            "error: No such ref 'app/org.DolphinEmu.dolphin-emu/x86_64/nosuch' in remote flathub"
        ));
        let pin = format!("ab404{}", "0".repeat(59));
        assert!(!is_missing(&format!(
            "error: While fetching https://dl.flathub.org/repo/objects/{}/{}.commit: Could not resolve hostname",
            &pin[..2],
            &pin[2..]
        )));
    }

    #[test]
    fn sizes_are_read_as_flatpak_writes_them() {
        assert_eq!(parse_size("413.3 MB"), Some(413_300_000));
        assert_eq!(parse_size("1.1 GB"), Some(1_100_000_000));
        assert_eq!(parse_size("512 bytes"), Some(512));
        assert_eq!(parse_size("22,1 MB"), None);
    }

    #[test]
    fn the_branches_of_an_app_are_the_second_column_of_its_lines() {
        let listing = "org.DolphinEmu.dolphin-emu\tstable\norg.DolphinEmu.dolphin-emu\tbeta\norg.kde.dolphin\tstable\n";

        assert_eq!(
            branches_of(listing, "org.DolphinEmu.dolphin-emu"),
            ["stable", "beta"]
        );
    }
}
