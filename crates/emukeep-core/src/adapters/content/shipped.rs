use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use crate::adapters::zip::Zip;
use crate::adapters::{AppImageRuntime, appimage};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::adapters) enum Resource {
    File(PathBuf),
    InImage {
        image: PathBuf,
        member: &'static str,
    },
}

#[derive(Debug, Clone)]
pub(in crate::adapters) struct Unreadable {
    pub path: PathBuf,
    pub message: String,
}

pub(in crate::adapters) type Shipped = Result<Arc<Zip>, Unreadable>;

type ShippedBytes = Result<Arc<Vec<u8>>, Unreadable>;

#[derive(Debug, Clone)]
pub(in crate::adapters) struct Resources {
    runtime: Arc<dyn AppImageRuntime>,
    zips: Arc<Mutex<BTreeMap<Resource, Shipped>>>,
    bytes: Arc<Mutex<BTreeMap<Resource, ShippedBytes>>>,
}

impl Resources {
    pub fn new(runtime: Arc<dyn AppImageRuntime>) -> Self {
        Self {
            runtime,
            zips: Arc::default(),
            bytes: Arc::default(),
        }
    }

    pub fn zip(&self, resource: &Resource) -> Shipped {
        cached(&self.zips, resource, || {
            self.read(resource)
                .and_then(Zip::open)
                .map(Arc::new)
                .map_err(|err| unreadable(resource, &err))
        })
    }

    pub fn bytes(&self, resource: &Resource) -> ShippedBytes {
        cached(&self.bytes, resource, || {
            self.read(resource)
                .map(Arc::new)
                .map_err(|err| unreadable(resource, &err))
        })
    }

    fn read(&self, resource: &Resource) -> io::Result<Vec<u8>> {
        match resource {
            Resource::File(path) => fs::read(path),
            Resource::InImage { image, member } => {
                let extracted = appimage::extract(self.runtime.as_ref(), image, member)?;
                fs::read(extracted.root().join(member))
                    .map_err(|err| io::Error::new(err.kind(), format!("{member}: {err}")))
            }
        }
    }
}

fn unreadable(resource: &Resource, err: &io::Error) -> Unreadable {
    let path = match resource {
        Resource::File(path) => path.clone(),
        Resource::InImage { image, .. } => image.clone(),
    };
    Unreadable {
        path,
        message: err.to_string(),
    }
}

fn cached<T: Clone>(
    cache: &Mutex<BTreeMap<Resource, T>>,
    resource: &Resource,
    read: impl FnOnce() -> T,
) -> T {
    let mut cache = cache.lock().unwrap_or_else(PoisonError::into_inner);
    cache.entry(resource.clone()).or_insert_with(read).clone()
}

pub(in crate::adapters) fn entry_text(
    zip: &Zip,
    archive: &str,
    entry: &str,
) -> Result<Option<String>, Unreadable> {
    let bytes = zip.read(entry).map_err(|err| Unreadable {
        path: PathBuf::from(format!("{archive}/{entry}")),
        message: err.to_string(),
    })?;
    Ok(bytes.map(|bytes| String::from_utf8_lossy(&bytes).into_owned()))
}
