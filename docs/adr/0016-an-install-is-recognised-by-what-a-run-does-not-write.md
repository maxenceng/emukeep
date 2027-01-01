# 16. An install is recognised by what a run does not write, and read without starting it

Status: accepted

## Context

An adapter hands out an `Install` and is later asked about it again. Its `files` list what is on
disk, such as input profiles, and a run that saves a new one changes that list under the install it
was given. Every command also needs an install's version, and starting an emulator to ask for it
would run it against the user's config.

## Decision

- **An install is its kind and its settings file** (`find` and `Located` in `adapters/locate.rs`),
  not its whole list of files.
- **AppImages share one data root, so version and start command break a tie.** They are read only
  when more than one location has the same settings file, as reading a version runs the AppImage's
  runtime.
- **An AppImage is read through its own runtime** (`adapters/appimage.rs`): `--appimage-extract
  <pattern>` unpacks the matching files into `squashfs-root` under the current folder and exits,
  whatever the app inside is. A squashfs reader was rejected as a heavy dependency, and asking the
  emulator's binary for its version would start it. The runtime makes `squashfs-root` only when
  something matched. `AppImageRuntime` is a seam, so that no test needs a real AppImage.
- **Extraction is capped at 600 s** (`EXTRACT_WAIT`), far past what a large image needs off a slow SD
  card: the cap only ends an image that will never answer. `RemembersImages` unpacks each image and
  pattern once, as every run of it takes tens of milliseconds.
- **A version comes from the AppStream metainfo file or from the binary's text**
  (`adapters/metainfo.rs`, `adapters/binary_version.rs`), never from starting the emulator. A binary
  that holds two different releases gives no version, rather than a guess. Which one is read depends on
  the emulator (each adapter's `installs.rs`):

  | Emulator | AppImage | Flatpak | Native build |
  |---|---|---|---|
  | Cemu, Ryubing | binary | metainfo | binary, as Cemu's metainfo is stale |
  | RetroArch | binary | metainfo, then binary | binary |
  | Azahar | binary | metainfo, then binary | metainfo, then binary |
  | DuckStation | binary | metainfo | metainfo, then binary |
  | Eden | metainfo, then binary | metainfo | metainfo, then binary |
  | PCSX2 | metainfo | metainfo | metainfo |
  | Dolphin | none is published | metainfo | metainfo |

  A native
  install shares its metainfo folder with every other app, so only `<app_id>.metainfo.xml` and
  `<app_id>.appdata.xml` are read there.
- **In a binary, only one release's name counts.** A build writes its name and version as one string
  literal ending in a NUL: Eden's `BUILD_FULLNAME` (written into `scm_rev.cpp` by
  `CMakeModules/GenerateSCMRev.cmake`, `Eden v0.2.1 ` with the trailing space for a release tag) and
  Cemu's `BUILD_VERSION_WITH_NAME_STRING`. Text glued to its front that is printable means it is not
  the name. Binary data may precede it: Eden 0.2.1's official AppImage puts the name right after a
  table of addresses, with no NUL between. A dev or nightly Eden holds a commit hash and a branch
  (`Eden Nightly 3c303d6a1b-master `), which is no version. With no prefix, as for Azahar (`2127.1.1`), `BuildName::accepts` checks the shape,
  since many libraries hold a bare version string too.
- **A Flatpak's deployment is read from disk** (`adapters/flatpak.rs`). The commit is the one the
  `active` link names, not what `flatpak info` says: a remote ref that moved on a pull is not what
  the app runs. The origin is the first member of the `deploy` file, a GVariant string, so the bytes
  before its first NUL. The user's installation is looked at before the system's, and
  `FLATPAK_SYSTEM_DIR` moves the system one.
- **A libSDL3 inside an AppImage is not looked for** (`adapters/sdl.rs`). It cannot be loaded from
  the squashfs without unpacking it, and an unpacked copy has a new path each time.
- **A native build's metainfo is looked for beside the `bin` folder of the path that was found,** without
  following a link, as that is where a package puts it, wherever the link leads (Azahar, Eden and
  DuckStation, `installs.rs`).
- **No SDL copy is named for a native install,** as its libraries are the system's (`adapters/dolphin`,
  `duckstation` and `eden`, `installs.rs`).
- **An environment variable whose name is not UTF-8 is left out,** as no adapter reads one
  (`adapters/host.rs`).

## Consequences

- Comparing `Install::files` whole would lose the install right after a run saved a new profile.
- Two locations with the same kind, settings file, version and start command are taken as one: the
  first found.
- A binary that yields no version is treated as any install of unknown version
  ([ADR 18](0018-apply-check-update-and-doctor-judge-a-run-by-one-path.md)).
