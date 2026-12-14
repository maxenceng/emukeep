//! Qt-INI files, where a value counts only once its `key\default` line says false: `apply` writes
//! it through the codec.

mod support;

use emukeep_core::adapters::AdapterRegistry;
use emukeep_core::adapters::OpenFile;
use emukeep_core::adapters::codec::{self, Format};
use emukeep_core::apply::Status;
use support::apply::{Flags, run_admitted};
use support::doctor::Fixture;
use support::hooks::Hooking;

const CONFIG: &str = ".config/qt/qt-config.ini";

#[test]
fn a_value_set_in_a_qt_ini_file_gets_its_default_line_set_to_false() {
    let fixture = Fixture::new();
    let path = fixture.home.path().join(CONFIG);
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("create dirs");
    std::fs::write(
        &path,
        "[Renderer]\nanti_aliasing=0\nanti_aliasing\\default=true\nother=1\nother\\default=true\n",
    )
    .expect("write the config");
    fixture.intent_file(
        "emulators/qt.toml",
        "[paths]\n\"qt-config.ini\" = { path = \"~/.config/qt/qt-config.ini\", format = \"ini\" }\n\
         [\"qt-config.ini\".Renderer]\nanti_aliasing = 2\n",
    );
    // The generic adapter has no Qt format: open the file with the Qt codec, as an adapter of a
    // Qt emulator does.
    let source = Hooking::new(AdapterRegistry::new(fixture.home.path()), |file, open| {
        let codec = codec::open(Format::QtIni, file, &open.original).expect("a Qt file");
        OpenFile { codec, ..open }
    });

    let report = run_admitted(&fixture, &source, Flags::default());

    assert_eq!(report.targets[0].status, Status::Written, "{report:?}");
    assert_eq!(
        fixture.home.read(CONFIG),
        "[Renderer]\nanti_aliasing=2\nanti_aliasing\\default=false\nother=1\nother\\default=true\n"
    );
}
