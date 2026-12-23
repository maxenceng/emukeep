//! The close request sent over a real X server: gamescope's headless one, which the probe uses.
//! Ignored by default, as it needs gamescope with `--backend headless`; run it with
//! `cargo test --release --test x11_close -- --ignored`. A release build is where the request
//! went missing: it dropped the connection the moment the request was written.

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::process::CommandExt as _;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use emukeep_core::x11::{SystemWindows, Windows};
use rustix::process::{Pid, Signal, kill_process_group};
use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, CreateWindowAux, MapState, PropMode, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

/// gamescope's headless display, killed with what runs on it when dropped.
struct Nested {
    child: Child,
    display: String,
}

impl Nested {
    fn start() -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        let file = dir.path().join("display");
        let child = Command::new("gamescope")
            .args(["--backend", "headless", "-W", "640", "-H", "480", "--"])
            .args([
                "/bin/sh",
                "-c",
                "echo \"$DISPLAY\" > \"$1\"; exec sleep 60",
                "sh",
            ])
            .arg(&file)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .expect("gamescope runs");
        let began = Instant::now();
        let display = loop {
            if let Ok(text) = fs::read_to_string(&file)
                && !text.trim().is_empty()
            {
                break text.trim().to_owned();
            }
            assert!(began.elapsed() < Duration::from_secs(15), "no display");
            std::thread::sleep(Duration::from_millis(50));
        };
        Self { child, display }
    }
}

impl Drop for Nested {
    fn drop(&mut self) {
        if let Some(pid) = i32::try_from(self.child.id()).ok().and_then(Pid::from_raw) {
            let _ = kill_process_group(pid, Signal::KILL);
        }
        let _ = self.child.wait();
    }
}

#[test]
#[ignore = "needs gamescope with --backend headless"]
fn every_close_request_reaches_the_window_before_the_connection_is_dropped() {
    let nested = Nested::start();
    let (client, screen) = RustConnection::connect(Some(&nested.display)).expect("connects");
    let root = client.setup().roots[screen].root;
    let atom = |name: &[u8]| {
        client
            .intern_atom(false, name)
            .unwrap()
            .reply()
            .unwrap()
            .atom
    };
    let (protocols, delete, pid_atom) = (
        atom(b"WM_PROTOCOLS"),
        atom(b"WM_DELETE_WINDOW"),
        atom(b"_NET_WM_PID"),
    );
    let window = client.generate_id().expect("an id");
    client
        .create_window(
            0,
            window,
            root,
            0,
            0,
            320,
            240,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new(),
        )
        .expect("a window");
    client
        .change_property32(
            PropMode::REPLACE,
            window,
            protocols,
            AtomEnum::ATOM,
            &[delete],
        )
        .expect("protocols");
    client
        .change_property32(
            PropMode::REPLACE,
            window,
            pid_atom,
            AtomEnum::CARDINAL,
            &[std::process::id()],
        )
        .expect("pid");
    client.map_window(window).expect("map");
    client.flush().expect("flush");
    let began = Instant::now();
    while client
        .get_window_attributes(window)
        .unwrap()
        .reply()
        .unwrap()
        .map_state
        != MapState::VIEWABLE
    {
        assert!(began.elapsed() < Duration::from_secs(10), "never mapped");
        std::thread::sleep(Duration::from_millis(20));
    }
    let pids = BTreeSet::from([std::process::id()]);
    let windows = SystemWindows::on_display(nested.display.clone());

    let mut received = 0;
    for _ in 0..20 {
        assert!(windows.close(&pids), "the window is found");
        let began = Instant::now();
        while began.elapsed() < Duration::from_secs(1) {
            match client.poll_for_event().expect("events") {
                Some(Event::ClientMessage(message))
                    if message.window == window && message.data.as_data32()[0] == delete =>
                {
                    received += 1;
                    break;
                }
                Some(_) => {}
                None => std::thread::sleep(Duration::from_millis(5)),
            }
        }
    }

    assert_eq!(received, 20, "close requests that reached the window");
}
