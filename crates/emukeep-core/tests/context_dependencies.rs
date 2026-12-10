//! `intent` reaches the adapters only through the `TargetCatalog` port it declares: no file under
//! `src/intent/` names the `adapters` module. `doctor` reads every context and none reads it.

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

/// The files under `src/<context>` that name `module::`.
fn naming(context: &str, module: &str) -> Vec<std::path::PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join(context);
    let mut files = Vec::new();
    rust_files(&dir, &mut files);
    assert!(!files.is_empty(), "src/{context} has sources");
    let needle = format!("{module}::");
    files
        .into_iter()
        .filter(|file| {
            fs::read_to_string(file)
                .expect("read a source file")
                .contains(&needle)
        })
        .collect()
}

#[test]
fn intent_does_not_depend_on_adapters() {
    let offenders = naming("intent", "adapters");
    assert!(
        offenders.is_empty(),
        "intent names adapters in {offenders:?}"
    );
}

#[test]
fn no_context_depends_on_doctor() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let contexts: Vec<String> = fs::read_dir(&src)
        .expect("read src")
        .map(|entry| entry.expect("read a src entry").path())
        .filter(|path| path.is_dir())
        .filter_map(|path| Some(path.file_name()?.to_str()?.to_owned()))
        .filter(|name| name != "doctor")
        .collect();
    assert!(!contexts.is_empty(), "src has contexts");
    for context in &contexts {
        let offenders = naming(context, "doctor");
        assert!(
            offenders.is_empty(),
            "{context} names doctor in {offenders:?}"
        );
    }
}
