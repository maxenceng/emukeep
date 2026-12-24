//! The runtime a Flatpak candidate runs on. A candidate may move to another branch of the
//! runtime than the installed app's, and `flatpak run --app-path` runs it on the installed app's
//! runtime unless `--runtime-version` names the other. That branch has to be installed: it is, for
//! real, in the app's own installation, unless the user said not to.

use super::flatpak::{Flatpak, REMOTE};
use crate::adapters::{Build, BuildRun, Install};

/// What a probe runs a candidate's runtime as.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Runtime {
    /// The branch `--runtime-version` names; `None` when the candidate runs on the installed
    /// app's.
    pub branch: Option<String>,
    /// What the report says of it.
    pub notes: Vec<String>,
}

/// The runtime of `build`, made ready to run it on. The reason the probe cannot tell, when it
/// cannot be.
pub(super) fn prepare(
    install: &Install,
    build: &Build,
    install_runtimes: bool,
    flatpak: &dyn Flatpak,
    interrupted: &dyn Fn() -> bool,
) -> Result<Runtime, String> {
    let (
        BuildRun::Flatpak {
            runtime: Some(wanted),
            ..
        },
        Some(deployment),
    ) = (&build.run, install.deployment())
    else {
        return Ok(Runtime::default());
    };
    let Some(have) = deployment.runtime.as_deref() else {
        return Ok(Runtime::default());
    };
    if wanted == have {
        return Ok(Runtime::default());
    }
    let (Some((wanted_id, branch)), Some((have_id, _))) = (split(wanted), split(have)) else {
        return Err(format!(
            "the runtime the candidate names ({wanted}) or the installed app's ({have}) cannot be read"
        ));
    };
    if wanted_id != have_id {
        return Err(format!(
            "the candidate runs on {wanted_id} where the installed app runs on {have_id}, and a probe can only change the branch of the installed app's runtime"
        ));
    }
    let name = format!("{wanted_id}//{branch}");
    let found = |installed: &str| Runtime {
        branch: Some(branch.to_owned()),
        notes: vec![installed.to_owned()],
    };
    if flatpak.has_runtime(wanted)? {
        return Ok(found(&format!(
            "the candidate runs on runtime {name}, which is already installed"
        )));
    }
    let size = flatpak
        .runtime_download(deployment.installation, REMOTE, wanted)
        .ok()
        .map(size_text);
    let size = size.map_or_else(String::new, |size| format!(" ({size} download)"));
    if !install_runtimes {
        return Err(format!(
            "the candidate needs runtime {name}{size}, which is not installed, and --no-runtime-install was given"
        ));
    }
    if interrupted() {
        return Err("the probe was interrupted before the runtime was installed".to_owned());
    }
    flatpak
        .install_runtime(deployment.installation, REMOTE, wanted)
        .map_err(|why| format!("runtime {name} could not be installed: {why}"))?;
    let place = match deployment.installation {
        crate::adapters::Installation::User => "user",
        crate::adapters::Installation::System => "system",
    };
    Ok(found(&format!(
        "runtime {name}{size} was installed in the {place} installation: the candidate needs it"
    )))
}

/// `("org.kde.Platform", "6.11")` of `org.kde.Platform/x86_64/6.11`.
fn split(runtime: &str) -> Option<(&str, &str)> {
    let mut parts = runtime.split('/');
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(id), Some(_arch), Some(branch), None) => Some((id, branch)),
        _ => None,
    }
}

/// `413.3 MB`, as Flatpak writes sizes.
pub fn size_text(bytes: u64) -> String {
    #[allow(clippy::cast_precision_loss)]
    let (value, unit) = if bytes >= 1_000_000_000 {
        (bytes as f64 / 1e9, "GB")
    } else {
        (bytes as f64 / 1e6, "MB")
    };
    format!("{value:.1} {unit}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_runtime_ref_is_its_id_and_its_branch() {
        assert_eq!(
            split("org.kde.Platform/x86_64/6.11"),
            Some(("org.kde.Platform", "6.11"))
        );
        assert_eq!(split("org.kde.Platform"), None);
    }

    #[test]
    fn a_size_is_in_megabytes_up_to_a_gigabyte() {
        assert_eq!(size_text(413_300_000), "413.3 MB");
        assert_eq!(size_text(1_100_000_000), "1.1 GB");
    }
}
