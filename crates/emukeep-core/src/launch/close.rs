use std::time::Duration;

pub const GRACE: Duration = Duration::from_secs(4);

const POLL: Duration = Duration::from_millis(100);

pub trait Closing {
    fn close_window(&mut self) -> bool;
    fn terminate(&mut self);
    fn kill(&mut self);
    fn running(&mut self) -> bool;
    fn wait(&mut self, time: Duration);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closed {
    Window,
    Terminated,
    Killed,
}

pub fn close(process: &mut dyn Closing) -> Closed {
    if process.close_window() && gone_within(process, GRACE) {
        return Closed::Window;
    }
    if !process.running() {
        return Closed::Window;
    }
    process.terminate();
    if gone_within(process, GRACE) {
        return Closed::Terminated;
    }
    process.kill();
    Closed::Killed
}

fn gone_within(process: &mut dyn Closing, time: Duration) -> bool {
    let mut waited = Duration::ZERO;
    while waited < time {
        if !process.running() {
            return true;
        }
        process.wait(POLL);
        waited += POLL;
    }
    !process.running()
}
