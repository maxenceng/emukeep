//! SIGINT and SIGTERM caught only for a while: a first run in the middle of `apply` or `launch`,
//! which otherwise end on them as any program does.
//!
//! A handler cannot be taken back to what it was, so one pair of handlers stays for the process:
//! a flag while something is caught, and the signal's own effect afterwards.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use signal_hook::consts::{SIGINT, SIGTERM};

struct Handlers {
    came: Arc<AtomicBool>,
    /// Whether a signal has its own effect, which ends the process.
    ends: Arc<AtomicBool>,
}

static HANDLERS: Mutex<Option<Handlers>> = Mutex::new(None);

fn handlers() -> std::sync::MutexGuard<'static, Option<Handlers>> {
    HANDLERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// SIGINT and SIGTERM caught until this is dropped, after which they end the process again.
pub struct Passing(Arc<AtomicBool>);

impl Passing {
    /// Catches both signals. The reason, when one cannot be caught.
    pub fn catch() -> Result<Self, String> {
        let mut held = handlers();
        if held.is_none() {
            let came = Arc::new(AtomicBool::new(false));
            let ends = Arc::new(AtomicBool::new(false));
            for signal in [SIGINT, SIGTERM] {
                signal_hook::flag::register_conditional_default(signal, Arc::clone(&ends))
                    .and_then(|_| signal_hook::flag::register(signal, Arc::clone(&came)))
                    .map_err(|err| format!("signal {signal} cannot be caught: {err}"))?;
            }
            *held = Some(Handlers { came, ends });
        }
        let Some(handlers) = held.as_ref() else {
            return Err("the signals cannot be caught".to_owned());
        };
        handlers.came.store(false, Ordering::Relaxed);
        handlers.ends.store(false, Ordering::Relaxed);
        Ok(Self(Arc::clone(&handlers.came)))
    }

    /// Whether one came since they were caught.
    pub fn came(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

impl Drop for Passing {
    fn drop(&mut self) {
        if let Some(handlers) = handlers().as_ref() {
            handlers.ends.store(true, Ordering::Relaxed);
        }
    }
}

/// Stops the signals ending the process, for a caller that registers handlers of its own next,
/// such as `launch` passing them on to the emulator: they would otherwise never reach it.
pub fn hand_back_signals() {
    if let Some(handlers) = handlers().as_ref() {
        handlers.ends.store(false, Ordering::Relaxed);
    }
}
