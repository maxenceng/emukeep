# 33. Code and config carry no comment

Status: accepted

## Context

About 11,400 lines of emukeep were comments. Nothing keeps a comment in step with the code, and several
had gone stale. Some held the only record of a reason.

## Decision

- **No file but a test fixture holds a comment,** documentation comments included. What a tool reads
  stays: a lint exception with its reason, and the `##` help of a `make` target. `tests/fixtures/` is
  left out, as its files are copies of emulator files compared byte for byte.
- **A reason goes where it is kept up to date:** a name or a test, an ADR for a decision,
  `docs/research/` for a fact about an emulator or a tool, or the ticket for a known limit or a bug.
- **`make check-comments` fails on a comment, and is part of `make verify`,** the check required on
  `main`. `scripts/check-comments.py` is an unchanged copy of the script of the `ddd-workflow` plugin
  3.19.0, not a Rust rewrite, so that there is one version to keep.
- **The whole tree is read, not only the files changed since `main`.** `scripts/check-no-comments.sh`
  gives the script every file git knows or would add, so CI needs no git history and a comment fails
  before its commit.

## Consequences

- `make verify` needs `python3` as well as the pinned Rust.
- A kind of file the script does not know, such as `.gitignore`, is not read.
