//! `intent` reaches the adapters only through the `TargetCatalog` port it declares: no file under
//! `src/intent/` names the `adapters` module.

use std::fs;
use std::path::Path;

fn rust_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(dir).expect("read a source dir") {
        let path = entry.expect("read a source dir entry").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn intent_does_not_depend_on_adapters() {
    let intent = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/intent");
    let mut files = Vec::new();
    rust_files(&intent, &mut files);
    assert!(!files.is_empty(), "src/intent has sources");
    let offenders: Vec<_> = files
        .iter()
        .filter(|file| {
            fs::read_to_string(file)
                .expect("read a source file")
                .contains("adapters::")
        })
        .collect();
    assert!(
        offenders.is_empty(),
        "intent names adapters in {offenders:?}"
    );
}
