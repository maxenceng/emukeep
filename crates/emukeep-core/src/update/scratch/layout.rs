//! Where a probe's scratch copy of each file goes, and how a path inside a copied config is
//! pointed at the copy.
//!
//! The scratch holds a mirror of the user's paths: what is under the user's home is under the
//! scratch's `home`, what is anywhere else is under its `other`, by its whole path. The build is
//! given the mirror of its home and of each folder it keeps things in, so every path it works out
//! for itself is a path of the mirror, and no path of the user's is.

use std::path::{Path, PathBuf};

/// A scratch dir and the user's paths it mirrors.
#[derive(Debug, Clone)]
pub struct Layout {
    root: PathBuf,
    home: PathBuf,
    /// The folders of the user's whose paths, inside a copied config, name something the copy
    /// must use instead: the config, data, cache and state homes, and a Flatpak app's own folder.
    roots: Vec<PathBuf>,
}

impl Layout {
    /// A scratch at `root` for the user whose home is `home`, whose configs may name paths under
    /// any of `roots`.
    pub fn new(root: &Path, home: &Path, roots: &[PathBuf]) -> Self {
        let mut roots = roots.to_vec();
        // The longest first, so a folder inside another is rewritten as itself.
        roots.sort_by_key(|path| std::cmp::Reverse(path.as_os_str().len()));
        roots.dedup();
        Self {
            root: root.to_owned(),
            home: home.to_owned(),
            roots,
        }
    }

    /// The scratch dir.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The home the build is given.
    pub fn home(&self) -> PathBuf {
        self.root.join("home")
    }

    /// Where the copy of the user's `real` path is.
    pub fn of(&self, real: &Path) -> PathBuf {
        match real.strip_prefix(&self.home) {
            Ok(inside) => self.root.join("home").join(inside),
            Err(_) => {
                let relative = real.strip_prefix("/").unwrap_or(real);
                self.root.join("other").join(relative)
            }
        }
    }

    /// `text` with each path under one of the user's folders pointed at its copy. A path is told
    /// from a longer name by what is around it: `/x/.config` is not `/x/.config2`.
    pub fn rewrite(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        'scan: while at < text.len() {
            // `at` is always on a character boundary: only whole characters are copied.
            let rest = &text[at..];
            let before_ok = text[..at]
                .chars()
                .next_back()
                .is_none_or(|c| !is_name_char(c));
            if before_ok {
                for root in &self.roots {
                    let Some(root_text) = root.to_str() else {
                        continue;
                    };
                    let Some(after) = rest.strip_prefix(root_text) else {
                        continue;
                    };
                    if after.chars().next().is_some_and(is_name_char) {
                        continue;
                    }
                    let copy = self.of(root);
                    out.push_str(&copy.to_string_lossy());
                    at += root_text.len();
                    continue 'scan;
                }
            }
            let c = rest.chars().next().expect("at is inside the text");
            out.push(c);
            at += c.len_utf8();
        }
        out
    }
}

/// A character a longer name or path component is made of.
fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> Layout {
        Layout::new(
            Path::new("/home/u/.cache/emukeep/scratch/run"),
            Path::new("/home/u"),
            &[
                PathBuf::from("/home/u/.config"),
                PathBuf::from("/home/u/.local/share"),
                PathBuf::from("/mnt/sd/xdg"),
            ],
        )
    }

    #[test]
    fn a_path_under_the_home_is_mirrored_under_home_and_any_other_under_other() {
        let layout = layout();

        assert_eq!(
            layout.of(Path::new("/home/u/.config/eden/qt-config.ini")),
            Path::new("/home/u/.cache/emukeep/scratch/run/home/.config/eden/qt-config.ini")
        );
        assert_eq!(
            layout.of(Path::new("/mnt/sd/xdg/eden/qt-config.ini")),
            Path::new("/home/u/.cache/emukeep/scratch/run/other/mnt/sd/xdg/eden/qt-config.ini")
        );
        assert_eq!(
            layout.home(),
            Path::new("/home/u/.cache/emukeep/scratch/run/home")
        );
    }

    #[test]
    fn a_path_the_user_has_under_a_config_or_data_folder_is_pointed_at_the_copy() {
        let text = "[Paths]\nmlc=/home/u/.local/share/Cemu/mlc01\nlog = \"/home/u/.config/Cemu/log.txt\"\n";

        let rewritten = layout().rewrite(text);

        assert_eq!(
            rewritten,
            "[Paths]\nmlc=/home/u/.cache/emukeep/scratch/run/home/.local/share/Cemu/mlc01\nlog = \"/home/u/.cache/emukeep/scratch/run/home/.config/Cemu/log.txt\"\n"
        );
    }

    #[test]
    fn a_path_outside_those_folders_is_left_as_the_user_has_it() {
        let text = "roms=/home/u/Emulation/roms\nsd=/run/media/u/sd\nother=/home/u/.configs/x\n";

        assert_eq!(layout().rewrite(text), text);
    }

    #[test]
    fn a_folder_is_told_from_a_longer_name_it_starts_and_from_one_it_ends() {
        let text = "a=/home/u/.config2/x b=x/home/u/.config/y c=/home/u/.config";

        assert_eq!(
            layout().rewrite(text),
            "a=/home/u/.config2/x b=x/home/u/.config/y c=/home/u/.cache/emukeep/scratch/run/home/.config"
        );
    }

    #[test]
    fn a_folder_elsewhere_that_an_xdg_variable_names_is_pointed_at_the_copy_too() {
        assert_eq!(
            layout().rewrite("data=/mnt/sd/xdg/eden;"),
            "data=/home/u/.cache/emukeep/scratch/run/other/mnt/sd/xdg/eden;"
        );
    }

    #[test]
    fn text_with_multibyte_characters_is_kept_whole() {
        let text = "名前=/home/u/.config/ゲーム\n";

        assert_eq!(
            layout().rewrite(text),
            "名前=/home/u/.cache/emukeep/scratch/run/home/.config/ゲーム\n"
        );
    }
}
