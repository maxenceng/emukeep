//! A Flatpak and OSTree that answer what a test says and record what they were asked, so no test
//! reaches Flathub or a real installation.
#![allow(dead_code)]

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use emukeep_core::adapters::Installation;
use emukeep_core::update::{Flatpak, InstalledApp, Lookup, Remote};

/// What a checkout writes into the folder it is given.
pub type Checkout = Box<dyn Fn(&Path)>;

pub struct FakeFlatpak {
    /// What was asked, in order, as `step installation ref`.
    pub calls: RefCell<Vec<String>>,
    /// The branches the remote has.
    pub branches: Vec<String>,
    /// The commit the tip of a branch is, and what the remote says its runtime is.
    pub tip: String,
    pub runtime: Option<String>,
    /// The commits the remote has besides the tip.
    pub older: Vec<String>,
    /// The runtimes that are installed, in any installation.
    pub installed: RefCell<Vec<String>>,
    pub runtime_size: u64,
    /// A step that fails, by name (`pull`, `install_runtime`, `checkout`, `remote_info`,
    /// `branches`), with why.
    pub fails: RefCell<BTreeMap<&'static str, String>>,
    pub checkout_with: Checkout,
    /// Run after a pull, for a test that is interrupted then.
    pub after_pull: Box<dyn Fn()>,
    pub pulled: Cell<bool>,
    /// The apps installed, in both installations; `None` when there is no `flatpak`.
    pub apps: Option<Vec<InstalledApp>>,
}

impl Default for FakeFlatpak {
    fn default() -> Self {
        Self {
            calls: RefCell::new(Vec::new()),
            branches: vec!["stable".to_owned()],
            tip: "27b6cccf96636d01c07580c429945f80b7c74773cd4f724bec75158749ef4b67".to_owned(),
            runtime: Some("org.kde.Platform/x86_64/6.11".to_owned()),
            older: Vec::new(),
            installed: RefCell::new(Vec::new()),
            runtime_size: 413_300_000,
            fails: RefCell::new(BTreeMap::new()),
            checkout_with: Box::new(|to| {
                fs::create_dir_all(to.join("files")).expect("mkdir");
                fs::write(to.join("metadata"), "").expect("write");
            }),
            after_pull: Box::new(|| {}),
            pulled: Cell::new(false),
            apps: None,
        }
    }
}

impl FakeFlatpak {
    pub fn failing(self, step: &'static str, why: &str) -> Self {
        self.fails.borrow_mut().insert(step, why.to_owned());
        self
    }

    /// The calls whose step is `step`.
    pub fn calls_of(&self, step: &str) -> Vec<String> {
        self.calls
            .borrow()
            .iter()
            .filter(|call| call.split(' ').next() == Some(step))
            .cloned()
            .collect()
    }

    fn record(&self, step: &str, installation: Option<Installation>, what: &str) {
        let at = installation.map_or("", |installation| installation.flag());
        self.calls.borrow_mut().push(format!("{step} {at} {what}"));
    }

    fn fail(&self, step: &str) -> Option<String> {
        self.fails.borrow().get(step).cloned()
    }
}

impl Flatpak for FakeFlatpak {
    fn installed_apps(&self, installation: Installation) -> Result<Option<Vec<String>>, String> {
        self.record("installed_apps", Some(installation), "");
        // One installation fails and not the other.
        let step = format!("installed_apps {}", installation.flag());
        if let Some(why) = self.fails.borrow().get(step.as_str()) {
            return Err(why.clone());
        }
        Ok(self.apps.as_ref().map(|apps| {
            apps.iter()
                .filter(|app| app.installation == installation)
                .map(|app| app.app_ref.clone())
                .collect()
        }))
    }

    fn branches(
        &self,
        installation: Installation,
        _: &str,
        app_id: &str,
    ) -> Result<Vec<String>, String> {
        self.record("branches", Some(installation), app_id);
        self.fail("branches").map_or(Ok(self.branches.clone()), Err)
    }

    fn remote_info(
        &self,
        installation: Installation,
        _: &str,
        app_ref: &str,
        commit: Option<&str>,
    ) -> Result<Remote, Lookup> {
        self.record(
            "remote_info",
            Some(installation),
            &format!("{app_ref} {}", commit.unwrap_or("tip")),
        );
        if let Some(why) = self.fail("remote_info") {
            return Err(Lookup::Failed(why));
        }
        match commit {
            Some(commit) if commit != self.tip && !self.older.iter().any(|old| old == commit) => {
                Err(Lookup::Missing(format!("no commit {commit}")))
            }
            _ => Ok(Remote {
                commit: commit.unwrap_or(&self.tip).to_owned(),
                runtime: self.runtime.clone(),
            }),
        }
    }

    fn runtime_download(
        &self,
        installation: Installation,
        _: &str,
        runtime: &str,
    ) -> Result<u64, String> {
        self.record("runtime_download", Some(installation), runtime);
        Ok(self.runtime_size)
    }

    fn has_runtime(&self, runtime: &str) -> Result<bool, String> {
        self.record("has_runtime", None, runtime);
        Ok(self.installed.borrow().iter().any(|have| have == runtime))
    }

    fn pull(&self, installation: Installation, app_ref: &str, commit: &str) -> Result<(), String> {
        self.record("pull", Some(installation), &format!("{app_ref} {commit}"));
        if let Some(why) = self.fail("pull") {
            return Err(why);
        }
        self.pulled.set(true);
        (self.after_pull)();
        Ok(())
    }

    fn deploy(
        &self,
        installation: Installation,
        app_ref: &str,
        commit: &str,
    ) -> Result<(), String> {
        self.record("deploy", Some(installation), &format!("{app_ref} {commit}"));
        match self.fail("deploy") {
            Some(why) => Err(why),
            None => Ok(()),
        }
    }

    fn install_runtime(
        &self,
        installation: Installation,
        remote: &str,
        runtime: &str,
    ) -> Result<(), String> {
        self.record(
            "install_runtime",
            Some(installation),
            &format!("{remote} {runtime}"),
        );
        if let Some(why) = self.fail("install_runtime") {
            return Err(why);
        }
        self.installed.borrow_mut().push(runtime.to_owned());
        Ok(())
    }

    fn checkout(&self, repo: &Path, commit: &str, to: &Path) -> Result<(), String> {
        self.record("checkout", None, &format!("{} {commit}", repo.display()));
        if let Some(why) = self.fail("checkout") {
            return Err(why);
        }
        (self.checkout_with)(to);
        Ok(())
    }
}
