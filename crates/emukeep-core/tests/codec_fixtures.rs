//! Every codec fixture renders byte-identical when nothing is edited.

mod support;

use emukeep_core::adapters::codec::{Format, open};

#[test]
fn there_is_a_fixture_for_every_format() {
    let fixtures = support::codec_fixtures();
    for format in [
        Format::QtIni,
        Format::Ini,
        Format::RetroArchCfg,
        Format::Xml,
        Format::Json,
        Format::Yaml,
        Format::Toml,
        Format::Shell,
    ] {
        let from_each_source = ["emudeck", "machine", "quirks"].map(|source| {
            fixtures
                .iter()
                .filter(|(path, f)| *f == format && support::label(path).starts_with(source))
                .count()
        });
        // EmuDeck ships no Qt-INI with a home path in it and the author's machine has no Ryubing
        // config, so only the sources that have one are required to. EmuDeck's own settings
        // are written by its app on the machine, not shipped, so a shell file is not from it.
        let required = match format {
            Format::Json => &from_each_source[..1],
            Format::Shell => &from_each_source[1..],
            // Not in the list above: a game's file is Qt-INI, which the fixtures of `QtIni` cover.
            Format::QtIniGame => &[],
            Format::QtIni
            | Format::Xml
            | Format::Ini
            | Format::RetroArchCfg
            | Format::Yaml
            | Format::Toml => &from_each_source[..],
        };
        assert!(
            required.iter().all(|&n| n > 0),
            "{format:?} lacks a fixture from one of emudeck, machine, quirks: {from_each_source:?}"
        );
    }
}

#[test]
fn every_fixture_renders_untouched() {
    let fixtures = support::codec_fixtures();
    assert!(
        fixtures.len() > 50,
        "found only {} fixtures",
        fixtures.len()
    );
    for (path, format) in fixtures {
        let text = support::read(&path);
        let label = support::label(&path);
        let codec = open(format, &label, &text).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            codec.render() == text,
            "{label} changed when nothing was edited"
        );
    }
}

#[test]
fn every_emudeck_fixture_names_its_source() {
    let root = support::fixtures().join("codec/emudeck");
    for (path, _) in support::codec_fixtures() {
        let Ok(rest) = path.strip_prefix(&root) else {
            continue;
        };
        let dir = path.parent().unwrap();
        let source = std::fs::read_to_string(dir.join("SOURCE"))
            .unwrap_or_else(|_| panic!("{} has no SOURCE next to it", rest.display()));
        let file = path.file_name().unwrap().to_str().unwrap();
        assert!(
            source.contains("https://github.com/dragoonDorise/EmuDeck"),
            "{}",
            dir.display()
        );
        assert!(
            source.contains("d181675eb9ab43b270daf8b459d178b829258c5c"),
            "{}",
            dir.display()
        );
        assert!(
            source.contains(&format!("{file} -> configs/")),
            "SOURCE does not list {file}"
        );
    }
}
