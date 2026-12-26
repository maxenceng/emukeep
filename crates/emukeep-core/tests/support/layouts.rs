//! `apply` of layouts on a fixture machine with the pads the test says are connected: what the
//! command that runs `apply` composes from `controllers`, in a few lines.

use emukeep_core::apply::{self, Layouts, Machine, Report, Request};
use emukeep_core::controllers::{
    ConnectedPad, Hardware, Order, PadDetails, PadType, Roster, SdlGuid, Wanted, hotkeys, plan,
};
use emukeep_core::doctor::AdapterSource;
use emukeep_core::intent::Intent;
use emukeep_core::layout::LayoutPlan;

use super::apply::{Flags, registry};
use super::doctor::Fixture;

/// The pads connected, `None` when SDL3 could not list them.
pub struct Pads {
    pub pads: Option<Vec<ConnectedPad>>,
    pub docked: bool,
}

/// A DualShock 4 over Bluetooth, as SDL2 reports it, at position `order`.
pub fn ds4(order: usize) -> ConnectedPad {
    ConnectedPad {
        order,
        guid: SdlGuid::parse("03008fe54c050000cc09000000006800").expect("a GUID"),
        vendor: 0x054c,
        product: 0x09cc,
        serial: None,
        name: "PS4 Controller".to_owned(),
        kind: PadType::Ps4,
        details: PadDetails {
            player_index: None,
            mapping: Some(
                "050000004c050000cc09000000006800,PS4 Controller,a:b0,b:b1,back:b4,dpdown:h0.4,\
                 dpleft:h0.8,dpright:h0.2,dpup:h0.1,guide:b5,leftshoulder:b9,leftstick:b7,\
                 lefttrigger:a4,leftx:a0,lefty:a1,rightshoulder:b10,rightstick:b8,\
                 righttrigger:a5,rightx:a2,righty:a3,start:b6,x:b2,y:b3,"
                    .to_owned(),
            ),
            labels: None,
            sensors: Some(true),
        },
    }
}

/// `pad` as a pad SDL reads no motion sensor on.
pub fn without_sensors(mut pad: ConnectedPad) -> ConnectedPad {
    pad.details.sensors = Some(false);
    pad
}

impl Layouts for Pads {
    fn plan(
        &self,
        intent: &Intent,
        target: &str,
        adapter: &dyn emukeep_core::adapters::Adapter,
        _: &emukeep_core::adapters::Install,
    ) -> Result<LayoutPlan, String> {
        let roster = self
            .pads
            .as_ref()
            .map(|pads| Roster::new(pads.clone(), &Hardware::other()));
        let systems = adapter.layout_systems();
        let entries: Vec<_> = intent
            .layout_entries()
            .into_iter()
            .filter(|entry| systems.contains(&entry.system.as_str()))
            .collect();
        let set = intent.hotkeys().map(|entry| hotkeys(&entry.combos));
        Ok(plan(
            roster.as_ref(),
            &Wanted {
                target,
                layouts: &entries,
                hotkeys: set.as_ref(),
                order: Order {
                    under_steam: false,
                    forced: intent.players(),
                },
                docked: self.docked,
            },
        ))
    }
}

/// `apply` of every target with every one admitted, and `pads` connected.
pub fn run(fixture: &Fixture, pads: &Pads, flags: Flags) -> Report {
    run_with(fixture, &registry(fixture), pads, flags)
}

/// [`run`] with `registry` in place of the fixture's.
pub fn run_with<R: apply::Adapters + AdapterSource>(
    fixture: &Fixture,
    registry: &R,
    pads: &Pads,
    flags: Flags,
) -> Report {
    let report = fixture.examine_with(registry);
    let emukeep_core::doctor::Gate::Go { intent, .. } = report.gate(
        emukeep_core::doctor::Feature::Apply,
        emukeep_core::doctor::Targets::Each,
    ) else {
        panic!("the intent does not load: {:?}", report.intent());
    };
    apply::run(
        intent,
        &Machine {
            adapters: registry,
            processes: fixture.processes.as_ref(),
            gate: &|_| apply::Admission::Go { warnings: vec![] },
            layouts: pads,
            first_run: &super::apply::NoFirstRun,
        },
        &Request {
            targets: &[],
            dry_run: flags.dry_run,
            force: flags.force,
            display: None,
        },
    )
}
