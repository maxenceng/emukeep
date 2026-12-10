# Glossary

| Term | Meaning |
|---|---|
| **Intent** | The user's own emulator and frontend settings, kept separate from every config file. emukeep writes it into each config; keys it does not set are left as the emulator or frontend wrote them. |
| **Intent dir** | Where the intent lives: `--intent <dir>`, else `EMUKEEP_INTENT`, else `$XDG_CONFIG_HOME/emukeep`, else `~/.config/emukeep`; a missing dir is refused. `emukeep.toml` (shared: frontends, display profiles, controller layouts), `emulators/<name>.toml` (one emulator each) and `files/` (content files). #8. |
| **Native entry** | An intent entry naming a logical file, section and key in an emulator's or frontend's own format, with the value to hold, or `{ unset = true }` for a key that must be absent. #8. |
| **Native id** | The id a target names a game by, which per-game entries use (Dolphin: the 6-character Game ID; its 3-character and revision forms are not accepted). #8. |
| **Scope** | Where an intent entry applies: global, a display profile, or a game (by native id). Per game beats profile and global; one key may not be both global and profile-scoped. #8, #18. |
| **Semantic entry** | An intent entry for a cross-emulator concept (display profile #18, controller layout #21) that adapters translate into native keys. A native and a semantic entry may not target the same key. #8. |
| **Logical file** | A config file named as the emulator knows it (`GFX.ini`, `qt-config.ini`); the adapter resolves its real path for the detected install. #8. |
| **Content file** | A non key/value file the intent places or enables: PCSX2 `.pnach` patches, Dolphin Gecko/AR codes, Cemu graphic packs. Kept under `files/`. Enabling a Dolphin Gecko/AR code may name a code Dolphin already ships in its `Sys` GameSettings, not only one placed from `files/`. #8. |
| **Adapter** | The per-target piece (emulator or frontend such as EmuDeck, ES-DE) that knows its config formats, file locations, enum tables and controller-id rules, tied to the versions it was tested against. #9. |
| **Codec** | Reads one config format and edits values in place, rewriting only the bytes of the entries it changes, so a file with no edits renders byte-identical. Its entries are config entries, not the intent's native or semantic entries. #9. |
| **Version table** | Compiled-in data about an emulator's enums, key renames or id forms, valid for a version range; shared by `apply` and `check-update`. A version no range holds (newer than every range, older, or in a gap) is unknown: native values are still written, translations are refused. #9. |
| **Id rules** | How one install of a target writes controller and game ids. The parts that change with the version are **id forms**, entries of its version table; the adapter builds an install's id rules from the forms that hold its version. #9. |
| **Install** | One copy of a target found on this machine: its kind (AppImage, Flatpak, native, portable, or *declared* for a generic target, which is wherever its `[paths]` say), its version when the adapter can read one, and where each logical file is. #9. |
| **Generic file adapter** | The adapter for any other config file, given as path + format: native entries only, no enums, ids, per-game or probing. A generic target may declare its process (name, Flatpak app id or both, so `apply` can refuse while it runs) and a content dir; content is placed there, never enabled. Covers RPCS3, PPSSPP, shadPS4, PrimeHack. #9. |
| **Target** | An emulator or frontend the intent names. A target is generic when no named adapter knows it, so the generic file adapter handles the files its `[paths]` declares. #8, #9. |
| **Physical pad** | A controller identified by vendor + product (+ serial when SDL reports one). Bus, driver and CRC bytes of its id are connection details. The Deck's built-in pad and Steam's virtual pad are the same physical pad on a Deck. #17. |
| **Drifted binding** | A binding whose id names the same physical pad as a connected one, but on another connection or index. Rewritten silently at launch. #17. |
| **Stale binding** | A binding whose id names no connected physical pad. Reported; `pads --fix --yes` re-points it to the current pad of the same family. #17. |
| **Pinned key** | A key `prune` must never remove: every key in the intent is pinned. #8. |
| **Display profile** | A named set of values matched at launch on device, output size and GPU class: a render target, an aspect, the Switch docked flag and profile-scoped native entries. First match wins; `default` is required. #18. |
| **Render target** | A profile's wanted output (`1440p`, `display`), translated by each adapter into a pinned multiplier or preset. #18. |
| **Layout** | Emulated controls of one system mapped to SDL3 positional elements, shared by every emulator of that system, overridable per controller family and per game. #21. |
| **Hotkey set** | Controller combos for quit, menu, save/load state, slots and fast-forward, written where emulators support them. #21. |
| **Launch wrapper** | `emukeep launch`: applies the display profile, layouts, drift fixes and per-game launch entries, then starts the emulator. #23. |
| **Check** | One requirement of one feature, checked before the feature is used; it is ready, a warning (reported, the feature still runs) or missing (the feature refuses to run). A feature the intent does not use is not checked. #64. |
| **Doctor** | `emukeep doctor`, which reports every check per feature without changing anything (exit 1 when a used feature has a missing check), and the gate each command runs its own checks through first. #64. |
| **Feature** | The commands that share one set of checks, as `doctor` reports them: `apply / prune`, `launch`, `pads`, `check-update / update`, `import`, `merge-discs`. Each command gates on its own feature, so a check only one command needs (SDL3 for `launch` and `pads`) never stops another; a check several features need (a target's install) is listed under each of them. The intent dir check belongs to no feature, since every one needs it. The gate also takes the targets a command acts on: `launch` is stopped only by its own target's checks. #64. |
| **Probe** | One run of a candidate build on a scratch copy of the config, by `check-update`. Its result is intact, affected or inconclusive. #10. |
