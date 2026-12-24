//! Where each emulator's builds come from, and which of a release's files is the one to probe.

/// A releases API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Api {
    /// `api.github.com/repos/<repo>/releases`.
    GitHub,
    /// A Forgejo's `/api/v1/repos/<repo>/releases`.
    Forgejo(&'static str),
}

/// How a channel is found among a repo's releases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    /// The newest release that is not a prerelease (GitHub's `latest`; Forgejo's first that is not).
    Latest,
    /// The newest release at all.
    Newest,
    /// The release tagged this: a build the project republishes under one tag.
    Tag(&'static str),
}

/// One channel of an emulator.
#[derive(Debug, Clone, Copy)]
pub struct Channel {
    pub name: &'static str,
    pub api: Api,
    pub repo: &'static str,
    pub pick: Pick,
}

/// What an emulator's candidates are: its channels and the file of a release to probe.
#[derive(Debug, Clone)]
pub struct Source {
    pub channels: Vec<Channel>,
    /// Whether an asset is the one to probe (the x86_64 AppImage).
    pub wanted: fn(&str) -> bool,
    /// Whether the release publishes the digest of each asset (GitHub does; Forgejo does not).
    pub digests: bool,
}

const fn github(name: &'static str, repo: &'static str, pick: Pick) -> Channel {
    Channel {
        name,
        api: Api::GitHub,
        repo,
        pick,
    }
}

/// The emulator's source for a program install, or `None` when it has no release to download: a
/// Flatpak's candidate is a Flathub commit, which is not a release's file.
pub fn of(emulator: &str) -> Option<Source> {
    Some(match emulator {
        "cemu" => Source {
            channels: vec![
                github("stable", "cemu-project/Cemu", Pick::Latest),
                github("preview", "cemu-project/Cemu", Pick::Newest),
            ],
            wanted: |name| name.ends_with("x86_64.AppImage"),
            digests: true,
        },
        "azahar" => Source {
            channels: vec![
                github("stable", "azahar-emu/azahar", Pick::Latest),
                github("preview", "azahar-emu/azahar", Pick::Newest),
            ],
            wanted: |name| name == "azahar.AppImage",
            digests: true,
        },
        "pcsx2" => Source {
            channels: vec![
                github("stable", "PCSX2/pcsx2", Pick::Latest),
                github("preview", "PCSX2/pcsx2", Pick::Newest),
            ],
            wanted: |name| name.ends_with("linux-appimage-x64-Qt.AppImage"),
            digests: true,
        },
        "duckstation" => Source {
            channels: vec![
                github("stable", "stenzek/duckstation", Pick::Tag("latest")),
                github("preview", "stenzek/duckstation", Pick::Tag("preview")),
            ],
            wanted: |name| name == "DuckStation-x64.AppImage",
            digests: true,
        },
        "ryubing" => Source {
            channels: vec![
                Channel {
                    name: "stable",
                    api: Api::Forgejo("git.ryujinx.app"),
                    repo: "projects/Ryubing",
                    pick: Pick::Latest,
                },
                Channel {
                    name: "canary",
                    api: Api::Forgejo("git.ryujinx.app"),
                    repo: "Ryubing/Canary",
                    pick: Pick::Latest,
                },
            ],
            wanted: |name| name.ends_with("-x64.AppImage"),
            digests: false,
        },
        _ => return None,
    })
}

/// Whether `emulator` publishes releases a program install is updated from.
pub fn has_release(emulator: &str) -> bool {
    of(emulator).is_some()
}

/// Why the intent's channel `name` for `emulator` cannot be fetched: it is not one the emulator's
/// releases have. `None` for an emulator with no download of its own, whose channel is another
/// source's to judge.
pub fn unknown_channel(emulator: &str, name: &str) -> Option<String> {
    of(emulator)?.channel(name).err()
}

impl Source {
    /// The channel called `name`, or the names there are.
    pub fn channel(&self, name: &str) -> Result<&Channel, String> {
        self.channels
            .iter()
            .find(|channel| channel.name == name)
            .ok_or_else(|| {
                format!(
                    "there is no channel \"{name}\"; the channels are {}",
                    self.channels
                        .iter()
                        .map(|channel| channel.name)
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::of;

    #[test]
    fn each_source_picks_only_its_own_linux_appimage() {
        let pick = |emulator: &str, names: &[&str]| -> Vec<String> {
            let source = of(emulator).expect("a source");
            names
                .iter()
                .filter(|name| (source.wanted)(name))
                .map(|name| (*name).to_owned())
                .collect()
        };
        assert_eq!(
            pick(
                "cemu",
                &["cemu-2.6-ubuntu-22.04-x64.zip", "Cemu-2.6-x86_64.AppImage"]
            ),
            ["Cemu-2.6-x86_64.AppImage"]
        );
        assert_eq!(
            pick(
                "azahar",
                &["azahar-libretro-linux-x86_64-2128.0.zip", "azahar.AppImage"]
            ),
            ["azahar.AppImage"]
        );
        assert_eq!(
            pick(
                "pcsx2",
                &[
                    "pcsx2-v2.9.261-linux-flatpak-x64-Qt.flatpak",
                    "pcsx2-v2.9.261-linux-appimage-x64-Qt.AppImage"
                ]
            ),
            ["pcsx2-v2.9.261-linux-appimage-x64-Qt.AppImage"]
        );
        assert_eq!(
            pick(
                "duckstation",
                &[
                    "DuckStation-arm64.AppImage",
                    "DuckStation-x64-SSE2.AppImage",
                    "DuckStation-x64.AppImage"
                ]
            ),
            ["DuckStation-x64.AppImage"]
        );
        assert_eq!(
            pick(
                "ryubing",
                &[
                    "ryujinx-1.4.0-arm64.AppImage",
                    "ryujinx-1.4.0-x64.AppImage",
                    "ryujinx-1.4.0-linux_x64.tar.gz"
                ]
            ),
            ["ryujinx-1.4.0-x64.AppImage"]
        );
    }

    #[test]
    fn the_emulators_with_no_non_flatpak_source_have_none() {
        for emulator in ["eden", "dolphin", "retroarch"] {
            assert!(of(emulator).is_none(), "{emulator}");
        }
    }

    #[test]
    fn an_unknown_channel_names_the_known_ones() {
        let source = of("ryubing").expect("a source");
        let reason = source.channel("beta").expect_err("no such channel");
        assert!(reason.contains("stable, canary"), "{reason}");
    }
}
