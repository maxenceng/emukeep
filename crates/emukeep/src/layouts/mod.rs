//! The layouts of the intent for the pads connected now: what `controllers` plans from the
//! pads, the intent's layouts and its hotkeys, handed to `apply` as a value.
//!
//! `apply` names no `controllers` type and `controllers` names no intent one, so this crate, which
//! holds them both, joins them. It also holds what only the whole machine knows: EmuDeck's
//! AutoMap, which rewrites an emulator's bindings at each launch and so refuses the layouts of
//! that emulator, the docked flag of the display profile `--profile` names, and the order a
//! person forces with `EMUKEEP_PLAYER1`.

use emukeep_core::adapters::{Adapter, Host, Install};
use emukeep_core::apply::Layouts;
use emukeep_core::controllers::{
    Hardware, Order, Resolver, Roster, Wanted, hotkeys as hotkey_set, plan,
};
use emukeep_core::intent::{Intent, Scope, Setting, Value};
use emukeep_core::layout::LayoutPlan;

use crate::pads::AutoMapView;
use crate::sdl;

/// The variable that forces the family of player 1.
pub const PLAYER1: &str = "EMUKEEP_PLAYER1";

/// The display profile used when `--profile` names none.
pub const DEFAULT_PROFILE: &str = "default";

/// Everything `apply` needs from this machine to plan layouts.
pub struct Composed<'a> {
    pub host: &'a Host,
    pub resolver: &'a Resolver<'a>,
    pub automap: &'a AutoMapView,
    /// The display profile whose `docked` flag decides the Switch's controller type.
    pub profile: &'a str,
}

/// Whether the display profile `name` is docked. A profile the intent does not have, or one with
/// no flag, is not.
pub fn docked(intent: &Intent, name: &str) -> bool {
    intent
        .profiles()
        .iter()
        .find(|profile| profile.name == name)
        .and_then(|profile| profile.docked)
        .unwrap_or(false)
}

/// The profile `name` asks for, or the reason the intent has none by that name. `default` is
/// always allowed, as the profile that is used when none is named, even with no such profile.
pub fn check_profile(intent: &Intent, name: &str) -> Result<(), String> {
    if name == DEFAULT_PROFILE || intent.profiles().iter().any(|profile| profile.name == name) {
        return Ok(());
    }
    let known: Vec<&str> = intent.profiles().iter().map(|p| p.name.as_str()).collect();
    Err(format!(
        "the intent has no display profile `{name}`: expected {}",
        if known.is_empty() {
            "none, it has no profile".to_owned()
        } else {
            known.join(", ")
        }
    ))
}

/// Whether an entry of the intent turns AutoMap off for `target` in the same run. The setting is
/// the toggle in EmuDeck's `settings.json`, the Switch one being `yuzu`.
fn turned_off_by_intent(intent: &Intent, target: &str) -> bool {
    let toggle = match target {
        "ryubing" => "yuzu",
        other => other,
    };
    intent.entries().iter().any(|entry| {
        let off = match &entry.setting {
            Setting::Set(Value::Boolean(false)) => true,
            Setting::Set(Value::String(text)) => text == "false",
            _ => false,
        };
        off && entry.scope == Scope::Global
            && entry.key.file == "settings.json"
            && entry.key.section.as_deref() == Some("automap")
            && entry.key.key == toggle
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
        let entries = intent.layout_entries();
        let set = intent.hotkeys().map(|entry| hotkey_set(&entry.combos));
        let mut forced: Vec<String> = self
            .host
            .env
            .get(PLAYER1)
            .and_then(|family| family.to_str())
            .filter(|family| !family.is_empty())
            .map(str::to_owned)
            .into_iter()
            .collect();
        forced.extend(intent.players().iter().cloned());
        let under_steam = self.host.env.contains_key("SteamVirtualGamepadInfo")
            || roster.as_ref().is_some_and(|roster| {
                roster
                    .pads()
                    .iter()
                    .any(|pad| pad.vendor == 0x28de && pad.product == 0x11ff)
            });
        Ok(plan(
            roster.as_ref(),
            &Wanted {
                layouts: &entries,
                hotkeys: set.as_ref(),
                order: Order {
                    under_steam,
                    forced: &forced,
                },
                docked: docked(intent, self.profile),
            },
        ))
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

        assert!(docked(&intent, "tv"));
        assert!(!docked(&intent, "deck"));
        assert!(!docked(&intent, DEFAULT_PROFILE));
    }

    #[test]
    fn a_profile_the_intent_lacks_is_refused_naming_the_ones_it_has() {
        let intent = load(PROFILES);

        assert_eq!(check_profile(&intent, "default"), Ok(()));
        assert_eq!(check_profile(&intent, "tv"), Ok(()));
        let reason = check_profile(&intent, "couch").expect_err("no such profile");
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
            profile: DEFAULT_PROFILE,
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
}
