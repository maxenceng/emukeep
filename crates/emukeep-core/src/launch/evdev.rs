//! The joystick evdev nodes: which are pads, and what their buttons do, read as the kernel
//! sends it. No SDL: the quit combo works where SDL3 would not load.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use super::combo::Button;

/// `BTN_SELECT`, which Share (Create, Back) is, and `BTN_START`, which Options (Menu) is.
const BTN_SELECT: usize = 0x13a;
const BTN_START: usize = 0x13b;
const EV_KEY: u16 = 0x01;

/// The size of the kernel's `input_event` on a 64-bit machine: a 16-byte time, then the type,
/// the code and the value.
const EVENT: usize = 24;

/// How often the nodes are looked at for a pad plugged in.
const RESCAN: Duration = Duration::from_secs(2);

/// What a pad did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PadEvent {
    /// A button of the combo went down or up.
    Button {
        pad: String,
        button: Button,
        down: bool,
        at: Instant,
    },
    /// The pad can no longer be read: unplugged.
    Gone(String),
}

/// Where the pads' events come from. A seam, so no test needs a real pad.
pub trait Pads {
    /// The events that arrive within `wait`, or none.
    fn next(&mut self, wait: Duration) -> Vec<PadEvent>;
}

/// The evdev nodes of this machine.
pub struct Evdev {
    sys: PathBuf,
    dev: PathBuf,
    tx: Sender<PadEvent>,
    rx: Receiver<PadEvent>,
    known: BTreeSet<String>,
    every: Duration,
    scanned: Option<Instant>,
}

impl Evdev {
    /// The nodes of this machine: `/sys/class/input` says which are pads, `/dev/input` is read.
    pub fn system() -> Self {
        Self::at(Path::new("/sys"), Path::new("/dev/input"))
    }

    /// The nodes under `dev`, of the pads `sys` (laid out like `/sys`) lists.
    pub fn at(sys: &Path, dev: &Path) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            sys: sys.to_owned(),
            dev: dev.to_owned(),
            tx,
            rx,
            known: BTreeSet::new(),
            every: RESCAN,
            scanned: None,
        }
    }

    /// The same, looking for a new pad this often.
    #[must_use]
    pub fn rescanning_every(self, every: Duration) -> Self {
        Self { every, ..self }
    }

    /// Opens each node that is a pad and not read yet, a thread to each: a read of a node blocks
    /// until the pad does something.
    fn rescan(&mut self) {
        self.scanned = Some(Instant::now());
        let Ok(listing) = fs::read_dir(self.sys.join("class/input")) else {
            return;
        };
        for entry in listing.filter_map(Result::ok) {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with("event") || self.known.contains(&name) {
                continue;
            }
            if !is_pad(&entry.path().join("device/capabilities/key")) {
                continue;
            }
            // A node that cannot be opened (not the user's, or gone) is tried again next time.
            let Ok(file) = File::open(self.dev.join(&name)) else {
                continue;
            };
            self.known.insert(name.clone());
            let tx = self.tx.clone();
            std::thread::spawn(move || read(file, &name, &tx));
        }
    }
}

impl Pads for Evdev {
    fn next(&mut self, wait: Duration) -> Vec<PadEvent> {
        if self.scanned.is_none_or(|at| at.elapsed() >= self.every) {
            self.rescan();
        }
        let mut events = Vec::new();
        match self.rx.recv_timeout(wait) {
            Ok(event) => events.push(event),
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return events,
        }
        events.extend(self.rx.try_iter());
        for event in &events {
            // A pad that is plugged in again is a new reader.
            if let PadEvent::Gone(name) = event {
                self.known.remove(name);
            }
        }
        events
    }
}

/// Reads the events of one node until it can be read no more.
fn read(mut file: File, name: &str, tx: &Sender<PadEvent>) {
    let mut record = [0u8; EVENT];
    while file.read_exact(&mut record).is_ok() {
        let (kind, code, value) = (
            u16::from_le_bytes([record[16], record[17]]),
            u16::from_le_bytes([record[18], record[19]]),
            i32::from_le_bytes([record[20], record[21], record[22], record[23]]),
        );
        let button = match usize::from(code) {
            _ if kind != EV_KEY => continue,
            BTN_SELECT => Button::Share,
            BTN_START => Button::Options,
            _ => continue,
        };
        // 2 is a key held and repeating, which is no change.
        if value == 2 {
            continue;
        }
        let event = PadEvent::Button {
            pad: name.to_owned(),
            button,
            down: value != 0,
            at: Instant::now(),
        };
        if tx.send(event).is_err() {
            return;
        }
    }
    let _ = tx.send(PadEvent::Gone(name.to_owned()));
}

/// Whether the key bitmap in `file` (`capabilities/key`: words of hex, the most significant
/// first, as the kernel prints a bitmap) has both `BTN_SELECT` and `BTN_START`.
fn is_pad(file: &Path) -> bool {
    let Ok(text) = fs::read_to_string(file) else {
        return false;
    };
    let words: Vec<u64> = text
        .split_whitespace()
        .filter_map(|word| u64::from_str_radix(word, 16).ok())
        .collect();
    let has = |bit: usize| {
        words
            .len()
            .checked_sub(bit / 64 + 1)
            .and_then(|at| words.get(at))
            .is_some_and(|word| word >> (bit % 64) & 1 == 1)
    };
    has(BTN_SELECT) && has(BTN_START)
}
