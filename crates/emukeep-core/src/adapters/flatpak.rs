use std::fs;
use std::path::{Path, PathBuf};

use super::build::application;
use super::host::Host;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installation {
    User,
    System,
}

impl Installation {
    pub fn flag(self) -> &'static str {
        match self {
            Self::User => "--user",
            Self::System => "--system",
        }
    }

    pub fn name(self) -> &'static str {
        self.flag().trim_start_matches('-')
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deployed {
    pub arch: String,
    pub branch: String,
    pub commit: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deployment {
    pub installation: Installation,
    pub root: PathBuf,
    pub deployed: Option<Deployed>,
    pub runtime: Option<String>,
    pub origin: Option<String>,
}

impl Deployment {
    pub fn repo(&self) -> PathBuf {
        self.root.join("repo")
    }

    fn read(installation: Installation, root: &Path, app_id: &str, active: &Path) -> Self {
        let runtime = fs::read_to_string(active.join("metadata"))
            .ok()
            .and_then(|metadata| application(&metadata, "runtime"));
        Self {
            installation,
            root: root.to_owned(),
            deployed: deployed(root, app_id, active),
            runtime,
            origin: origin(&active.join("deploy")),
        }
    }
}

fn origin(deploy: &Path) -> Option<String> {
    let bytes = fs::read(deploy).ok()?;
    let end = bytes.iter().position(|byte| *byte == 0)?;
    let name = std::str::from_utf8(&bytes[..end]).ok()?;
    (!name.is_empty()).then(|| name.to_owned())
}

fn deployed(root: &Path, app_id: &str, active: &Path) -> Option<Deployed> {
    let real = fs::canonicalize(active).ok()?;
    let under = real.strip_prefix(fs::canonicalize(root).ok()?).ok()?;
    let parts: Vec<&str> = under.iter().filter_map(|part| part.to_str()).collect();
    match parts.as_slice() {
        ["app", id, arch, branch, commit] if *id == app_id => Some(Deployed {
            arch: (*arch).to_owned(),
            branch: (*branch).to_owned(),
            commit: (*commit).to_owned(),
        }),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Active {
    pub path: PathBuf,
    pub deployment: Deployment,
}

pub(super) fn active_deployments(host: &Host, app_id: &str) -> Vec<Active> {
    roots(host)
        .into_iter()
        .filter_map(|(installation, root)| {
            let path = root.join("app").join(app_id).join("current/active");
            path.is_dir().then(|| Active {
                deployment: Deployment::read(installation, &root, app_id, &path),
                path,
            })
        })
        .collect()
}

fn roots(host: &Host) -> Vec<(Installation, PathBuf)> {
    let data = host
        .absolute_env("XDG_DATA_HOME")
        .unwrap_or_else(|| host.home.join(".local/share"));
    let mut roots = vec![(Installation::User, data.join("flatpak"))];
    roots.extend(
        host.flatpak_system
            .clone()
            .map(|root| (Installation::System, root)),
    );
    roots
}
