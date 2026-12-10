# Context map

The parts of emukeep, the work each owns, and what each needs from the others. A build ticket's
`context:` label names one of these; a ticket that spans several is labelled `cross-context`.

## Contexts

| Context | Owns | Uses |
|---|---|---|
| `intent` | The intent dir: finding it, loading `emukeep.toml`, `emulators/*.toml` and `files/`, and refusing conflicting entries before anything is written. | `adapters`, through the `TargetCatalog` port it declares and the adapters implement, to learn which targets exist and which native keys a semantic entry writes. |
| `adapters` | One adapter per target (emulator, frontend, generic file): detecting installs, config codecs that round-trip byte-identically, per-game files, version data tables. | `intent`: its `NativeKey` and `Value` are the words a codec is addressed in, and its `TargetCatalog` port is what the adapters implement. |
| `apply` | Writing the intent into each target's configs (`apply`), and removing redundant per-game overrides (`prune`). | `intent`, `adapters`. |
| `controllers` | Physical pad identity through SDL3, drifted and stale bindings (`pads`), layouts and hotkey sets. | `intent`, `adapters`. |
| `display` | Detecting the display and GPU and matching a display profile. | `intent`. |
| `launch` | The launch wrapper: applying the matched profile, layouts and drift fixes, then starting the emulator. | `apply`, `controllers`, `display`. |
| `update` | `check-update` probes on a scratch config, `update` and rollback, Flatpak candidates. | `intent`, `adapters`. |
| `import` | Watch folders and `import`, external tool detection, `merge-discs`. | `adapters`. |
| `doctor` | What each feature needs, checked before it is used, and `emukeep doctor`. | Every other context. |
