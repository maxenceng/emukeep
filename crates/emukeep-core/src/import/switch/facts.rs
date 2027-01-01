use std::path::PathBuf;

use crate::adapters::{AdapterError, AdapterRegistry, EdenAdapter, EsDeAdapter};

pub const SYSTEM: &str = "switch";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdenFacts {
    pub content_folder: Option<PathBuf>,
    pub keys: PathBuf,
    pub version: Option<String>,
    pub reads_compressed: bool,
    pub reads_compressed_from: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub roms: Result<PathBuf, String>,
    pub extensions: Vec<String>,
    pub eden: Result<EdenFacts, String>,
}

impl Facts {
    pub fn es_de_lists(&self, extension: &str) -> bool {
        self.extensions.contains(&extension.to_lowercase())
    }
}

pub fn facts(registry: &AdapterRegistry) -> Facts {
    facts_of(Some(&registry.esde()), Some(&registry.eden()))
}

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
    let eden = match content.and_then(|content| Ok((content, crate::adapters::version::eden()?))) {
        Ok((content, tables)) => Ok(EdenFacts {
            content_folder: content.content_folders.into_iter().next(),
            keys: content.keys,
            version: content
                .version
                .map(|version| tables.scheme().format(&version)),
            reads_compressed: content.reads_compressed,
            reads_compressed_from: tables
                .reads_compressed_from()
                .map(|from| tables.scheme().format(from)),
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
