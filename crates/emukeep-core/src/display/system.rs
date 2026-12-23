//! This machine's X server and Hyprland, read in-process: RandR through x11rb and Hyprland's
//! socket. No tool such as `xrandr` or `hyprctl` is run, so none has to be installed.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use x11rb::connection::Connection;
use x11rb::protocol::randr::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};
use x11rb::rust_connection::RustConnection;

use super::{Hyprland, Size, X11, XOutput, XOutputs};

/// The root atom gamescope sets: 1 while it shows on an external display.
const EXTERNAL_ATOM: &[u8] = b"GAMESCOPE_DISPLAY_IS_EXTERNAL";

/// How long a socket or a connection may take to answer.
const PATIENCE: Duration = Duration::from_secs(2);

/// The X server of `$DISPLAY`, over x11rb.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemX11;

fn connect(display: &str) -> Result<(RustConnection, u32), String> {
    let (connection, screen) =
        RustConnection::connect(Some(display)).map_err(|err| err.to_string())?;
    let root = connection.setup().roots[screen].root;
    Ok((connection, root))
}

impl X11 for SystemX11 {
    fn screen_size(&self, display: &str) -> Result<Size, String> {
        let (connection, root) = connect(display)?;
        // RandR resizes the root window when the screen changes size, so the root's geometry is
        // the RandR screen size (what `xrandr` prints as `current W x H`).
        let geometry = connection
            .get_geometry(root)
            .map_err(|err| err.to_string())?
            .reply()
            .map_err(|err| err.to_string())?;
        Ok(Size {
            width: u32::from(geometry.width),
            height: u32::from(geometry.height),
        })
    }

    fn display_is_external(&self, display: &str) -> Result<Option<bool>, String> {
        let (connection, root) = connect(display)?;
        let atom = connection
            .intern_atom(true, EXTERNAL_ATOM)
            .map_err(|err| err.to_string())?
            .reply()
            .map_err(|err| err.to_string())?
            .atom;
        if atom == u32::from(AtomEnum::NONE) {
            return Ok(None);
        }
        let property = connection
            .get_property(false, root, atom, AtomEnum::CARDINAL, 0, 1)
            .map_err(|err| err.to_string())?
            .reply()
            .map_err(|err| err.to_string())?;
        Ok(property
            .value32()
            .and_then(|mut values| values.next())
            .map(|value| value != 0))
    }

    fn outputs(&self, display: &str) -> Result<XOutputs, String> {
        let (connection, root) = connect(display)?;
        let failed = |err: &dyn std::fmt::Display| format!("RandR: {err}");
        let resources = connection
            .randr_get_screen_resources_current(root)
            .map_err(|err| failed(&err))?
            .reply()
            .map_err(|err| failed(&err))?;
        let primary = connection
            .randr_get_output_primary(root)
            .map_err(|err| failed(&err))?
            .reply()
            .map_err(|err| failed(&err))?
            .output;
        let mut outputs = Vec::new();
        let mut primary_name = None;
        for output in &resources.outputs {
            let info = connection
                .randr_get_output_info(*output, resources.config_timestamp)
                .map_err(|err| failed(&err))?
                .reply()
                .map_err(|err| failed(&err))?;
            let name = String::from_utf8_lossy(&info.name).into_owned();
            if *output == primary {
                primary_name = Some(name.clone());
            }
            let mode = if info.crtc == u32::from(AtomEnum::NONE) {
                None
            } else {
                let crtc = connection
                    .randr_get_crtc_info(info.crtc, resources.config_timestamp)
                    .map_err(|err| failed(&err))?
                    .reply()
                    .map_err(|err| failed(&err))?;
                // A CRTC's size is the one on the screen, after any rotation.
                (crtc.width > 0 && crtc.height > 0).then(|| Size {
                    width: u32::from(crtc.width),
                    height: u32::from(crtc.height),
                })
            };
            outputs.push(XOutput {
                name,
                connected: info.connection == randr::Connection::CONNECTED,
                mode,
            });
        }
        Ok(XOutputs {
            primary: primary_name,
            outputs,
        })
    }
}

/// Hyprland, through the socket of its instance.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemHyprland;

impl SystemHyprland {
    /// The sockets an instance may listen on: under `$XDG_RUNTIME_DIR` since Hyprland 0.40, under
    /// `/tmp` before.
    fn sockets(signature: &str, runtime_dir: Option<&Path>) -> Vec<PathBuf> {
        runtime_dir
            .into_iter()
            .chain(std::iter::once(Path::new("/tmp")))
            .map(|root| root.join("hypr").join(signature).join(".socket.sock"))
            .collect()
    }
}

impl Hyprland for SystemHyprland {
    fn focused_monitor(
        &self,
        signature: &str,
        runtime_dir: Option<&Path>,
    ) -> Result<(String, Size), String> {
        let sockets = Self::sockets(signature, runtime_dir);
        let socket = sockets
            .iter()
            .find(|socket| socket.exists())
            .ok_or_else(|| {
                format!(
                    "no socket at {}",
                    sockets
                        .iter()
                        .map(|path| path.display().to_string())
                        .collect::<Vec<_>>()
                        .join(" or ")
                )
            })?;
        let mut stream = UnixStream::connect(socket).map_err(|err| err.to_string())?;
        stream
            .set_read_timeout(Some(PATIENCE))
            .and_then(|()| stream.set_write_timeout(Some(PATIENCE)))
            .map_err(|err| err.to_string())?;
        stream
            .write_all(b"monitors")
            .map_err(|err| err.to_string())?;
        let mut answer = String::new();
        stream
            .read_to_string(&mut answer)
            .map_err(|err| err.to_string())?;
        focused(&answer)
    }
}

/// The focused monitor of Hyprland's plain `monitors` answer, which lists each monitor as
///
/// ```text
/// Monitor DP-1 (ID 0):
///         3440x1440@144.00000 at 0x0
///         ...
///         transform: 0
///         focused: yes
/// ```
///
/// The size is the mode's, turned round when the monitor is rotated a quarter turn.
fn focused(answer: &str) -> Result<(String, Size), String> {
    let mut blocks: Vec<(&str, Vec<&str>)> = Vec::new();
    for line in answer.lines() {
        match line
            .strip_prefix("Monitor ")
            .and_then(|rest| rest.split_once(" (ID"))
        {
            Some((name, _)) => blocks.push((name, Vec::new())),
            None => {
                if let Some((_, lines)) = blocks.last_mut() {
                    lines.push(line.trim());
                }
            }
        }
    }
    let (name, lines) = blocks
        .into_iter()
        .find(|(_, lines)| lines.contains(&"focused: yes"))
        .ok_or("no monitor is focused")?;
    let mode = lines
        .iter()
        .find_map(|line| line.split_once('@')?.0.split_once('x'))
        .and_then(|(width, height)| Some((width.parse::<u32>().ok()?, height.parse::<u32>().ok()?)))
        .ok_or_else(|| format!("the mode of {name} cannot be read"))?;
    let turned = lines
        .iter()
        .find_map(|line| line.strip_prefix("transform: "))
        .and_then(|transform| transform.parse::<u8>().ok())
        // 1, 3, 5 and 7 are the quarter turns (the odd ones, flipped or not).
        .is_some_and(|transform| transform % 2 == 1);
    let (width, height) = if turned { (mode.1, mode.0) } else { mode };
    Ok((name.to_owned(), Size { width, height }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO: &str = "Monitor HDMI-A-1 (ID 1):\n\t1920x1080@60.00000 at 3440x0\n\tdescription: A TV\n\ttransform: 0\n\tfocused: no\n\nMonitor DP-1 (ID 0):\n\t3440x1440@143.97200 at 0x0\n\tdescription: A monitor\n\ttransform: 0\n\tfocused: yes\n\n";

    #[test]
    fn the_focused_monitor_of_the_plain_answer_gives_its_mode() {
        let (name, size) = focused(TWO).expect("a focused monitor");

        assert_eq!(name, "DP-1");
        assert_eq!(
            size,
            Size {
                width: 3440,
                height: 1440
            }
        );
    }

    #[test]
    fn a_monitor_turned_a_quarter_turn_has_its_sides_swapped() {
        let answer = TWO.replace(
            "transform: 0\n\tfocused: yes",
            "transform: 1\n\tfocused: yes",
        );

        assert_eq!(
            focused(&answer).expect("focused").1,
            Size {
                width: 1440,
                height: 3440
            }
        );
    }

    #[test]
    fn an_answer_with_no_focused_monitor_is_refused() {
        assert!(focused("Monitor DP-1 (ID 0):\n\t1920x1080@60.0 at 0x0\n\tfocused: no\n").is_err());
        assert!(focused("").is_err());
    }

    #[test]
    fn the_sockets_are_under_the_runtime_dir_then_tmp() {
        assert_eq!(
            SystemHyprland::sockets("abc", Some(Path::new("/run/user/1000"))),
            [
                PathBuf::from("/run/user/1000/hypr/abc/.socket.sock"),
                PathBuf::from("/tmp/hypr/abc/.socket.sock")
            ]
        );
    }
}
