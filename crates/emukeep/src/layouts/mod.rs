//! The layouts of the intent for the pads connected now: what `controllers` plans from the
//! pads, the intent's layouts and its hotkeys, handed to `apply` as a value.
//!
//! `apply` names no `controllers` type and `controllers` names no intent one, so this crate, which
//! holds them both, joins them. It also holds what only the whole machine knows: EmuDeck's
//! AutoMap, which rewrites an emulator's bindings at each launch and so refuses the layouts of
//! that emulator, the display profile `--profile` names, whose docked flag the intent gives, and
//! the variable `EMUKEEP_PLAYER1`, which the controllers context turns into the forced order.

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

/// The variable that forces the family of player 1.
pub const PLAYER1: &str = "EMUKEEP_PLAYER1";

/// Everything `apply` needs from this machine to plan layouts.
pub struct Composed<'a> {
    pub host: &'a Host,
    pub resolver: &'a Resolver<'a>,
    pub automap: &'a AutoMapView,
    /// The display profile whose `docked` flag decides the Switch's controller type.
    pub profile: &'a str,
}

/// Whether an entry of the intent turns AutoMap off for `target` in the same run, by setting the
/// toggle EmuDeck's adapter names to false.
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
    /// The reason the layouts of `target` are refused, when AutoMap rewrites its bindings.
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

    /// The warning that AutoMap may undo the layout of `target`, when EmuDeck's settings could not
    /// be read to say whether it is on.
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

    /// The roster of `install`, read with the SDL3 its adapter says it reads input through.
    fn roster(&self, adapter: &dyn Adapter, install: &Install) -> Option<Roster> {
        let source = adapter.sdl_source(install)?;
        let setup = sdl::setup(self.host, source.hints.clone());
        let listed = self.resolver.enumerate(&source, &setup).ok()?;
        Some(Roster::new(listed.pads, &Hardware::of(self.host)))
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
        let roster = self.roster(adapter, install);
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
                docked: intent.docked(self.profile),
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

    const PROFILES: &str =
        "[profile.default]\n[profile.tv]\ndocked = true\n[profile.deck]\ndocked = false\n";

    #[test]
    fn a_profile_names_the_docked_flag_and_default_or_a_missing_flag_is_undocked() {
        let intent = load(PROFILES);

        assert!(intent.docked("tv"));
        assert!(!intent.docked("deck"));
        assert!(!intent.docked(intent::DEFAULT_PROFILE));
    }

    #[test]
    fn a_profile_the_intent_lacks_is_refused_naming_the_ones_it_has() {
        let intent = load(PROFILES);

        assert_eq!(intent.profile_problem("default"), None);
        assert_eq!(intent.profile_problem("tv"), None);
        let reason = intent.profile_problem("couch").expect("no such profile");
        assert!(
            reason.contains("`couch`") && reason.contains("default, tv, deck"),
            "{reason}"
        );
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
            profile: intent::DEFAULT_PROFILE,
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
            profile: intent::DEFAULT_PROFILE,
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
