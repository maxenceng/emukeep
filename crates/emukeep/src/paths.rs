use std::path::{Path, PathBuf};

pub fn state_root(home: &Path) -> PathBuf {
    xdg("XDG_STATE_HOME", home, ".local/state").join("emukeep")
}

pub fn user_units(home: &Path) -> PathBuf {
    xdg("XDG_CONFIG_HOME", home, ".config").join("systemd/user")
}

fn xdg(name: &str, home: &Path, fallback: &str) -> PathBuf {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(fallback))
}
