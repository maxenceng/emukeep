# 30. Dependencies, lints and pins are held to what the release binary needs

Status: accepted

## Context

emukeep ships as one x86_64 binary built against glibc 2.31 with cargo-zigbuild, and it writes the
configs of programs the user plays with. The reasons behind the features, lints and pins of
`Cargo.toml`, `clippy.toml`, the `Makefile`, `mkdocs.yml` and the workflows were comments in those
files.

## Decision

### Dependencies

- **Default features are off where they would add code or a build.** Each one below is chosen for
  what it leaves out.
- **`toml` has `preserve_order`, so display profiles stay in file order.** Its spanned parser
  (`DeTable`) gives the `file:line` of a problem.
- **`toml_edit` is used for its spans only.** `Document::parse` keeps the span of every entry (a
  document that can be edited does not), so a TOML edit splices bytes like the other codecs.
- **`libloading` loads libSDL3 at run time,** the emulator's own copy when it ships one. No SDL is
  linked in.
- **`x11rb` speaks the X protocol in Rust, with no libxcb.** It gives RandR's outputs and sizes,
  gamescope's root atom, and with X-Resource the host pid of the client that owns a window: a
  Flatpak app's own pid is a sandbox one.
- **`rustix` sends signals and watches files with no `unsafe` and no libc binding.** It is free to
  add because `x11rb` already depends on it. Its `fs` feature is
  inotify and `statvfs` (the disk space a candidate download needs), and `event` is the poll that waits on
  the inotify descriptor with a timeout.
- **`signal-hook` catches SIGTERM and SIGINT** (a safe wrapper over `sigaction`), so `launch` can
  pass them to the emulator it stays the parent of.
- **`miniz_oxide` has no default features** (so no SIMD checksum). It reads the deflated entries of
  the zip files emulators ship.
- **`ureq` is blocking, so no async runtime comes with it.** It runs on rustls with the `ring`
  provider and the bundled web roots, with no OpenSSL.
- **`ureq`'s own `rustls` feature stays off.** It brings aws-lc-rs, a much larger C build that is
  harder on cargo-zigbuild against glibc 2.31. With no default features, no gzip or cookie code is
  linked in either.
- **`rustls` is named only to choose the `ring` provider,** which is handed to the `ureq` agent.
- **`sha2` is pure Rust.** It checks a download against the sha256 a GitHub release publishes.
- **The displays are read in the process,** through `x11rb` and Hyprland's socket. No tool such as `xrandr` or
  `hyprctl` is run, so none has to be installed (`display/system.rs`).
- **Dates are worked out in the code,** with Howard Hinnant's algorithm for a civil date from the days since
  1970-01-01 (`civil.rs`, `launch/log.rs`, `update/candidate/time.rs`).
- **`tempfile` is a normal dependency of `emukeep-core`:** AppImages are asked to extract into a
  scratch folder that is removed when dropped.

### Lints

- **`unsafe_code` is `deny`, not `forbid`,** so that the SDL3 FFI (`controllers::sdl3`) can hold the
  one scoped `allow`.
- **Shipped code returns an error that says what failed,** so `unwrap_used`, `expect_used` and
  `panic` warn, and `make lint` fails on a warning. Tests may unwrap: a panic there is the failure
  report.
- **The tests get a clippy pass of their own** (`TEST_ALLOWS` in the `Makefile`). Clippy's
  `allow-*-in-tests` settings miss a helper function in `tests/`, and `disallowed_methods` has no
  such setting. Examples are linted as shipped code, because people copy them.
- **Calls that wait for a child with no limit are disallowed** (`clippy.toml`): a child that hangs
  would hang emukeep. A call that cannot wait long, such as one on a child already killed, carries
  `#[expect(clippy::disallowed_methods, reason = "...")]`. `capped::output` reads the output while the child
  runs, as one that fills a pipe would otherwise never end.
- **What a lint cannot see is a test,** `crates/emukeep-testkit/tests/source_files.rs`: a file over
  1000 lines, a file no `mod` line reaches (the compiler drops it without a word, its tests
  included), and a crate that depends on `mockall`. It reads only the sources and `Cargo.lock`, so
  it can be copied into another project.
- **Who depends on `mockall` is read from `Cargo.lock`.** A package with no `source` is a workspace member
  or a local path dependency, and its `dependencies` hold the renamed, dev, build and target-specific ones
  too. `--locked` builds keep the file current.

### Pins

- **`rust-toolchain.toml` and `rust-version` name the same exact version,** and `make check-pins`
  fails when they differ.
- **The release floor is glibc 2.31, checked on `debian:bullseye` pinned by tag and digest** (the
  `Makefile`). The zig and cargo-zigbuild versions are pinned in
  `.github/actions/release-tools/action.yml`.
  `BULLSEYE_IMAGE=<image> scripts/smoke-glibc-floor.sh <binary>` runs `<binary> --version` on that image: a
  binary that needs a newer glibc symbol fails to start there. It tests the binary passed in, never one
  installed on the machine.
- **Zensical is pinned to an exact version.** It is 0.x and ignores an unknown plugin silently, so a
  bump is a deliberate edit. This and the `mkdocs.yml` choices below come from the claude-tools spring-ddd
  template (its ADRs 0019 and 0021).
- **`mkdocs.yml` uses no plugin, only settings Zensical reads or skips harmlessly,** so MkDocs 1.x
  stays a fallback. `validation` is for MkDocs alone (Zensical checks links and anchors by default).
  The theme has a `name` and `material/` icons because MkDocs needs a theme name and Material lacks
  Lucide. It is dark first.

### Workflows

- **Workflows are read-only by default,** and only the job that publishes or deploys widens its own
  permissions.
- **No build output is cached,** so a CI failure reproduces locally. The dependency download is
  small enough to need no cache yet.
- **A release checks its tag before anything is built,** and refuses a pre-release tag, which would
  be published as the latest release. `scripts/check-release-version.sh <tag>` passes only an exact
  `vX.Y.Z` that equals the `Cargo.toml` version.
- **A release runs `make verify` itself** rather than trusting that the tagged commit passed CI.

## Consequences

- Turning default features back on for `ureq`, or using its `rustls` feature, adds aws-lc-rs to the
  release build.
- `source_files.rs` follows `mod` lines from the crate roots Cargo finds by itself. A project that
  builds a file another way (`include!`, a `path` in `Cargo.toml`) has to teach `is_crate_root`.
