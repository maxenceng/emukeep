use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub unset: Vec<String>,
    pub dir: PathBuf,
    pub display: Display,
    pub flatpak_app: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Display {
    Nested,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Exit {
    pub code: Option<i32>,
}

pub trait Launcher {
    fn launch(&self, launch: &Launch) -> Result<Box<dyn Running>, String>;

    fn sandbox_env(&self, launch: &Launch, names: &[&str]) -> Result<Vec<Option<String>>, String>;
}

pub trait Running {
    fn exit(&mut self) -> Option<Exit>;

    fn window_up(&mut self) -> bool;

    fn close_window(&mut self) -> bool;

    fn terminate(&mut self);

    fn kill(&mut self);
}

pub trait Watcher {
    fn watch(&self, files: &[PathBuf]) -> Result<Box<dyn Watch>, String>;
}

pub trait Watch {
    fn written(&mut self, within: Duration) -> bool;
}

pub trait Clock {
    fn elapsed(&self) -> Duration;

    fn sleep(&self, time: Duration);
}
