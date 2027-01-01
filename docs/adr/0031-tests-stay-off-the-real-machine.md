# 31. Tests stay off the real machine, and the combination tests say what they assume

Status: accepted

## Context

emukeep reads and writes the configs of installed emulators, starts them, and asks the machine for
its processes, pads, display and network. A test that reaches any of those can change the user's
files, or pass or fail because of what is installed. The same holds for `apply` over every
combination of settings (#186), which also has to say what it cannot check.

## Decision

### The real machine

- **The home of `make try` has a setting for `prune` to list:** its per-game file repeats a value
  `PCSX2.ini` already holds (`scripts/try-emukeep.sh`).
- **A test of the binary runs it with a cleared environment and a temp `HOME`.** One that looks for
  Flatpaks points `FLATPAK_SYSTEM_DIR` into that home, and `apply` tests point `EMUKEEP_SYSFS` at an
  empty folder when the machine must not choose the display profile. Where the network could be
  reached, `HTTPS_PROXY` points at a closed port.
- **Emulators, `gamescope`, `flatpak`, `ostree`, `systemctl`, `7z` and AppImage runtimes are
  stand-ins.** No test needs or starts a real one. Library tests fake them behind their ports
  (process list, AppImage runtime, Flatpak, first run, clock, display detection).
- **A stand-in script calls external commands by absolute path.** Under a fixture `PATH` it loses
  `cat` or `mkdir` silently.
- **A process a test declares has a name no other test uses.** The process list is the machine's and
  tests run side by side. Linux cuts a process name at 15 bytes. The names of named adapters cannot
  be made unique, so `crates/emukeep/tests/launch.rs` holds `NAMED_EMULATORS` while one runs: two
  such tests would refuse each other.
- **A fake clock moves only when slept on, and one with a limit panics past it,** so a run that does
  not stop fails instead of hanging the suite.

### The docs

- **A `toml` block of `docs/intent.md`, `docs/emudeck.md` or `docs/update.md` whose first line is
  `# emukeep.toml` or `# emulators/<name>.toml` is loaded by `tests/docs_intents.rs`.** The blocks under one
  `##` heading are one intent dir. A block without that first line is not checked.
- **The docs test asks an install in a fixture home which files its emulator has,** as loading an intent
  takes any file name (`tests/docs_intents.rs`).
- **What no adapter reports is kept by hand in the README's tables:** which system `import` hands to which
  emulator (only that every system has one is checked), the version an emulator was run on, the range of
  versions its settings were read for (only whether there is one is checked), what a frontend's files are
  used for, and the sentences around the tables. The registry lists no names, so a new adapter is added to
  `EMULATORS` or `FRONTENDS` in `tests/docs_support_table.rs`.

### The combination tests (`crates/emukeep-core/tests/apply_combinations`)

- **The files are read by the test's own readers, not emukeep's codecs,** so a codec that loses
  something cannot hide it. A line of an INI file that is no `key = value` is kept as a value, so a
  lost comment shows, and each file's line ends and byte order mark are compared.
- **Completeness is asked of the code where it can be.** Targets come from the registry and the
  README's rows (only the README says a generic target is part of v1). What a target supports is
  asked of its catalog and adapter, and for content by applying a name that is not there. Only a
  reason listed in `NO_SUCH_CONTENT` counts as "no such thing", so a new reason asks for a case
  instead of hiding one.
- **Three things are listed or assumed by hand,** in `complete.rs`. No adapter says which keys are
  plug keys (`PLUG_KEYS`). Nothing says a key can be unset, so a target that takes native entries
  needs an `unset` kind or a refusal of one. Nothing says which keys two kinds would share.
- **A combination is expected to write what its kinds write one at a time,** a later kind of the
  table over an earlier one. An expected value says who wins where two kinds meet, and of two for
  one key the last listed wins.
- **A step that adds settings must give what the new intent gives on the untouched home.** A step
  that removes one keeps the value it left (only `unset` removes a key), unless the new intent
  writes that key or the table lists the value as one a layout leaves alone (`kept`).
- **A home is restored with the folders an apply made removed,** so the next apply does not find
  them.
- **One target runs at a time, with `RUST_TEST_THREADS` workers,** else one per CPU. libtest runs
  the targets side by side and each would start workers of its own.
- **A known failure is listed in `known.rs`, as narrow as the defect is known to be.** An unlisted
  failure fails the test, and so does a listed case that passes.

### What some fixtures and counts stand for

- **An interruption test counts how often the code asks whether to stop.** The PS3 and PS4 importers ask
  once before each thing they import, the PS4 one also after a move, and a copy asks before each piece.
  `merge-discs` asks once for the system, once before each set and once before each step
  (`tests/import_ps3_interrupt.rs`, `import_ps4_interrupt.rs`, `import_safety.rs`).
- **`a_move_across_drives_is_copied_back` crosses drives only where `/tmp` is a tmpfs,** as on most
  desktops. Elsewhere it passes on one drive. Its two folders are the system's temporary one and one beside
  the build (`import/undo.rs`).
- **A 241 character game name makes a save fail:** the file can have that name, and the longer name of the
  sibling file a save goes through cannot (`tests/apply_retroarch_content.rs`).
- **A file where a folder belongs stands for a folder that cannot be listed,** as it fails for any user who
  runs the test (`tests/apply_ryubing_content.rs`).
- **`Jet Set.opt` is the file made unsavable because it is the last of the games' files to be saved,** so
  the others were already written (`tests/apply_retroarch_games.rs`).
- **Each format needs a fixture from every source that can have one** (`tests/codec_fixtures.rs`). JSON is
  required from EmuDeck only: the author's machine has no Ryubing config. A shell file is not required from
  EmuDeck, whose own settings are written by its app and not shipped. A game's Qt-INI file is not required
  at all, as the `QtIni` fixtures cover it.
- **`detect` counts as the display's detection only as a path,** as the word alone is common: the adapters
  detect installs (`tests/context_dependencies.rs`).
- **Equal file contents share one allocation in the combination tests,** as a run reads the same few files
  many thousands of times (`tests/apply_combinations/state.rs`).

## Consequences

- What the combination tests assume: every target is admitted by the gate, no process runs, no
  first run happens, only the `default` display profile is matched with nothing detected, and a
  second pad is connected only for the combinations that take one.
- The second apply of a step is skipped when the first one leaves a home already checked to be
  unchanged by a second apply.
- Nothing here checks a real emulator's behaviour. [ADR 32](0032-the-real-emulator-check-starts-emulators-only-on-proved-decoy-homes.md)
  covers the check that does.
