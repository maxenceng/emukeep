# emukeep

Keep your own emulator settings across frontend resets, emulator updates and controller
changes, on Linux desktop and Steam Deck. What works for which emulator, and how to install it, is in
the [README](https://github.com/maxenceng/emukeep#supported-emulators).

- [The intent dir](intent.md): every table and key you can write, with examples
- [Coming from EmuDeck](emudeck.md): the steps from a working EmuDeck setup to emukeep
- [Roadmap](roadmap.md): the phases from design to v1, and which ticket to pick next
- [Use case](use-case.md): the problem, the evidence, acceptance criteria and the attacks it survived
- [Glossary](glossary.md): the words the code and the docs use
- [Controller layouts and hotkeys](layouts.md): `[layout.*]`, `[hotkeys]` and `players` in the intent
- [First run](first-run.md): how `apply` creates the config of an emulator that was never run, and when it cannot
- [Launching](launch.md): `emukeep launch`, its `[launch]` tables, hooks, the quit combo, launch.log and the ES-DE hook
- [check-update](check-update.md): `emukeep check-update`, what a probe does, what its report and exit codes mean
- [update and rollback](update.md): `emukeep update`, what it updates and in what order, what a failure puts back, `emukeep rollback` and the timer
- [merge-discs](merge-discs.md): `emukeep merge-discs`, which systems and sets it merges, what it moves, renames and repairs, and what a failure puts back
- [prune](prune.md): `emukeep prune`, what it judges for each emulator, what it keeps and why, the backups and the exit codes
- [import](import.md): `emukeep import`, the watch folders, settling, archives, the Trash and the failed folder, the log and the notification, and `--install-watch`
- [Ryubing settings](ryubing.md): what its numbered settings mean, and what emukeep refuses
- [User actions](user-actions.md): what a user can do, and the command that tries each one on a throwaway home
- [Tickets](tickets.md): where the design decisions and build tickets live
- [Research](research/2-flatpak-candidate-scratch-config.md): what was read before each decision, one page per research ticket; the sidebar lists the rest
