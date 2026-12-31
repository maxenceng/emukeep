//! The installed Flatpak apps `update` leaves to something else: every app of the user and the
//! system installation but those of an emulator the intent names and emukeep can test. Of such an
//! emulator, the copy [`followed`] promotes is emukeep's, and any other copy is withheld with the
//! reason, as nothing else may put an untested build of it in place. Whether the last run
//! promoted one does not count, or a build it held back would be updated from outside.

use super::followed::{Refusal, followed, refused_as_installed};
use super::steps::{Followed, Promotable};
use crate::adapters::{Adapter, Installation};
use crate::intent::Intent;
use crate::update::flatpak::Flatpak;

/// The installations looked in, in the order their apps are listed.
const INSTALLATIONS: [Installation; 2] = [Installation::User, Installation::System];

/// One ref of one installation. The same app may be in both, or on two branches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledApp {
    pub installation: Installation,
    /// `app/<id>/<arch>/<branch>`.
    pub app_ref: String,
}

impl InstalledApp {
    /// The installation and the ref, as `flatpak update --user` or `--system` takes them.
    pub fn line(&self) -> String {
        let installation = match self.installation {
            Installation::User => "user",
            Installation::System => "system",
        };
        format!("{installation} {}", self.app_ref)
    }

    fn id(&self) -> Option<&str> {
        self.app_ref.split('/').nth(1)
    }
}

/// What of the installed apps is not for something else to update, as the intent and the installs
/// say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HandledFlatpaks {
    /// The refs emukeep promotes.
    promoted: Vec<InstalledApp>,
    /// The apps of the named emulators emukeep can test.
    guarded: Vec<Guarded>,
}

/// An app no ref of which is listed, but those emukeep cannot test.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Guarded {
    id: &'static str,
    /// Why a ref emukeep does not promote is withheld.
    why: String,
    /// Refs installed in a way `update` always refuses, so nothing is lost by listing them.
    untestable: Vec<InstalledApp>,
}

/// Reads, for every target of the intent, what [`followed`] says of it.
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
            followed => {
                if let Ok(Followed {
                    promotable:
                        Promotable::Flatpak {
                            installation,
                            app_ref,
                            ..
                        },
                    ..
                }) = followed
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
            untestable: untestable(name, adapter.as_ref()),
        });
    }
    handled
}

/// The installed refs of `name` that `update` always refuses.
fn untestable(name: &str, adapter: &dyn Adapter) -> Vec<InstalledApp> {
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

/// An installed app nothing else may update, although emukeep does not promote it or cannot tell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Withheld {
    pub app: InstalledApp,
    pub why: String,
}

/// The installed apps emukeep does not promote.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OtherFlatpaks {
    /// Those something else may update.
    pub listed: Vec<InstalledApp>,
    pub withheld: Vec<Withheld>,
}

/// The installed apps emukeep does not promote, as `handled` says. None without Flatpak; an error, and no app, when
/// an installation cannot be listed.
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
            match handled
                .guarded
                .iter()
                .find(|guarded| app.id() == Some(guarded.id) && !guarded.untestable.contains(&app))
            {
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
