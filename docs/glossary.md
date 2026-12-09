# Glossary

| Term | Meaning |
|---|---|
| **Intent** | The user's own emulator and frontend settings, kept separate from every config file. emukeep writes it into each config; keys it does not set are left as the emulator or frontend wrote them. |
| **Intent dir** | Where the intent lives: `~/.config/emukeep/` unless overridden. `emukeep.toml` (shared: frontends, display profiles, controller layouts), `emulators/<name>.toml` (one emulator each) and `files/` (content files). #8. |
| **Native entry** | An intent entry naming a logical file, section and key in an emulator's or frontend's own format, with the value to hold or `unset`. #8. |
| **Semantic entry** | An intent entry for a cross-emulator concept (display profile #18, controller layout #21) that adapters translate into native keys. A native and a semantic entry may not target the same key. #8. |
| **Logical file** | A config file named as the emulator knows it (`GFX.ini`, `qt-config.ini`); the adapter resolves its real path for the detected install. #8. |
| **Content file** | A non key/value file the intent places or enables: PCSX2 `.pnach` patches, Dolphin Gecko/AR codes, Cemu graphic packs. Kept under `files/`. #8. |
| **Adapter** | The per-target piece (emulator or frontend such as EmuDeck) that knows its config formats, file locations, enum tables and controller-id rules, tied to the versions it was tested against. |
| **Stale binding** | A saved controller binding whose stored device id (SDL GUID, Dolphin device string, Ryubing device Id) matches no connected controller in the form that emulator expects. |
| **Pinned key** | A key `prune` must never remove: every key in the intent is pinned. #8. |
