//! What the importer and `doctor` ask the adapters about the machine before anything is placed:
//! ES-DE's ROM folder and extensions for the `switch` system, and Eden's content folder, keys and
//! abilities.

use std::path::PathBuf;

use crate::adapters::{AdapterError, AdapterRegistry, EdenAdapter, EsDeAdapter};

/// The system ES-DE keeps Switch games under, and the watch folder system they import from.
pub const SYSTEM: &str = "switch";

/// Eden's side of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdenFacts {
    /// The first external content folder, where updates and DLC go; `None` when Eden lists none.
    pub content_folder: Option<PathBuf>,
    /// The folder of Eden's keys, which `nsz` is told to read.
    pub keys: PathBuf,
    /// The installed Eden's version as written, when it can be read.
    pub version: Option<String>,
    /// Whether the installed Eden reads `.nsz` and `.xcz` as they are, when block-compressed.
    pub reads_compressed: bool,
    /// The first Eden version that reads them, as written, when the version tables know one.
    pub reads_compressed_from: Option<String>,
}

/// What the machine says about where Switch files go. Each part is the reason it is missing when it
/// is: a part that is missing fails only the files that need it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    /// ES-DE's folder of the `switch` system, where base games go.
    pub roms: Result<PathBuf, String>,
    /// The extensions ES-DE's `switch` system lists, lowercase with their dots; none without ES-DE.
    pub extensions: Vec<String>,
    pub eden: Result<EdenFacts, String>,
}

impl Facts {
    /// Whether ES-DE's `switch` system lists `extension` (with its dot, any case).
    pub fn es_de_lists(&self, extension: &str) -> bool {
        self.extensions.contains(&extension.to_lowercase())
    }
}

/// Asks the adapters of `registry`. Nothing is written.
pub fn facts(registry: &AdapterRegistry) -> Facts {
    facts_of(Some(&registry.esde()), Some(&registry.eden()))
}

/// Asks these adapters, none meaning the machine has no way to tell.
pub fn facts_of(esde: Option<&EsDeAdapter>, eden: Option<&EdenAdapter>) -> Facts {
    let library = esde.map_or_else(
        || {
            Err(AdapterError::NoInstall {
                target: "esde".to_owned(),
            })
        },
        EsDeAdapter::library,
    );
    let (roms, extensions) = match library {
        Ok(library) => match library.systems.iter().find(|system| system.name == SYSTEM) {
            Some(system) => (Ok(library.folder_of(system)), system.extensions.clone()),
            None => (Err("ES-DE has no `switch` system".to_owned()), Vec::new()),
        },
        Err(AdapterError::NoInstall { .. }) => (
            Err("ES-DE was not found: it has no folder in the home".to_owned()),
            Vec::new(),
        ),
        Err(err) => (
            Err(format!("ES-DE's settings cannot be read: {err}")),
            Vec::new(),
        ),
    };
    let content = eden.map_or_else(
        || {
            Err(AdapterError::NoInstall {
                target: "eden".to_owned(),
            })
        },
        EdenAdapter::switch_content,
    );
    let eden = match content {
        Ok(content) => Ok(EdenFacts {
            content_folder: content.content_folders.into_iter().next(),
            keys: content.keys,
            version: content
                .version
                .map(|version| crate::adapters::version::eden().scheme().format(&version)),
            reads_compressed: content.reads_compressed,
            reads_compressed_from: {
                let tables = crate::adapters::version::eden();
                tables
                    .reads_compressed_from()
                    .map(|from| tables.scheme().format(from))
            },
        }),
        Err(AdapterError::NoInstall { .. }) => Err("Eden was not found".to_owned()),
        Err(err) => Err(format!("Eden's settings cannot be read: {err}")),
    };
    Facts {
        roms,
        extensions,
        eden,
    }
}
