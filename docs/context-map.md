# Context map

The parts of emukeep, the work each owns, and what each needs from the others. A build ticket's
`context:` label names one of these; a ticket that spans several is labelled `cross-context`.

## Contexts

| Context | Owns | Uses |
|---|---|---|
| `intent` | The intent dir: finding it, loading `emukeep.toml`, `emulators/*.toml` and `files/`, and refusing conflicting entries before anything is written. | `adapters`, through the `TargetCatalog` port it declares and the adapters implement, to learn which targets exist, whether a target takes native entries at all, which native keys a semantic entry writes, which key a write to a native key is copied to (a mirrored key's twin), whether a per-game entry's game id is a native id of its target, whether a native key can be set for a game of its target (a key the target reads only from its global file cannot), whether enabling content rewrites a native key, whether a target turns content on with presets, and whether it takes content for one game. |
| `adapters` | One adapter per target (emulator, frontend, generic file): detecting installs, config codecs that round-trip byte-identically, per-game files, whether a target runs, version tables, staging native entries in a target's files and saving a staged file safely, placing content files; which SDL an install reads input through (major version, hints, the libSDL3 it ships, its Flatpak app id), and whether the machine is a Steam Deck. | `intent`: its `NativeKey` and `Value` are the words a codec is addressed in; its `Target` (with a generic target's paths, process and content dir), `NativeEntry` and content are what an adapter acts on; its `TargetCatalog` port is what the registry implements. |
| `apply` | Writing the intent into each target's configs (`apply`): deciding what to write, refusing a target that runs, saving what the adapters staged and putting it back when a save or the read-back fails; and removing redundant per-game overrides (`prune`). | `intent`, `adapters`. The checks of `doctor` reach it as an input per target, so it names no `doctor` type. |
| `controllers` | Physical pad identity through SDL3: loading libSDL3 (the one module allowed `unsafe`), listing the connected pads on the host or inside a Flatpak's sandbox, and caching what was listed; drifted and stale bindings (`pads`), layouts and hotkey sets. | `adapters`: an install's SDL source and the `Host` (Steam Deck hardware). `intent` once `pads` reads bindings. |
| `display` | Detecting the display and GPU and matching a display profile. | `intent`. |
| `launch` | The launch wrapper: applying the matched profile, layouts and drift fixes, then starting the emulator. | `apply`, `controllers`, `display`. |
| `update` | `check-update` probes on a scratch config, `update` and rollback, Flatpak candidates. | `intent`, `adapters`. |
| `import` | Watch folders and `import`, external tool detection, `merge-discs`. | `adapters`. |
| `doctor` | What each feature needs, checked before it is used, and `emukeep doctor`. | Every other context. EmuDeck's AutoMap state reaches it as a value the CLI reads from the EmuDeck adapter, so it names no frontend's types. Whether each target's SDL3 loads reaches it the same way, asked of the CLI per target, so it names no `controllers` type. |
