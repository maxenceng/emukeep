use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};

pub(super) fn stops() -> Vec<i32> {
    let mut signals = vec![SIGINT, SIGTERM];
    if !hangup_ignored() {
        signals.push(SIGHUP);
    }
    signals
}

fn hangup_ignored() -> bool {
    std::fs::read_to_string("/proc/self/status").is_ok_and(|status| {
        status
            .lines()
            .find_map(|line| line.strip_prefix("SigIgn:"))
            .and_then(|mask| u64::from_str_radix(mask.trim(), 16).ok())
            .is_some_and(|mask| mask & (1 << (SIGHUP - 1)) != 0)
    })
}

struct Handlers {
    came: Arc<AtomicBool>,
    ends: Arc<AtomicBool>,
    hangup_ends: Arc<AtomicBool>,
}

static HANDLERS: Mutex<Option<Handlers>> = Mutex::new(None);

fn handlers() -> std::sync::MutexGuard<'static, Option<Handlers>> {
    HANDLERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub struct Passing(Arc<AtomicBool>);

impl Passing {
    pub fn catch() -> Result<Self, String> {
        let mut held = handlers();
        if held.is_none() {
            let came = Arc::new(AtomicBool::new(false));
            let ends = Arc::new(AtomicBool::new(false));
            let hangup_ends = Arc::new(AtomicBool::new(false));
            for signal in stops() {
                let ends = if signal == SIGHUP {
                    &hangup_ends
                } else {
                    &ends
                };
                signal_hook::flag::register_conditional_default(signal, Arc::clone(ends))
                    .and_then(|_| signal_hook::flag::register(signal, Arc::clone(&came)))
                    .map_err(|err| format!("signal {signal} cannot be caught: {err}"))?;
            }
            *held = Some(Handlers {
                came,
                ends,
                hangup_ends,
            });
        }
        let Some(handlers) = held.as_ref() else {
            return Err("the signals cannot be caught".to_owned());
        };
        handlers.came.store(false, Ordering::Relaxed);
        handlers.ends.store(false, Ordering::Relaxed);
        handlers.hangup_ends.store(false, Ordering::Relaxed);
        Ok(Self(Arc::clone(&handlers.came)))
    }

    pub fn came(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

impl Drop for Passing {
    fn drop(&mut self) {
        if let Some(handlers) = handlers().as_ref() {
            handlers.ends.store(true, Ordering::Relaxed);
            handlers.hangup_ends.store(true, Ordering::Relaxed);
        }
    }
}

pub fn hand_back_signals() {
    if let Some(handlers) = handlers().as_ref() {
        handlers.ends.store(false, Ordering::Relaxed);
    }
}
