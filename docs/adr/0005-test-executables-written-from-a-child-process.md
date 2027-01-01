# 5. Test executables are written from a child process, by a dev-only crate

Status: accepted

## Context

Many tests write a fake script (a hook, a notifier, a `flatpak`, an AppImage, an emulator) and
then have production code run it. Written in-process, the file holds a write handle until it is
closed. A `fork` on another test thread inherits that handle until its child execs, and an exec
of the script during that window fails with "text file busy" (ETXTBSY). CI hit this once on
#114. Per-file locks only serialise the tests of one binary. They cannot protect the core
library's unit tests, where AppImage extraction shares a binary with hook, notify and sandbox
tests that also spawn. A retry on ETXTBSY works only where the test itself calls exec, and here
the exec happens inside production code.

In a throwaway program (8 threads, 2400 write-then-run scripts per round), in-process writes
gave 65–77 ETXTBSY failures per round and child-process writes gave none, over four rounds (#115).

## Decision

- **Every executable that test code writes goes through `emukeep_testkit::write_executable`.**
  It pipes the bytes to `/bin/sh -c 'cat > "$1" && chmod 755 "$1"'`, so the test process never
  holds a handle a fork could inherit. Stubs that may never run go through it too, so no one has
  to prove which ones run.
- **No locks or retries for this race.** The per-file `TURN` locks and the AppImage tests'
  `retry_while_busy` are gone, and those tests run in parallel again. If "text file busy" comes
  back, some test is writing an executable in-process. The fix is to move that test to the
  helper, not to add a lock.
- **Folder permission changes have their own helpers** (`close_folder`, `lock_folder`, `reopen_folder`). They are
  separate from the executable writer, so setting a mode for a folder never looks like writing a
  script.
- **A source scan enforces it.** A test in the testkit fails when any `tests/` tree,
  `src/**/tests*` file or `*_tests.rs` module sets an executable mode outside the testkit.
- **The helpers are a dev-only crate, `emukeep-testkit`, not a feature-gated module of
  `emukeep-core`.** Production code cannot reach `write_executable`. The workspace scan also runs
  from a crate outside the ones it scans. A test fails if any crate names the testkit outside
  `[dev-dependencies]`.

## Consequences

- Each written executable costs one `/bin/sh` spawn, and a test cannot write a script with
  `fs::write` + `set_permissions` without the scan refusing it.
- Production writes of executables (fetching a candidate, promoting a build) keep in-process
  writes. They close the file before anything runs it, and nothing forks concurrently with them.
- Copying an executable in a test has the same race as writing one, so a test that needs a program under
  another name links it (`running` in `crates/emukeep/tests/launch.rs` symlinks `sleep`).
- The scan sees only modes set through the permissions API. Running `chmod` or copying an executable
  gets past it.
