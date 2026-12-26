//! What each step of a launch does on this machine.

use std::path::Path;

use emukeep_core::adapters::{Adapter, AdapterRegistry, Host, ProcessList, RunState, StartCommand};
use emukeep_core::apply::{self, Request as ApplyRequest};
use emukeep_core::doctor::{Report, check_text};
use emukeep_core::intent::{AdapterKind, Intent, LaunchEntries, Target, TargetCatalog, TargetKind};
use emukeep_core::launch::{
    Entries, GameEntries, Running, StartCommand as LaunchStart, Steps, TargetEntries,
};

use crate::display::ForcedName;
use crate::first_run::Runner;
use crate::{automap, layouts, pads, sdl};

/// What the steps read.
pub struct Inputs<'a> {
    pub report: &'a Report,
    pub registry: &'a AdapterRegistry,
    pub host: &'a Host,
    pub processes: &'a dyn ProcessList,
    pub emulator: &'a str,
    pub forced: &'a Result<Option<ForcedName>, String>,
    pub detection: &'a emukeep_core::display::Detection,
    /// What starts a target that has no config yet.
    pub first_run: &'a Runner<'a>,
    /// When a pad listing inside a Flatpak's sandbox must have ended.
    pub sandbox_deadline: std::time::Instant,
}

/// The steps of one launch.
pub struct Machine<'a> {
    inputs: Inputs<'a>,
    adapter: Option<Box<dyn Adapter>>,
    /// Why the target is not an emulator that can be started, when it is not.
    unstartable: Option<String>,
}

impl<'a> Machine<'a> {
    pub fn new(inputs: Inputs<'a>) -> Self {
        let name = inputs.emulator;
        let loaded = inputs
            .report
            .launch_gate(name)
            .intent
            .and_then(|intent| intent.targets().get(name));
        let (adapter, unstartable) = match loaded {
            Some(target) => (inputs.registry.adapter(name, target), None),
            // The intent names nothing for it, or does not load: a named emulator still starts.
            None => match inputs.registry.kind(name) {
                Some(AdapterKind::Emulator) => (
                    inputs.registry.adapter(name, &bare(TargetKind::Emulator)),
                    None,
                ),
                Some(AdapterKind::Frontend) => (
                    None,
                    Some(format!("`{name}` is a frontend: launch starts emulators")),
                ),
                None => (
                    None,
                    Some(format!(
                        "no emulator is called `{name}`: a generic target is named in emulators/{name}.toml, with the `start` command that starts it"
                    )),
                ),
            },
        };
        let unstartable = unstartable.or_else(|| {
            (loaded.is_some_and(|target| target.kind == TargetKind::Frontend))
                .then(|| format!("`{name}` is a frontend: launch starts emulators"))
        });
        Self {
            inputs,
            adapter,
            unstartable,
        }
    }

    /// What is left for a pad listing inside a Flatpak's sandbox.
    fn sandbox_time(&self) -> std::time::Duration {
        self.inputs
            .sandbox_deadline
            .saturating_duration_since(std::time::Instant::now())
    }

    fn intent(&self) -> Result<&Intent, String> {
        self.inputs
            .report
            .launch_gate(self.inputs.emulator)
            .intent
            .ok_or_else(|| {
                let check = self.inputs.report.intent();
                let mut text = format!("the intent does not load: {}", check.detail);
                for message in &check.messages {
                    text.push_str("\n  ");
                    text.push_str(message);
                }
                text
            })
    }

    /// Whether the intent holds the target, which is what `apply` and `pads` act on.
    fn in_intent(&self) -> bool {
        self.intent()
            .is_ok_and(|intent| intent.targets().contains_key(self.inputs.emulator))
    }
}

/// A target the intent does not hold, which a named emulator is launched as.
fn bare(kind: TargetKind) -> Target {
    Target {
        kind,
        paths: std::collections::BTreeMap::new(),
        process: None,
        content_dir: None,
        start: None,
        launch: LaunchEntries::default(),
        first_run: None,
    }
}

impl Steps for Machine<'_> {
    fn running(&self) -> Running {
        match self
            .adapter
            .as_ref()
            .map(|adapter| adapter.is_running(self.inputs.processes))
        {
            Some(RunState::Running) => Running::Yes,
            Some(RunState::CannotList) => Running::CannotTell,
            Some(RunState::NotRunning | RunState::Undeclared) | None => Running::No,
        }
    }

    fn start(&self) -> Result<LaunchStart, String> {
        let name = self.inputs.emulator;
        if let Some(reason) = &self.unstartable {
            return Err(reason.clone());
        }
        let adapter = self
            .adapter
            .as_ref()
            .ok_or_else(|| format!("no adapter for `{name}`"))?;
        adapter
            .launched()
            .and_then(|install| install.start)
            .map(|start| match start {
                StartCommand::Program { program, args } => LaunchStart::Program { program, args },
                StartCommand::Flatpak { app_id, .. } => LaunchStart::Flatpak { app_id },
            })
            .ok_or_else(|| {
                if self.inputs.registry.kind(name).is_none() {
                    format!("`{name}` names no `start` command in emulators/{name}.toml, so there is nothing to start")
                } else {
                    format!("no install of `{name}` was found, so there is nothing to start")
                }
            })
    }

    fn missing_checks(&self) -> Option<String> {
        let missing = self.inputs.report.launch_gate(self.inputs.emulator).missing;
        (!missing.is_empty()).then(|| {
            missing
                .iter()
                .map(|check| check_text(check).trim_end().replace('\n', "; "))
                .collect::<Vec<_>>()
                .join("; ")
        })
    }

    fn apply(&self) -> Result<Vec<String>, String> {
        let intent = self.intent()?;
        let name = self.inputs.emulator;
        if !self.in_intent() {
            return Ok(vec![format!(
                "the intent has no entries for {name}: nothing is written"
            )]);
        }
        let mut lines = Vec::new();
        let matched =
            match crate::display::matched(intent, self.inputs.detection, self.inputs.forced) {
                Ok(matched) => matched,
                Err(reason) => {
                    lines.push(format!("no display profile is written: {reason}"));
                    None
                }
            };
        let automap = automap::view(&self.inputs.registry.emudeck());
        let gate = |target: &str| self.inputs.report.admission(target);
        let targets = [name.to_owned()];
        let result = sdl::within(self.inputs.host, Some(self.sandbox_time()), |resolver| {
            let composed = layouts::Composed {
                host: self.inputs.host,
                resolver,
                automap: &automap,
                docked: matched
                    .as_ref()
                    .is_some_and(|matched| matched.docked().unwrap_or(false)),
            };
            apply::run(
                intent,
                &apply::Machine {
                    adapters: self.inputs.registry,
                    processes: self.inputs.processes,
                    gate: &gate,
                    layouts: &composed,
                    first_run: self.inputs.first_run,
                },
                &ApplyRequest {
                    targets: &targets,
                    dry_run: false,
                    force: false,
                    display: matched.as_ref(),
                },
            )
        });
        lines.extend(apply::text(&result).lines().map(str::to_owned));
        if result.succeeded() {
            self.inputs.first_run.forget(name);
            Ok(lines)
        } else {
            Err(lines.join("\n"))
        }
    }

    fn drift_blocked(&self) -> Option<String> {
        let automap = automap::view(&self.inputs.registry.emudeck());
        pads::automap_refusal(self.inputs.emulator, &automap).map(|reason| {
            format!(
                "{reason}. AutoMap runs only from EmuDeck's launchers, not under emukeep launch: \
                 turn it off in EmuDeck for emukeep to keep these bindings"
            )
        })
    }

    fn drift_fix(&self) -> Result<Vec<String>, String> {
        let intent = self.intent()?;
        if !self.in_intent() {
            return Ok(Vec::new());
        }
        let automap = automap::view(&self.inputs.registry.emudeck());
        let gate = |target: &str| pads::gate(self.inputs.report, target);
        let targets = [self.inputs.emulator.to_owned()];
        let result = sdl::within(self.inputs.host, Some(self.sandbox_time()), |resolver| {
            pads::run(
                intent.targets(),
                &pads::Machine {
                    registry: self.inputs.registry,
                    host: self.inputs.host,
                    resolver,
                    processes: self.inputs.processes,
                    automap: &automap,
                    gate: &gate,
                },
                &pads::Request {
                    targets: &targets,
                    fix: true,
                    yes: false,
                    force: false,
                },
            )
        });
        let lines: Vec<String> = pads::text(&result).lines().map(str::to_owned).collect();
        if result.succeeded() {
            Ok(lines)
        } else {
            Err(lines.join("\n"))
        }
    }

    fn entries(&self) -> Result<TargetEntries, String> {
        let intent = self.intent()?;
        let name = self.inputs.emulator;
        let entries = |launch: &LaunchEntries| Entries {
            env: launch.env.clone(),
            args: launch.args.clone(),
            flatpak_env: launch.flatpak_env.clone(),
            before: launch.before.clone(),
        };
        Ok(TargetEntries {
            emulator: entries(intent.launch_of(name)),
            games: intent
                .game_launches(name)
                .into_iter()
                .map(|game| GameEntries {
                    id: game.id.clone(),
                    rom: game.rom.clone(),
                    entries: entries(&game.launch),
                })
                .collect(),
        })
    }

    fn native_game(&self, rom: Option<&Path>, args: &[String]) -> Result<Option<String>, String> {
        match &self.adapter {
            Some(adapter) => adapter
                .launched_game(rom, args)
                .map_err(|err| err.to_string()),
            None => Ok(None),
        }
    }

    fn quit_combo(&self) -> bool {
        self.adapter
            .as_ref()
            .is_some_and(|adapter| !adapter.has_quit_hotkey())
    }
}
