# 1. `check-update` exits 3 when nothing was probed

Status: accepted

## Context

`check-update` answers one question: does the intent survive this build. Its exit code is read by
scripts (the update timer that replaces emu-update.sh) that must tell four situations apart:

- every entry was kept;
- an entry was renamed, dropped, reset or changed meaning;
- the probe ran and could not tell (a timeout, a build that exited before writing, no Eden keys);
- the probe was never run because the request itself cannot be probed (a generic target, a
  frontend, Ryubing's Flatpak, a downgrade, a missing check, bad arguments).

`doctor` and `apply` have two exits, 0 and 1. clap's own usage errors exit 2, which would collide
with "inconclusive".

## Decision

`check-update` exits 0 (intact), 1 (affected), 2 (inconclusive) and 3 (refused). Every refusal,
including bad arguments, which are caught before clap can exit 2 on them, goes through the same
report, so `--json` carries its reason too.

A refusal is not an inconclusive: nothing was started, the same request will be refused again, and
a timer should stop retrying it. An inconclusive probe may be worth running again.

## Consequences

- A script treats 0 as go, 1 as read the report, 2 as retry or look, 3 as fix the request.
- `emukeep check-update` is the one command with more than two exits; its documentation says so.
- Any new refusal reason is exit 3, never 2.
- An emulator with no native entries in the intent exits 0, not 3, though no build is started:
  nothing of the intent can be lost, so the update is safe and a timer reading 0 as go is right. A
  refusal is a request that cannot be probed; an empty one has nothing to probe.
