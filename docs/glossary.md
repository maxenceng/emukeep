# Glossary

| Term | Meaning |
|---|---|
| **Intent file** | The user's own emulator settings, kept separate from every emulator's config files. emukeep writes it into each config; keys it does not set are left as the emulator or frontend wrote them. |
| **Adapter** | The per-emulator piece that knows one emulator's config format, file locations and controller-id rules, tied to the emulator versions it was tested against. |
| **Stale binding** | A saved controller binding whose stored device id (SDL GUID, Dolphin device string, Ryubing device Id) matches no connected controller in the form that emulator expects. |
| **Pinned key** | A key in the intent file that `prune` must never remove, even when it equals the global value. |
