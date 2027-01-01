# emukeep

A Rust CLI for Linux desktop and Steam Deck that keeps a user's own emulator settings across
frontend resets, emulator updates and controller changes, and replaces the author's personal
emuscripts setup (`~/.local/share/emucfg`).

## What this is

*What it does*: the user's settings live in an **intent dir** (TOML), separate from every
emulator's config. emukeep writes them into each emulator's own format (`apply`), keeps
controller bindings pointing at the pad actually connected (`pads`), picks resolution and
controller layouts per display and pad at launch (`launch`), tests a new emulator build against a
copy of the config before updating (`check-update`, `update`), cleans redundant per-game
overrides (`prune`), imports games and merges multi-disc sets for ES-DE (`import`,
`merge-discs`), and reports what each feature needs before it is used (`doctor`).

*Who uses it*: people running standalone emulators under EmuDeck / ES-DE on Linux or a Steam
Deck, starting with the author.

*v1 targets*: Cemu, Eden, Dolphin, RetroArch, Azahar, PCSX2, DuckStation, Ryubing (full
adapters), RPCS3 and shadPS4 (adapters for their patches and declared files); PPSSPP, PrimeHack
(generic file adapter); EmuDeck and ES-DE
(frontend adapters).

*Out of scope*: RetroDECK, a Decky plugin or Game Mode UI, Android, Windows.

*What stage it is at*: built, not yet v1: gaps remain for some emulators and for several pads
(phase 9), and the author's own setup is not moved to it yet. Every design decision is a closed
issue under map #1. What is left is in [docs/roadmap.md](docs/roadmap.md).

## Commands

- `make docs`: build the docs site strictly (a broken link or anchor fails)
- `make docs-serve`: serve the docs locally with reload
- `make build`: build every crate (debug)
- `make test`: run every test
- `make fmt`: format the code (rewrites files)
- `make lint`: fail on a format diff or a clippy warning
- `make release`: build the glibc 2.31 binary with cargo-zigbuild (needs zig and cargo-zigbuild)
- `make smoke`: run that binary on `debian:bullseye` (needs docker)
- `make check-real`: by hand, `doctor` and `apply` on the emulators installed here, on decoy
  homes (`TARGETS="cemu ryubing=/path"`); starts real emulators, so not part of `verify` or `ci`
- `make check-real-test`: by hand, the same check passing and failing on stand-ins
- `make try ARGS="apply --dry-run"`: run any command on a throwaway home, away from the real one
  (`FRESH=1` for a new home); [docs/user-actions.md](docs/user-actions.md) lists what to try
- `make check-comments`: fail on a comment in any file but the test fixtures
- `make verify`: toolchain pins, comments, lint, build and test; needs the pinned Rust and `python3`
- `make ci`: `verify`, then `release` and `smoke`: exactly what CI runs

## Decided design

Read the decision's issue before changing anything it settled. The gist:

- **Language** (#7): Rust, one x86_64 glibc binary built on an old glibc; SDL3 is dlopened from
  the emulator's own copy; X11 close helper via x11rb.
- **Intent** (#8): TOML intent dir (`emukeep.toml`, `emulators/<name>.toml`, `files/`). Native
  entries name a logical file / section / key; semantic entries are only display profiles and
  controller layouts; a native and a semantic entry on the same key is refused, except on a
  plug key (where a player is plugged in), where the native one wins (ADR 15). Enum names are
  translated per version; `unset` removes a key; Qt-INI keys get `\default=false`; per-game by
  native id; content files (patches, codes, graphic packs, mods) for every target; everything
  in the intent is pinned.
- **Adapters** (#9): one trait per target, byte-identical round-trip codecs, version knowledge
  (enums, renames, id rules) as compiled-in TOML data shared by `apply` and `check-update`.
- **Pads** (#17, #11): a physical pad is vendor + product (+ serial); another connection is a
  drifted binding fixed silently at launch; no matching pad is a stale binding.
- **Display** (#18): named profiles autodetected per launch, `--profile` override, pinned
  multipliers, docked flag for Switch, profile-scoped native keys for machine-specific values.
- **Layouts** (#21): per emulated system in SDL3 positional names, overridable per family and
  per game; EmuDeck-convention hotkeys; controller-only by default.
- **Launch** (#23), **check-update** (#10), **update** (#25): see their issues.
- **Import** (#54, #56): watch folders and `emukeep import`; external tools (7z, nsz, PS3Dec,
  ps4-pkg-tool) are detected only, never bundled, downloaded or linked; steps the installed
  emulator no longer needs are skipped.
- **Multi-disc** (#55): `merge-discs` only where ES-DE and the active emulator read `.m3u`.
- **Doctor** (#64): every command checks what it needs first; `emukeep doctor` reports it all.

## Defaults

Settled. Act on these rather than asking.

- Design details are decided by the agent, aimed at replacing emuscripts and helping every
  EmuDeck user; scope changes and anything outward-facing go to the user.
- `apply` never runs while the target emulator runs; every codec round-trips untouched files
  byte-identically, and that is tested.
- Nothing writes to a real user config in tests: fixture homes only.
- Work lands on a branch and a PR, never straight to `main`. Check the PR is still open before
  pushing more commits to it; the author merges quickly.
- A decision someone could reverse later without knowing why is recorded on its issue (or an
  ADR once `docs/adr/` exists), in the same change.
- No personal paths (`/home/...`) in the repo: the repo is public.
- Generic Rust guidance (such as the `rust-best-practices` skill) yields to this project where
  they differ. No `TODO(#n)` markers: code names no issue, and `clippy::todo` is denied; an
  unfinished piece goes on its ticket. Lint policy lives in `Cargo.toml` and `clippy.toml`; what a
  lint cannot see (file length, files outside the build, `mockall`) is in the testkit's
  `tests/source_files.rs`.
- No comment in code or config, documentation comments included. A reason goes in a name, a test, an
  ADR (a decision), `docs/research/` (a fact about an emulator or a tool) or the ticket.

## Where to look

- [docs/roadmap.md](docs/roadmap.md): phases, order and what to pick next
- GitHub map #1: every decision, with its resolution; driven by `/ddd-workflow:wayfinder 1`
- GitHub issues #26 onwards: build tickets; driven by `/ticket refine` then `/ticket start`
- [docs/glossary.md](docs/glossary.md): the words the code and docs use
- [docs/use-case.md](docs/use-case.md): the problem, evidence and acceptance criteria
- [docs/research/](docs/research/2-flatpak-candidate-scratch-config.md): what was read before each decision
- The author's emuscripts (`~/.local/share/emucfg`, private): the behaviour being replaced;
  read it, never copy personal values into this repo
