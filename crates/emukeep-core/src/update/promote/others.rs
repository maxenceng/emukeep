use super::followed::{Refusal, followed, refused_as_installed};
use super::steps::{Followed, Promotable};
use crate::adapters::{Adapter, Installation};
use crate::intent::Intent;
use crate::update::flatpak::Flatpak;

const INSTALLATIONS: [Installation; 2] = [Installation::User, Installation::System];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledApp {
    pub installation: Installation,
    pub app_ref: String,
}

impl InstalledApp {
    pub fn line(&self) -> String {
        format!("{} {}", self.installation.name(), self.app_ref)
    }

    fn id(&self) -> Option<&str> {
        self.app_ref.split('/').nth(1)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HandledFlatpaks {
    promoted: Vec<InstalledApp>,
    guarded: Vec<Guarded>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Guarded {
    id: &'static str,
    why: String,
    never_promoted: Vec<InstalledApp>,
}

pub fn handled_flatpaks(
    intent: &Intent,
    adapter: &dyn Fn(&str) -> Option<Box<dyn Adapter>>,
) -> HandledFlatpaks {
    let mut handled = HandledFlatpaks::default();
    for name in intent.targets().keys() {
        let Some(adapter) = adapter(name) else {
            continue;
        };
        let Some(id) = adapter.flatpak_app() else {
            continue;
        };
        let why = match followed(intent, name, Some(adapter.as_ref())) {
            Err(Refusal::NotNow(why)) => why,
            Err(Refusal::Never(why)) => format!(
                "emukeep updates no copy of {name} ({why}): update this one by hand, or uninstall it"
            ),
            Ok(Followed { promotable, .. }) => {
                if let Promotable::Flatpak {
                    installation,
                    app_ref,
                    ..
                } = promotable
                {
                    handled.promoted.push(InstalledApp {
                        installation,
                        app_ref,
                    });
                }
                format!(
                    "the intent names {name} and emukeep follows another copy of it: update this one by hand, or uninstall it"
                )
            }
        };
        handled.guarded.push(Guarded {
            id,
            why,
            never_promoted: never_promoted(name, adapter.as_ref()),
        });
    }
    handled
}

fn never_promoted(name: &str, adapter: &dyn Adapter) -> Vec<InstalledApp> {
    adapter
        .installs()
        .iter()
        .filter_map(|install| {
            let app = InstalledApp {
                installation: install.deployment()?.installation,
                app_ref: install.app_ref()?,
            };
            matches!(
                refused_as_installed(name, adapter, install),
                Err(Refusal::Never(_))
            )
            .then_some(app)
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Withheld {
    pub app: InstalledApp,
    pub why: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OtherFlatpaks {
    pub listed: Vec<InstalledApp>,
    pub withheld: Vec<Withheld>,
}

pub fn other_flatpaks(
    flatpak: &dyn Flatpak,
    handled: &HandledFlatpaks,
) -> Result<OtherFlatpaks, String> {
    let mut others = OtherFlatpaks::default();
    for installation in INSTALLATIONS {
        let Some(refs) = flatpak.installed_apps(installation)? else {
            return Ok(OtherFlatpaks::default());
        };
        for app_ref in refs {
            let app = InstalledApp {
                installation,
                app_ref,
            };
            if handled.promoted.contains(&app) {
                continue;
            }
            match handled.guarded.iter().find(|guarded| {
                app.id() == Some(guarded.id) && !guarded.never_promoted.contains(&app)
            }) {
                Some(guarded) => others.withheld.push(Withheld {
                    why: guarded.why.clone(),
                    app,
                }),
                None => others.listed.push(app),
            }
        }
    }
    Ok(others)
}
