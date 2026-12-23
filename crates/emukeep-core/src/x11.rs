//! Closing an emulator's window the way its close button does: `WM_DELETE_WINDOW`, sent over
//! x11rb. No tool such as `xdotool` is run: under gamescope `xdotool windowquit` sends a message
//! gamescope does not handle, and `windowclose` destroys the window instead of closing it.
//!
//! No context owns this: `launch` closes the emulator it started on the user's display, and
//! `update` closes the build it probes on gamescope's.

use std::collections::BTreeSet;

use x11rb::connection::{Connection, RequestConnection as _};
use x11rb::protocol::res::{self, ClientIdMask, ClientIdSpec, ConnectionExt as _};
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, MapState, Window,
};
use x11rb::rust_connection::RustConnection;

/// The windows of the emulator, as the ladder that closes it reaches them. A seam, so no test
/// needs an X server.
pub trait Windows {
    /// Sends `WM_DELETE_WINDOW` to the main window of a process whose host pid is one of `pids`;
    /// whether it found one to send to.
    fn close(&self, pids: &BTreeSet<u32>) -> bool;

    /// Whether a window of such a process is up, without sending it anything. A server that has
    /// none to ask says no.
    fn has_window(&self, _pids: &BTreeSet<u32>) -> bool {
        false
    }
}

/// An X server: the one `$DISPLAY` names, or another one, such as the nested display of a probe.
#[derive(Debug, Default, Clone)]
pub struct SystemWindows {
    display: Option<String>,
}

impl SystemWindows {
    /// The X server `display` names (`:1`), whatever `$DISPLAY` is.
    pub fn on_display(display: impl Into<String>) -> Self {
        Self {
            display: Some(display.into()),
        }
    }
}

/// How deep below the root a client's window may be: a window manager's frames sit between.
const DEPTH: usize = 4;

/// A window that may be the one to close.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Candidate {
    pub window: Window,
    pub viewable: bool,
    pub closes: bool,
    pub area: u64,
}

/// The window to close: of those the emulator owns, the visible ones that take
/// `WM_DELETE_WINDOW`, the largest. The others are helpers, such as GTK's hidden ones, or dialogs.
pub(super) fn choose(candidates: &[Candidate]) -> Option<Window> {
    candidates
        .iter()
        .filter(|candidate| candidate.viewable && candidate.closes)
        .max_by_key(|candidate| (candidate.area, std::cmp::Reverse(candidate.window)))
        .map(|candidate| candidate.window)
}

/// Whether a window is the emulator's, `pids` being the host pids of its processes. The host pid
/// of the client that owns the window, as the X server knows it (X-Resource), decides when there
/// is one. Else the `_NET_WM_PID` the window reports, which is a host pid only outside a sandbox:
/// a Flatpak app reports its sandbox pid, the same small number as every other Flatpak app's.
pub(super) fn owned(
    client_pid: Option<u32>,
    reported_pid: Option<u32>,
    pids: &BTreeSet<u32>,
) -> bool {
    client_pid
        .or(reported_pid)
        .is_some_and(|pid| pids.contains(&pid))
}

impl Windows for SystemWindows {
    fn close(&self, pids: &BTreeSet<u32>) -> bool {
        close_on_server(self.display.as_deref(), pids, true).unwrap_or(false)
    }

    fn has_window(&self, pids: &BTreeSet<u32>) -> bool {
        close_on_server(self.display.as_deref(), pids, false).unwrap_or(false)
    }
}

fn close_on_server(
    display: Option<&str>,
    pids: &BTreeSet<u32>,
    send: bool,
) -> Result<bool, Box<dyn std::error::Error>> {
    let (connection, screen) = RustConnection::connect(display)?;
    let root = connection.setup().roots[screen].root;
    let atom = |name: &[u8]| -> Result<Atom, Box<dyn std::error::Error>> {
        Ok(connection.intern_atom(false, name)?.reply()?.atom)
    };
    let (pid_atom, protocols, delete) = (
        atom(b"_NET_WM_PID")?,
        atom(b"WM_PROTOCOLS")?,
        atom(b"WM_DELETE_WINDOW")?,
    );
    let resources = connection
        .extension_information(res::X11_EXTENSION_NAME)?
        .is_some()
        && connection.res_query_version(1, 2)?.reply().is_ok();
    let mut candidates = Vec::new();
    let mut level = vec![root];
    for _ in 0..DEPTH {
        let mut next = Vec::new();
        for window in level {
            let Ok(tree) = connection.query_tree(window)?.reply() else {
                continue;
            };
            for child in tree.children {
                next.push(child);
                // A window gone since it was listed is no candidate.
                let Some(candidate) = candidate(
                    &connection,
                    child,
                    (pid_atom, protocols, delete),
                    resources,
                    pids,
                )?
                else {
                    continue;
                };
                candidates.push(candidate);
            }
        }
        level = next;
    }
    let Some(window) = choose(&candidates) else {
        return Ok(false);
    };
    if !send {
        return Ok(true);
    }
    let event = ClientMessageEvent::new(
        32,
        window,
        protocols,
        [delete, x11rb::CURRENT_TIME, 0, 0, 0],
    );
    connection.send_event(false, window, EventMask::NO_EVENT, event)?;
    // A request only written is lost when the connection closes before the server reads it: a
    // release build drops it right after the write, and Azahar never got the close. A request
    // with a reply is answered only once the server has handled every request before it.
    connection.get_input_focus()?.reply()?;
    Ok(true)
}

/// `window`, when it is the emulator's (see [`owned`]).
fn candidate(
    connection: &RustConnection,
    window: Window,
    (pid_atom, protocols, delete): (Atom, Atom, Atom),
    resources: bool,
    pids: &BTreeSet<u32>,
) -> Result<Option<Candidate>, Box<dyn std::error::Error>> {
    let client_pid = if resources {
        client_pid(connection, window)?
    } else {
        None
    };
    let reported_pid = match connection
        .get_property(false, window, pid_atom, AtomEnum::CARDINAL, 0, 1)?
        .reply()
    {
        Ok(property) => property.value32().and_then(|mut values| values.next()),
        // A window gone since it was listed is no candidate.
        Err(_) => return Ok(None),
    };
    if !owned(client_pid, reported_pid, pids) {
        return Ok(None);
    }
    let (Ok(attributes), Ok(geometry), Ok(supported)) = (
        connection.get_window_attributes(window)?.reply(),
        connection.get_geometry(window)?.reply(),
        connection
            .get_property(false, window, protocols, AtomEnum::ATOM, 0, 32)?
            .reply(),
    ) else {
        return Ok(None);
    };
    Ok(Some(Candidate {
        window,
        viewable: attributes.map_state == MapState::VIEWABLE,
        closes: supported
            .value32()
            .is_some_and(|mut atoms| atoms.any(|atom| atom == delete)),
        area: u64::from(geometry.width) * u64::from(geometry.height),
    }))
}

/// The host pid of the client that owns `window`, which the X server reads from its socket: `None`
/// when the client is not local or the window is gone.
fn client_pid(
    connection: &RustConnection,
    window: Window,
) -> Result<Option<u32>, Box<dyn std::error::Error>> {
    let spec = ClientIdSpec {
        client: window,
        mask: ClientIdMask::LOCAL_CLIENT_PID,
    };
    Ok(connection
        .res_query_client_ids(&[spec])?
        .reply()
        .ok()
        .and_then(|reply| {
            reply
                .ids
                .into_iter()
                .find(|id| id.spec.mask == ClientIdMask::LOCAL_CLIENT_PID)
                .and_then(|id| id.value.first().copied())
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(window: Window, viewable: bool, closes: bool, area: u64) -> Candidate {
        Candidate {
            window,
            viewable,
            closes,
            area,
        }
    }

    #[test]
    fn a_window_is_the_emulators_by_the_host_pid_of_its_client() {
        let pids = BTreeSet::from([100, 101, 102]);

        assert!(
            owned(Some(102), Some(2), &pids),
            "a Flatpak emulator's window"
        );
        assert!(
            !owned(Some(4_242), Some(2), &pids),
            "another Flatpak app reports sandbox pid 2 too, but its client is not the emulator"
        );
        assert!(
            !owned(Some(4_242), Some(101), &pids),
            "the client pid decides"
        );
    }

    #[test]
    fn without_a_client_pid_the_reported_pid_must_be_a_host_pid_of_the_emulator() {
        let pids = BTreeSet::from([100, 101, 102]);

        assert!(owned(None, Some(101), &pids));
        assert!(
            !owned(None, Some(2), &pids),
            "a sandbox pid is never in the host pids"
        );
        assert!(!owned(None, None, &pids));
    }

    #[test]
    fn the_largest_visible_window_that_takes_a_close_is_chosen() {
        let candidates = [
            window(1, true, true, 100),
            window(2, true, true, 1_920 * 1_080),
            window(3, true, true, 640 * 480),
        ];

        assert_eq!(choose(&candidates), Some(2));
    }

    #[test]
    fn a_hidden_helper_or_a_window_that_takes_no_close_is_never_chosen() {
        let candidates = [
            window(1, false, true, 1_920 * 1_080),
            window(2, true, false, 1_920 * 1_080),
            window(3, true, true, 10),
        ];

        assert_eq!(choose(&candidates), Some(3));
        assert_eq!(choose(&candidates[..2]), None);
        assert_eq!(choose(&[]), None);
    }
}
