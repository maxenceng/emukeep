use emukeep_core::adapters::{Adapter, AutoMapEmulator, Host, Install};
use emukeep_core::apply::Layouts;
use emukeep_core::controllers::{
    Hardware, Order, Resolver, Roster, Wanted, forced_order, hotkeys as hotkey_set, plan,
    under_steam,
};
use emukeep_core::intent::{Intent, Scope, Setting, Value};
use emukeep_core::layout::LayoutPlan;

use crate::pads::AutoMapView;
use crate::sdl;

pub const PLAYER1: &str = "EMUKEEP_PLAYER1";

pub struct Composed<'a> {
    pub host: &'a Host,
    pub resolver: &'a Resolver<'a>,
    pub automap: &'a AutoMapView,
    pub docked: bool,
}

fn turned_off_by_intent(intent: &Intent, target: &str) -> bool {
    let Some(toggle) = AutoMapEmulator::named(target).map(AutoMapEmulator::json_toggle) else {
        return false;
    };
    intent.entries().iter().any(|entry| {
        let off = match &entry.setting {
            Setting::Set(Value::Boolean(false)) => true,
            Setting::Set(Value::String(text)) => text == "false",
            _ => false,
        };
        off && entry.scope == Scope::Global && entry.key == toggle
    })
}

impl Composed<'_> {
    fn automap_refusal(&self, intent: &Intent, target: &str) -> Option<String> {
        let AutoMapView::Known(states) = self.automap else {
            return None;
        };
        let state = states.get(target).filter(|state| state.on)?;
        if turned_off_by_intent(intent, target) {
            return None;
        }
        Some(format!(
            "AutoMap is on for {target}: EmuDeck rewrites its pad bindings at each launch and would undo the layout; turn it off with {}",
            state.setting
        ))
    }

    fn automap_unknown(&self, intent: &Intent, target: &str) -> Option<String> {
        let AutoMapView::Unreadable(why) = self.automap else {
            return None;
        };
        (AutoMapEmulator::named(target).is_some() && !turned_off_by_intent(intent, target)).then(
            || {
                format!(
                    "whether EmuDeck's AutoMap is on for {target} is not known, as its settings could not be read ({why}): AutoMap would undo the layout at the next launch"
                )
            },
        )
    }

    fn roster(&self, adapter: &dyn Adapter, install: &Install) -> Result<Option<Roster>, String> {
        let Some(source) = adapter.sdl_source(install).map_err(|err| err.to_string())? else {
            return Ok(None);
        };
        let setup = sdl::setup(self.host, source.hints.clone());
        let listed = self.resolver.enumerate(&source, &setup).ok();
        Ok(listed.map(|listed| Roster::new(listed.pads, &Hardware::of(self.host))))
    }
}

impl Layouts for Composed<'_> {
    fn plan(
        &self,
        intent: &Intent,
        target: &str,
        adapter: &dyn Adapter,
        install: &Install,
    ) -> Result<LayoutPlan, String> {
        if let Some(reason) = self.automap_refusal(intent, target) {
            return Err(reason);
        }
        let roster = self.roster(adapter, install)?;
        let systems = adapter.layout_systems();
        let entries: Vec<_> = intent
            .layout_entries()
            .into_iter()
            .filter(|entry| systems.contains(&entry.system.as_str()))
            .collect();
        let set = intent.hotkeys().map(|entry| hotkey_set(&entry.combos));
        let player1 = self
            .host
            .env
            .get(PLAYER1)
            .and_then(|family| family.to_str());
        let (forced, ignored) = forced_order(player1, intent.players());
        let steam_env = self.host.env.contains_key("SteamVirtualGamepadInfo");
        let mut planned = plan(
            roster.as_ref(),
            &Wanted {
                target,
                layouts: &entries,
                hotkeys: set.as_ref(),
                order: Order {
                    under_steam: under_steam(roster.as_ref(), steam_env),
                    forced: &forced,
                },
                docked: self.docked,
            },
        );
        planned.warnings.extend(ignored);
        planned
            .warnings
            .extend(self.automap_unknown(intent, target));
        Ok(planned)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;

    use emukeep_core::adapters::AdapterRegistry;
    use emukeep_core::intent;

    use super::*;
    use crate::pads::AutoMapState;

    fn load(emukeep: &str) -> Intent {
        let dir = tempfile::tempdir().expect("temp dir");
        fs::create_dir_all(dir.path().join("emulators")).expect("emulators dir");
        fs::write(dir.path().join("emukeep.toml"), emukeep).expect("emukeep.toml");
        fs::write(dir.path().join("emulators/dolphin.toml"), "").expect("dolphin.toml");
        let registry = AdapterRegistry::new(dir.path());
        intent::load(dir.path(), &registry).expect("the intent loads")
    }

    fn view(on: bool) -> AutoMapView {
        AutoMapView::Known(BTreeMap::from([(
            "dolphin".to_owned(),
            AutoMapState {
                on,
                setting: "`automap.dolphin` in settings.json".to_owned(),
            },
        )]))
    }

    fn refusal(intent: &Intent, view: &AutoMapView) -> Option<String> {
        let host = Host::at(std::path::Path::new("/nonexistent"));
        let enumerator = emukeep_core::controllers::Sdl3;
        let resolver = Resolver::new(&enumerator, Vec::new());
        Composed {
            host: &host,
            resolver: &resolver,
            automap: view,
            docked: false,
        }
        .automap_refusal(intent, "dolphin")
    }

    #[test]
    fn automap_on_refuses_the_emulator_with_a_reason_pointing_at_the_toggle() {
        let intent = load("");

        let reason = refusal(&intent, &view(true)).expect("refused");

        assert!(
            reason.contains("`automap.dolphin` in settings.json"),
            "{reason}"
        );
        assert_eq!(refusal(&intent, &view(false)), None);
    }

    #[test]
    fn an_intent_entry_turning_automap_off_counts_as_off() {
        let intent = load("[frontend.emudeck.\"settings.json\".automap]\ndolphin = false\n");

        assert_eq!(refusal(&intent, &view(true)), None);
    }

    #[test]
    fn unreadable_automap_settings_warn_that_automap_may_undo_the_layout() {
        let intent = load("");
        let host = Host::at(std::path::Path::new("/nonexistent"));
        let enumerator = emukeep_core::controllers::Sdl3;
        let resolver = Resolver::new(&enumerator, Vec::new());
        let view = AutoMapView::Unreadable("settings.json is not JSON".to_owned());
        let composed = Composed {
            host: &host,
            resolver: &resolver,
            automap: &view,
            docked: false,
        };

        let warning = composed
            .automap_unknown(&intent, "dolphin")
            .expect("a warning");

        assert!(
            warning.contains("dolphin") && warning.contains("settings.json is not JSON"),
            "{warning}"
        );
        assert_eq!(composed.automap_unknown(&intent, "pcsx2"), None);
        assert_eq!(composed.automap_refusal(&intent, "dolphin"), None);
    }
}
