//! The track files a `.cue` or `.gdi` sheet names, which move with the sheet.

/// Whether `file` is a sheet: a `.cue` or a `.gdi`, in any case.
pub fn is_sheet(file: &str) -> bool {
    matches!(extension(file).as_str(), "cue" | "gdi")
}

fn extension(file: &str) -> String {
    std::path::Path::new(file)
        .extension()
        .map(|ext| ext.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// The track files the sheet `file` names, in the order named and once each. A track that is not
/// a file of the sheet's own folder (a path) is refused, as moving it would leave the folder.
pub fn tracks(file: &str, text: &str) -> Result<Vec<String>, String> {
    let named: Vec<String> = match extension(file).as_str() {
        "gdi" => text
            .lines()
            .skip(1)
            .filter_map(|line| words(line).into_iter().nth(4))
            .collect(),
        _ => text
            .lines()
            .filter_map(|line| {
                let line = line.trim_start_matches('\u{feff}').trim();
                line.get(..4)
                    .filter(|word| word.eq_ignore_ascii_case("file"))?;
                words(&line[4..]).into_iter().next()
            })
            .collect(),
    };
    let mut found: Vec<String> = Vec::new();
    for track in named {
        if track.contains('/') || track.contains('\\') || track == ".." || track.is_empty() {
            return Err(format!(
                "`{file}` names `{track}`, which is not a file beside it"
            ));
        }
        if !found.contains(&track) {
            found.push(track);
        }
    }
    Ok(found)
}

/// The words of `line`, a quoted one being a word whole.
fn words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut rest = line.trim_start();
    while !rest.is_empty() {
        if let Some(quoted) = rest.strip_prefix('"') {
            let end = quoted.find('"').unwrap_or(quoted.len());
            words.push(quoted[..end].to_owned());
            rest = quoted.get(end + 1..).unwrap_or("");
        } else {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            words.push(rest[..end].to_owned());
            rest = &rest[end..];
        }
        rest = rest.trim_start();
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cue_names_its_tracks_quoted_or_not_once_each() {
        let cue = "\u{feff}FILE \"Game (Disc 1) (Track 1).bin\" BINARY\r\n  TRACK 01 MODE2/2352\r\n    INDEX 01 00:00:00\r\nfile Game2.bin BINARY\r\nFILE \"Game2.bin\" BINARY\r\n";

        assert_eq!(
            tracks("Game (Disc 1).cue", cue).unwrap(),
            ["Game (Disc 1) (Track 1).bin", "Game2.bin"]
        );
    }

    #[test]
    fn a_gdi_names_the_file_in_the_fifth_column_after_the_track_count() {
        let gdi = "3\n1 0 4 2352 track01.bin 0\n2 450 0 2352 \"track 02.raw\" 0\n3 45000 4 2352 track03.bin 0\n";

        assert_eq!(
            tracks("Game.gdi", gdi).unwrap(),
            ["track01.bin", "track 02.raw", "track03.bin"]
        );
    }

    #[test]
    fn a_track_in_another_folder_is_refused() {
        for text in ["FILE \"../x.bin\" BINARY\n", "FILE \"sub/x.bin\" BINARY\n"] {
            let err = tracks("G.cue", text).unwrap_err();
            assert!(err.contains("not a file beside it"), "{err}");
        }
    }

    #[test]
    fn a_sheet_is_a_cue_or_a_gdi_in_any_case() {
        assert!(is_sheet("a.CUE"));
        assert!(is_sheet("a.gdi"));
        assert!(!is_sheet("a.chd"));
        assert!(!is_sheet("cue"));
    }
}
