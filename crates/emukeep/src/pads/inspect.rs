//! Reading an install's bindings and judging each against the pads connected now.

use emukeep_core::adapters::{Adapter, Bindings, Host, Install, PadFacts, StoredBinding, StoredId};
use emukeep_core::controllers::{
    ConnectedPad, Hardware, Named, Resolver, Roster, SdlGuid, Stored, Used, Verdict, judge,
};

use super::model::{Change, InstallReport, Line, Listing, Target};
use crate::sdl;

/// `Flatpak 1.4.0`: the kind of install and, when it is known, its version.
pub(super) fn label(adapter: &dyn Adapter, install: &Install) -> String {
    let kind = format!("{:?}", install.kind);
    match (&install.version, adapter.version_scheme()) {
        (Some(version), Some(scheme)) => format!("{kind} {}", scheme.format(version)),
        _ => kind,
    }
}

/// The report of one install, or `None` when its adapter lists no bindings.
pub(super) fn install(
    adapter: &dyn Adapter,
    install: &Install,
    host: &Host,
    resolver: &Resolver<'_>,
) -> Option<InstallReport> {
    let Bindings { found, unreadable } = adapter.bindings(install).ok()?;
    let mut report = InstallReport {
        label: label(adapter, install),
        listing: None,
        not_listed: None,
        lines: Vec::new(),
        unreadable: unreadable
            .into_iter()
            .map(|file| (file.file, file.reason))
            .collect(),
    };
    let source = match adapter.sdl_source(install) {
        Ok(Some(source)) => source,
        other => {
            // An install that reads input through no SDL has no list of pads to judge against.
            report.not_listed = Some(other.err().map_or_else(
                || {
                    "it reads input through no SDL, so no pads are listed to check its bindings against"
                        .to_owned()
                },
                |err| err.to_string(),
            ));
            report.lines = found.into_iter().map(unjudged).collect();
            return Some(report);
        }
    };
    let setup = sdl::setup(host, source.hints.clone());
    let listed = match resolver.enumerate(&source, &setup) {
        Ok(listed) => listed,
        Err(err) => {
            report.not_listed = Some(err.to_string());
            report.lines = found.into_iter().map(unjudged).collect();
            return Some(report);
        }
    };
    let facts: Vec<PadFacts> = listed.pads.iter().map(facts).collect();
    let roster = Roster::new(listed.pads.clone(), &Hardware::of(host));
    report.listing = Some(Listing {
        library: describe(&listed.library),
        host_copy: listed.is_host_copy(),
        own_failed: match &listed.library {
            Used::Host { own_failed, .. } => own_failed
                .iter()
                .map(|tried| format!("{}: {}", tried.library, tried.reason))
                .collect(),
            _ => Vec::new(),
        },
        sdl2: listed.is_sdl3_for_sdl2_emulator(),
        hints: setup.hints().to_vec(),
        env: setup.env().to_vec(),
        pads: listed
            .pads
            .iter()
            .map(|pad| format!("{} (player {})", pad.name, pad.order + 1))
            .collect(),
    });
    let written = |members: &[usize]| adapter.written_id(install, &facts, members);
    report.lines = found
        .into_iter()
        .map(|binding| {
            let verdict = judge(&roster, &stored(&binding), &written);
            let target = target_of(&verdict, &facts, &written);
            Line {
                binding,
                verdict: Some(verdict),
                target,
                change: Change::NotAsked,
            }
        })
        .collect();
    Some(report)
}

fn unjudged(binding: StoredBinding) -> Line {
    Line {
        binding,
        verdict: None,
        target: None,
        change: Change::NotAsked,
    }
}

fn facts(pad: &ConnectedPad) -> PadFacts {
    PadFacts {
        guid: pad.guid.bytes(),
        name: pad.name.clone(),
    }
}

fn stored(binding: &StoredBinding) -> Stored {
    Stored {
        named: match &binding.id {
            StoredId::Guid(bytes) => Named::Guid(SdlGuid::from_bytes(*bytes)),
            StoredId::JoyConPair => Named::JoyConPair,
            StoredId::Name(name) => Named::Name(name.clone()),
            StoredId::Index(index) => Named::Index(*index),
            StoredId::Opaque(reason) => Named::Opaque(reason.clone()),
        },
        written: binding.written.clone(),
        slot: binding.slot,
    }
}

/// What a drifted binding is rewritten to, or a stale one pointed at: the pads and the id the
/// install writes for them.
fn target_of(
    verdict: &Verdict,
    facts: &[PadFacts],
    written: &dyn Fn(&[usize]) -> Option<String>,
) -> Option<Target> {
    let members = match verdict {
        Verdict::Drifted { to } => to,
        Verdict::Stale {
            repoint: Some(to), ..
        } => to,
        _ => return None,
    };
    Some(Target {
        id: written(members)?,
        pads: members.iter().map(|&i| facts[i].name.clone()).collect(),
    })
}

/// Which libSDL3 listed the pads, and where it ran.
fn describe(used: &Used) -> String {
    match used {
        Used::Own(path) => format!("the install's own libSDL3, {}", path.display()),
        Used::InSandbox { app_id } => {
            format!("the libSDL3 of the Flatpak {app_id}, run inside its sandbox")
        }
        Used::Host { library, .. } => format!("the host's libSDL3, {}", library.display()),
    }
}
