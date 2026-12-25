//! What a name in a watch folder says: a download that is not finished, and the volumes of an
//! archive.

/// Suffixes a downloader gives a file until it is whole.
pub(super) const PARTIAL: [&str; 7] = [
    ".part",
    ".crdownload",
    ".tmp",
    ".download",
    ".!qb",
    ".aria2",
    ".opdownload",
];

/// Whether `name` is a download that is not finished.
pub(super) fn is_partial(name: &str) -> bool {
    let lower = name.to_lowercase();
    PARTIAL.iter().any(|suffix| lower.ends_with(suffix))
}

/// The digits that end `text` after `prefix_end`, as a number, when `text[prefix_end..]` is all
/// digits and at least `least` of them.
fn number(text: &str, least: usize) -> Option<u64> {
    (text.len() >= least && !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

/// What an archive name is cut into: the name of the set it belongs to, and which volume it is.
/// `number` is 1 for the first volume.
struct Volume {
    base: String,
    number: u64,
    /// Which kind of set it is: only volumes of the same kind belong together, so `Game.rar` does
    /// not claim `Game.zip.002`.
    kind: Kind,
}

/// The kinds of volume sets, told apart by their names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `.rar`, `.partN.rar`, `.rNN`.
    Rar,
    /// `.zip` and the old split volumes `.zNN` that follow it.
    Zip,
    /// `.7z`, which has no later volumes.
    SevenZip,
    /// `.7z.NNN`.
    SevenZipVolumes,
    /// `.zip.NNN`.
    ZipVolumes,
    /// A bare `.NNN`.
    Numbered,
}

/// Cuts `name` into the set it belongs to and its volume, `None` when it is no archive file.
fn volume_of(name: &str) -> Option<Volume> {
    let lower = name.to_lowercase();
    // `.partN.rar`, then plain `.rar`, then the `.7z`, `.zip` and bare numbered volumes.
    if let Some(stem) = lower.strip_suffix(".rar") {
        if let Some((base, digits)) = stem.rsplit_once(".part")
            && let Some(n) = number(digits, 1)
        {
            return Some(Volume {
                base: base.to_owned(),
                number: n,
                kind: Kind::Rar,
            });
        }
        return Some(Volume {
            base: stem.to_owned(),
            number: 1,
            kind: Kind::Rar,
        });
    }
    for (single, kind) in [(".7z", Kind::SevenZip), (".zip", Kind::Zip)] {
        if let Some(stem) = lower.strip_suffix(single) {
            return Some(Volume {
                base: stem.to_owned(),
                number: 1,
                kind,
            });
        }
    }
    let (stem, extension) = lower.rsplit_once('.')?;
    // `.r00` and `.z01`: the old RAR and split zip volumes, which follow `.rar` and `.zip`.
    let old_style = extension
        .strip_prefix('r')
        .map(|digits| (digits, Kind::Rar))
        .or_else(|| {
            extension
                .strip_prefix('z')
                .map(|digits| (digits, Kind::Zip))
        });
    if let Some((digits, kind)) = old_style
        && digits.len() == 2
        && let Some(n) = number(digits, 2)
    {
        return Some(Volume {
            base: stem.to_owned(),
            number: n + 2,
            kind,
        });
    }
    // `.001`, `.002`: volumes of a split archive, whose name may keep `.7z` or `.zip` before them.
    let n = number(extension, 3)?;
    let (base, kind) = if let Some(base) = stem.strip_suffix(".7z") {
        (base, Kind::SevenZipVolumes)
    } else if let Some(base) = stem.strip_suffix(".zip") {
        (base, Kind::ZipVolumes)
    } else {
        (stem, Kind::Numbered)
    };
    Some(Volume {
        base: base.to_owned(),
        number: n,
        kind,
    })
}

/// The name of the set when `name` is the first volume of an archive, or a whole one:
/// `Game.zip`, `Game.7z`, `Game.rar`, `Game.part1.rar`, `Game.7z.001`, `Game.zip.001`, `Game.001`.
pub(super) fn archive_base(name: &str) -> Option<String> {
    volume_of(name)
        .filter(|volume| volume.number == 1)
        .map(|volume| volume.base)
}

/// Whether `name` is a volume after the first, which is never opened on its own: `Game.part2.rar`,
/// `Game.r00`, `Game.z01`, `Game.002`, `Game.7z.002`.
pub(super) fn is_later_volume(name: &str) -> bool {
    volume_of(name).is_some_and(|volume| volume.number > 1)
}

/// The names among `names` that are later volumes of the set the first volume `first` belongs to,
/// of the same kind. A volume still being downloaded (`Game.7z.002.crdownload`) is one of them, so
/// the set waits for it.
pub(super) fn later_volumes_of<'a>(
    first: &str,
    names: impl IntoIterator<Item = &'a str>,
) -> Vec<String> {
    let Some(set) = volume_of(first).filter(|volume| volume.number == 1) else {
        return Vec::new();
    };
    names
        .into_iter()
        .filter(|name| {
            volume_of(without_partial(name))
                .is_some_and(|v| v.number > 1 && v.base == set.base && v.kind == set.kind)
        })
        .map(str::to_owned)
        .collect()
}

/// `name` without the suffix a downloader gives a file until it is whole.
fn without_partial(name: &str) -> &str {
    let lower = name.to_lowercase();
    PARTIAL
        .iter()
        .find(|suffix| lower.ends_with(*suffix))
        .and_then(|suffix| name.get(..name.len() - suffix.len()))
        .unwrap_or(name)
}

/// The name a download goes by, from the name of its file or folder: the extension and the volume
/// suffix off, underscores as spaces, and nothing a file name cannot hold.
pub(super) fn clean_title(name: &str, folder: bool) -> String {
    let mut title = name;
    if !folder && let Some((stem, _)) = name.rsplit_once('.') {
        title = stem;
    }
    let lower = title.to_lowercase();
    for suffix in [".7z", ".zip", ".rar"] {
        if lower.ends_with(suffix) {
            title = &title[..title.len() - suffix.len()];
        }
    }
    if let Some((stem, digits)) = title.rsplit_once(".part")
        && number(digits, 1) == Some(1)
    {
        title = stem;
    }
    safe_name(&title.replace('_', " "))
}

/// `text` as a file name: marks and characters a file name cannot hold gone, spaces collapsed.
pub(in crate::import) fn safe_name(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .filter(|c| !matches!(c, '\u{2122}' | '\u{ae}' | '\u{a9}'))
        .map(|c| {
            if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect();
    let words = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = words.trim_matches([' ', '.']);
    if trimmed.is_empty() {
        "Unknown".to_owned()
    } else {
        trimmed.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_is_the_name_without_its_extension_volume_or_marks() {
        assert_eq!(clean_title("Game_One [0100].nsp", false), "Game One [0100]");
        assert_eq!(clean_title("Game.part1.rar", false), "Game");
        assert_eq!(clean_title("Game.7z.001", false), "Game");
        assert_eq!(clean_title("Game.zip", false), "Game");
        assert_eq!(
            clean_title("Super Game\u{2122}: Deluxe?", true),
            "Super Game Deluxe"
        );
        assert_eq!(clean_title("Game v1.2", true), "Game v1.2");
        assert_eq!(clean_title("???", true), "Unknown");
    }

    #[test]
    fn a_download_in_progress_is_known_by_its_suffix_in_any_case() {
        for name in [
            "a.nsp.part",
            "a.nsp.CRDOWNLOAD",
            "a.tmp",
            "a.download",
            "a.!qB",
            "a.aria2",
            "a.opdownload",
        ] {
            assert!(is_partial(name), "{name}");
        }
        for name in ["a.nsp", "party.zip", "a.part1.rar", "tmp"] {
            assert!(!is_partial(name), "{name}");
        }
    }

    #[test]
    fn the_first_volume_names_its_set() {
        for (name, base) in [
            ("Game.zip", "game"),
            ("Game.7z", "game"),
            ("Game.RAR", "game"),
            ("Game.part1.rar", "game"),
            ("Game.part01.rar", "game"),
            ("Game.7z.001", "game"),
            ("Game.zip.001", "game"),
            ("Game.001", "game"),
        ] {
            assert_eq!(archive_base(name).as_deref(), Some(base), "{name}");
        }
    }

    #[test]
    fn a_later_volume_or_a_file_that_is_no_archive_is_not_a_first_volume() {
        for name in [
            "Game.part2.rar",
            "Game.part10.rar",
            "Game.r00",
            "Game.z01",
            "Game.002",
            "Game.7z.003",
            "Game.nsp",
            "Game v1.20",
            "Game.12",
            "notes.txt",
        ] {
            assert_eq!(archive_base(name), None, "{name}");
        }
    }

    #[test]
    fn a_later_volume_is_known_by_its_suffix() {
        for name in [
            "Game.part2.rar",
            "Game.part02.rar",
            "Game.part11.rar",
            "Game.r00",
            "Game.R01",
            "Game.z01",
            "Game.002",
            "Game.010",
            "Game.7z.002",
            "Game.zip.002",
        ] {
            assert!(is_later_volume(name), "{name}");
        }
        for name in [
            "Game.part1.rar",
            "Game.rar",
            "Game.001",
            "Game v1.20",
            "Game.12",
            "Game.r1",
            "Game.nsp",
        ] {
            assert!(!is_later_volume(name), "{name}");
        }
    }

    #[test]
    fn the_later_volumes_of_a_set_are_the_siblings_of_its_name_only() {
        let names = [
            "Game.part1.rar",
            "Game.part2.rar",
            "Game.part3.rar",
            "Other.part2.rar",
            "Game.nsp",
        ];
        assert_eq!(
            later_volumes_of("Game.part1.rar", names),
            ["Game.part2.rar", "Game.part3.rar"]
        );
        let names = ["Game.rar", "GAME.R00", "Game.r01", "Game 2.r00"];
        assert_eq!(
            later_volumes_of("Game.rar", names),
            ["GAME.R00", "Game.r01"]
        );
        let names = ["Game.7z.001", "Game.7z.002", "Game.002"];
        assert_eq!(later_volumes_of("Game.7z.001", names), ["Game.7z.002"]);
        assert_eq!(
            later_volumes_of("Game.nsp", ["Game.002"]),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_set_claims_only_volumes_of_its_own_kind() {
        let names = [
            "Game.rar",
            "Game.r00",
            "Game.zip.001",
            "Game.zip.002",
            "Game.z01",
        ];
        assert_eq!(later_volumes_of("Game.rar", names), ["Game.r00"]);
        assert_eq!(later_volumes_of("Game.zip.001", names), ["Game.zip.002"]);
        assert_eq!(later_volumes_of("Game.zip", names), ["Game.z01"]);
        assert!(later_volumes_of("Game.7z", ["Game.7z.002"]).is_empty());
        let names = ["Game.7z.002", "Game.002", "Game.zip.002"];
        assert_eq!(later_volumes_of("Game.7z.001", names), ["Game.7z.002"]);
        assert_eq!(later_volumes_of("Game.001", names), ["Game.002"]);
    }

    #[test]
    fn a_later_volume_still_being_downloaded_belongs_to_its_set() {
        let names = [
            "Game.7z.001",
            "Game.7z.002.crdownload",
            "Game.part2.rar.part",
        ];
        assert_eq!(
            later_volumes_of("Game.7z.001", names),
            ["Game.7z.002.crdownload"]
        );
        assert_eq!(
            later_volumes_of("Game.part1.rar", names),
            ["Game.part2.rar.part"]
        );
    }
}
