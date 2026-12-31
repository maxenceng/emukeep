//! The installed Flatpak apps `update` does not promote, which something else may then update: every
//! app of the user and the system installation but those [`followed`] promotes. Whether the last
//! run promoted one does not count, or a build it held back would be updated from outside. An app
//! of an emulator whose install cannot be told now is withheld too.

use super::followed::{Refusal, followed};
use super::steps::Promotable;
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

/// What of the installed apps is emukeep's, as the intent and the installs say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HandledFlatpaks {
    /// The refs emukeep promotes.
    promoted: Vec<InstalledApp>,
    /// Apps emukeep may promote, by id, with why it cannot say which ref.
    unsettled: Vec<(&'static str, String)>,
}

/// Reads, for every target of the intent, what [`followed`] says of it.
pub fn handled_flatpaks(
    intent: &Intent,
    adapter: &dyn Fn(&str) -> Option<Box<dyn Adapter>>,
) -> HandledFlatpaks {
    let mut handled = HandledFlatpaks::default();
    for name in intent.targets().keys() {
        let adapter = adapter(name);
        match followed(intent, name, adapter.as_deref()) {
            Ok(followed) => {
                if let Promotable::Flatpak {
                    installation,
                    app_ref,
                    ..
                } = followed.promotable
                {
                    handled.promoted.push(InstalledApp {
                        installation,
                        app_ref,
                    });
                }
            }
            Err(Refusal::NotNow(why)) => {
                if let Some(id) = adapter.and_then(|adapter| adapter.flatpak_app()) {
                    handled.unsettled.push((id, why));
                }
            }
            Err(Refusal::Never(_)) => {}
        }
    }
    handled
}

/// An installed app left off the list although it is not known to be promoted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Withheld {
    pub app: InstalledApp,
    pub why: String,
}

/// The installed apps that are not emukeep's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OtherFlatpaks {
    pub listed: Vec<InstalledApp>,
    pub withheld: Vec<Withheld>,
}

/// The installed apps `handled` does not claim. None without Flatpak; an error, and no app, when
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
                .unsettled
                .iter()
                .find(|(id, _)| app.id() == Some(*id))
            {
                Some((_, why)) => others.withheld.push(Withheld {
                    why: why.clone(),
                    app,
                }),
                None => others.listed.push(app),
            }
        }
    }
    Ok(others)
}
