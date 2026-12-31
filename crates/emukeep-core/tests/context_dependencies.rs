//! `intent` reaches the adapters only through the `TargetCatalog` port it declares: no file under
//! `src/intent/` names the `adapters` module. `doctor` reads every context and none reads it. The
//! layout vocabulary names no context, `apply` and the adapters name no `controllers` type, and
//! `controllers` names no `intent` one. `display` names only `intent`, and `apply`, `doctor` and
//! the adapters are handed what it matched as a value, so they name none of its detection. `launch`
//! names no other context at all: the CLI hands it each step's result as a value, and no context
//! names `launch`. `import` names only `intent` and the adapters, and only `doctor` names `import`.
//! The shared files directly under `src/` name no context.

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

/// Every context in `src/` but `except`, so a context added later is covered without listing it.
fn contexts_but(except: &str) -> Vec<String> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let contexts: Vec<String> = fs::read_dir(&src)
        .expect("read src")
        .map(|entry| entry.expect("read a src entry").path())
        .filter(|path| path.is_dir())
        .filter_map(|path| Some(path.file_name()?.to_str()?.to_owned()))
        .filter(|name| name != except)
        .collect();
    assert!(!contexts.is_empty(), "src has contexts");
    contexts
}

#[test]
fn no_context_depends_on_doctor() {
    for context in &contexts_but("doctor") {
        let offenders = naming(context, "doctor");
        assert!(
            offenders.is_empty(),
            "{context} names doctor in {offenders:?}"
        );
    }
}

/// `unsafe` is denied by the workspace lints, and allowed in one module: the SDL3 FFI.
#[test]
fn only_the_sdl3_ffi_is_allowed_unsafe() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    let mut allowing: Vec<String> = Vec::new();
    for file in files {
        let text = fs::read_to_string(&file).expect("read a source file");
        let relative = file
            .strip_prefix(&src)
            .expect("under src")
            .display()
            .to_string();
        let allows = text.contains("allow(unsafe_code)");
        let uses = text.contains("unsafe {")
            || text.contains("unsafe fn")
            || text.contains("unsafe extern");
        let is_ffi = relative == "controllers/sdl3/ffi.rs";
        assert!(
            !uses || is_ffi,
            "{relative} uses `unsafe` outside the SDL3 FFI"
        );
        if allows {
            allowing.push(relative);
        }
    }
    assert_eq!(
        allowing,
        ["controllers/sdl3/mod.rs"],
        "the one `#[allow(unsafe_code)]` is on the FFI module"
    );
}

/// Whether SDL3 loads reaches `doctor` as a value the CLI hands in.
#[test]
fn doctor_does_not_depend_on_controllers() {
    let offenders = naming("doctor", "controllers");
    assert!(
        offenders.is_empty(),
        "doctor names controllers in {offenders:?}"
    );
}

/// `controllers` reads an install's SDL source from the adapters, never the other way round.
#[test]
fn adapters_do_not_depend_on_controllers() {
    let offenders = naming("adapters", "controllers");
    assert!(
        offenders.is_empty(),
        "adapters names controllers in {offenders:?}"
    );
}

/// The layout vocabulary is shared by every context and owned by none: it names none of them.
#[test]
fn the_layout_vocabulary_depends_on_no_context() {
    for context in ["intent", "controllers", "adapters", "apply", "doctor"] {
        let offenders = naming("layout", context);
        assert!(
            offenders.is_empty(),
            "layout names {context} in {offenders:?}"
        );
    }
}

/// The shared modules that are one file under `src/` (`notify`, `systemd`, `civil`, `x11`,
/// `procs` and the JSON helpers) name no context, so every context may use them. The layout
/// vocabulary is shared too, and is the one folder they may name.
#[test]
fn the_shared_files_depend_on_no_context() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let shared: Vec<std::path::PathBuf> = fs::read_dir(&src)
        .expect("read src")
        .map(|entry| entry.expect("read a src entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
        .filter(|path| !path.ends_with("lib.rs"))
        .collect();
    assert!(
        shared.iter().any(|path| path.ends_with("systemd.rs")),
        "the shared files are found"
    );
    for file in shared {
        let text = fs::read_to_string(&file).expect("read a source file");
        for context in contexts_but("layout") {
            assert!(
                !text.contains(&format!("{context}::")),
                "{} names {context}",
                file.display()
            );
        }
    }
}

/// `apply` gets the layouts of the pads through the `Layouts` port the CLI implements.
#[test]
fn apply_does_not_depend_on_controllers() {
    let offenders = naming("apply", "controllers");
    assert!(
        offenders.is_empty(),
        "apply names controllers in {offenders:?}"
    );
}

/// `controllers` is handed the intent's layouts as the shared vocabulary, never the intent itself.
#[test]
fn controllers_do_not_depend_on_intent() {
    let offenders = naming("controllers", "intent");
    assert!(
        offenders.is_empty(),
        "controllers names intent in {offenders:?}"
    );
}

/// `display` reads the machine and matches profiles from the intent alone.
#[test]
fn display_depends_on_intent_only() {
    for module in ["adapters", "apply", "controllers", "doctor"] {
        let offenders = naming("display", module);
        assert!(
            offenders.is_empty(),
            "display names {module} in {offenders:?}"
        );
    }
}

/// The CLI detects the display and hands the matched profile on: no context it reaches names the
/// detection, its sources or the system readers.
#[test]
fn apply_doctor_and_the_adapters_name_no_detection() {
    // `detect` alone is a common word (the adapters detect installs), so it counts as a path.
    const DETECTION: [&str; 4] = ["Detection", "Sources", "SystemX11", "SystemHyprland"];
    for context in ["apply", "doctor", "adapters"] {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join(context);
        let mut files = Vec::new();
        rust_files(&dir, &mut files);
        assert!(!files.is_empty(), "src/{context} has sources");
        for file in files {
            let text = fs::read_to_string(&file).expect("read a source file");
            let named: Vec<&str> = text
                .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .filter(|word| DETECTION.contains(word))
                .collect();
            assert!(
                named.is_empty() && !text.contains("display::detect"),
                "{} names display's detection {named:?}",
                file.display()
            );
        }
    }
}

/// `launch` reads no other context: the composition root answers each of its steps.
#[test]
fn launch_names_no_other_context() {
    for module in contexts_but("launch") {
        let offenders = naming("launch", &module);
        assert!(
            offenders.is_empty(),
            "launch names {module} in {offenders:?}"
        );
    }
}

/// Nothing but the CLI starts an emulator: no other context names `launch`.
#[test]
fn no_context_names_launch() {
    for context in contexts_but("launch") {
        let offenders = naming(&context, "launch");
        assert!(
            offenders.is_empty(),
            "{context} names launch in {offenders:?}"
        );
    }
}

/// `update` reads the intent's channel settings and the adapters' builds, recipes and staging, and
/// nothing else: the verdict of another context reaches it as a value the CLI hands in. The layout
/// vocabulary is shared, and `x11`, `procs`, `notify`, `systemd` and `civil` belong to no context.
#[test]
fn update_depends_on_intent_and_adapters_only() {
    for module in contexts_but("update") {
        if matches!(module.as_str(), "intent" | "adapters" | "layout") {
            continue;
        }
        let offenders = naming("update", &module);
        assert!(
            offenders.is_empty(),
            "update names {module} in {offenders:?}"
        );
    }
}

/// Only `doctor` reads `update` (what its machine offers), and the CLI composes the rest.
#[test]
fn no_context_but_doctor_names_update() {
    for context in contexts_but("update") {
        if context == "doctor" {
            continue;
        }
        let offenders = naming(&context, "update");
        assert!(
            offenders.is_empty(),
            "{context} names update in {offenders:?}"
        );
    }
}

/// `import` (`merge-discs`) reads the intent and the adapters only; the CLI hands it what runs.
#[test]
fn import_depends_on_intent_and_adapters_only() {
    for module in contexts_but("import") {
        if matches!(module.as_str(), "intent" | "adapters") {
            continue;
        }
        let offenders = naming("import", &module);
        assert!(
            offenders.is_empty(),
            "import names {module} in {offenders:?}"
        );
    }
}

/// Only `doctor` reads `import` (each ES-DE system's verdict), and the CLI composes the rest.
#[test]
fn no_context_but_doctor_names_import() {
    for context in contexts_but("import") {
        if context == "doctor" {
            continue;
        }
        let offenders = naming(&context, "import");
        assert!(
            offenders.is_empty(),
            "{context} names import in {offenders:?}"
        );
    }
}
