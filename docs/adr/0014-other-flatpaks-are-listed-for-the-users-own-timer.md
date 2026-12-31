# 14. Flatpaks emukeep cannot probe are listed for the user's own timer, and never updated by emukeep

Status: accepted

## Context

emu-update.sh updated every installed Flatpak. `emukeep update` promotes only a build it has probed
([ADR 4](0004-update-promotes-only-a-probed-build.md)), so once that script is gone nothing would
update the others, a browser or a password manager among them. A plain `flatpak update` on a timer
would also update Dolphin, Eden and RetroArch without a probe. ES-DE and Vita3K are not Flatpaks and
have updaters of their own. Settled in #151 and in the review of #177.

## Decision

- **`emukeep update --list-other-flatpaks` prints the apps, and a timer the user installs updates
  them.** The [update docs](../update.md#the-other-flatpaks) give the units. emukeep does not update
  these apps itself: they would be installed without a probe, and most are no emulators. It does not
  install that timer either.
- **An app is left off by whether emukeep can probe its emulator, not by how the last run went.**
  Judged by the last run, a build emukeep held back would be installed by the timer. The check is the
  one that refuses a target in `promote/followed.rs`, so there is no second list to keep in step.
- **A second copy of an emulator the intent names is left off too**, with the reason on stderr:
  emukeep follows another copy, or updates no copy at all. The timer would update it without a probe.
  The user updates it by hand or uninstalls it. A copy emukeep can never promote, such as one from a
  remote other than Flathub, stays listed.
- **When the intent or the installed Flatpaks cannot be read, no app is printed and the exit code is
  1.** The timer then updates nothing; it never falls back to a bare `flatpak update`.
- **ES-DE and Vita3K are left to their own updaters.** Neither has a probe. Both can say at start (seen
  for ES-DE, read from the source for Vita3K)
  that a newer version is out, so emukeep reporting it would repeat them.

## Consequences

- Being left off the list does not mean that emukeep updates the app. With Eden as an AppImage and as
  a Flatpak, emukeep follows the AppImage and has no source to download a new one from, so it updates
  neither. #153 adds that source, and has to land before #49 retires emu-update.sh.
- A user who installs no timer updates these apps by other means, as before.
- EmuDeck turns Vita3K's update check off, so the user has to turn it on, as the docs say.
