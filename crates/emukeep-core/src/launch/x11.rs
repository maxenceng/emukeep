//! Closing an emulator's window the way its close button does: `WM_DELETE_WINDOW`, sent over
//! x11rb. No tool such as `xdotool` is run: under gamescope `xdotool windowquit` sends a message
//! gamescope does not handle, and `windowclose` destroys the window instead of closing it.

use std::collections::BTreeSet;

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, MapState, Window,
};
use x11rb::rust_connection::RustConnection;

/// The windows of the emulator, as the ladder that closes it reaches them. A seam, so no test
/// needs an X server.
pub trait Windows {
    /// Sends `WM_DELETE_WINDOW` to the main window of a process whose pid (or sandbox pid) is one
    /// of `pids`; whether it found one to send to.
    fn close(&self, pids: &BTreeSet<u32>) -> bool;
}

/// The X server of `$DISPLAY`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemWindows;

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

impl Windows for SystemWindows {
    fn close(&self, pids: &BTreeSet<u32>) -> bool {
        close_on_server(pids).unwrap_or(false)
    }
}

fn close_on_server(pids: &BTreeSet<u32>) -> Result<bool, Box<dyn std::error::Error>> {
    let (connection, screen) = RustConnection::connect(None)?;
    let root = connection.setup().roots[screen].root;
    let atom = |name: &[u8]| -> Result<Atom, Box<dyn std::error::Error>> {
        Ok(connection.intern_atom(false, name)?.reply()?.atom)
    };
    let (pid_atom, protocols, delete) = (
        atom(b"_NET_WM_PID")?,
        atom(b"WM_PROTOCOLS")?,
        atom(b"WM_DELETE_WINDOW")?,
    );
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
                let Some(candidate) =
                    candidate(&connection, child, (pid_atom, protocols, delete), pids)?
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
    let event = ClientMessageEvent::new(
        32,
        window,
        protocols,
        [delete, x11rb::CURRENT_TIME, 0, 0, 0],
    );
    connection.send_event(false, window, EventMask::NO_EVENT, event)?;
    connection.flush()?;
    Ok(true)
}

/// `window`, when its pid is one of `pids`.
fn candidate(
    connection: &RustConnection,
    window: Window,
    (pid_atom, protocols, delete): (Atom, Atom, Atom),
    pids: &BTreeSet<u32>,
) -> Result<Option<Candidate>, Box<dyn std::error::Error>> {
    let Ok(pid) = connection
        .get_property(false, window, pid_atom, AtomEnum::CARDINAL, 0, 1)?
        .reply()
    else {
        return Ok(None);
    };
    if !pid
        .value32()
        .and_then(|mut values| values.next())
        .is_some_and(|pid| pids.contains(&pid))
    {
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
