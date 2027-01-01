use std::collections::BTreeSet;

use x11rb::connection::{Connection, RequestConnection as _};
use x11rb::protocol::res::{self, ClientIdMask, ClientIdSpec, ConnectionExt as _};
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, MapState, Window,
};
use x11rb::rust_connection::RustConnection;

pub trait Windows {
    fn close(&self, pids: &BTreeSet<u32>) -> bool;

    fn has_window(&self, _pids: &BTreeSet<u32>) -> bool {
        false
    }
}

#[derive(Debug, Default, Clone)]
pub struct SystemWindows {
    display: Option<String>,
}

impl SystemWindows {
    pub fn on_display(display: impl Into<String>) -> Self {
        Self {
            display: Some(display.into()),
        }
    }
}

const DEPTH: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Candidate {
    pub window: Window,
    pub viewable: bool,
    pub closes: bool,
    pub area: u64,
}

pub(super) fn choose(candidates: &[Candidate]) -> Option<Window> {
    candidates
        .iter()
        .filter(|candidate| candidate.viewable && candidate.closes)
        .max_by_key(|candidate| (candidate.area, std::cmp::Reverse(candidate.window)))
        .map(|candidate| candidate.window)
}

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
    connection.get_input_focus()?.reply()?;
    Ok(true)
}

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
