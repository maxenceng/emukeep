# How the emulators read and write their config files

Ticket: [#190](https://github.com/maxenceng/emukeep/issues/190). Saved from the code's comments on
2027-01-01, when comments were removed.

A fact here was not checked again against upstream unless it says so. What emukeep's codecs do with
these files is in [ADR 17](../adr/0017-codecs-splice-bytes-and-refuse-what-they-cannot-keep.md).

## Qt-INI (`QSettings`: Eden, Azahar)

- `\` groups keys. `\0` is a NUL byte, `\xHH` a byte, `\\` a backslash.
- `@Variant(...)` holds a serialised `QVariant`: a 4-byte type id, then the value big-endian.
- `key\default=true` marks a value as the default: Qt reads the emulator's default instead of the value
  written. Azahar and Eden save a value equal to their default this way.
- Whether `key\default` comes before or after `key` differs between files and sections.
- A section header is `[Name]` with nothing after it. Comments start with `#` or `;`.

## Eden's per-game `custom/<TITLEID>.ini`

- Each switchable setting is three lines in this order: `key\use_global`, `key\default`, `key`
  (`Config::WriteSettingGeneric`).
- Eden reads the value only when `use_global` is `false` and `default` is not `true`.
- A setting Eden does not write for a game follows the global value. Its unticked box sets
  `use_global=true`.

## Plain INI (Dolphin, PCSX2, DuckStation)

- Comments start with `#` or `;`. A header may have a comment after `]`.
- A file can hold lines that are not `key = value`, such as Dolphin's Gecko codes.
- Dolphin writes booleans as `True`.
- PCSX2 repeats a key to hold several values: `Cross` once for the keyboard and once for the pad, and the
  `Enable` lists of patches.

## RetroArch `.cfg` and core option files

- `key = "value"`, no sections, comments start with `#`.

## EmuDeck `settings.sh`

- `KEY=value` assignments that the launcher scripts source, one word per line, bare or in single or
  double quotes.
- EmuDeck's own `setSetting` appends a new assignment at the end of the file.

## JSON (Ryubing `Config.json`, EmuDeck `settings.json`)

- Hand-edited files can hold trailing commas. What Ryubing accepts and rewrites is in
  [research 6](6-ryubing-config-and-emudeck.md).

## XML (ES-DE, Cemu)

- ES-DE writes a setting as `<bool name="Key" value="true"/>`, and keeps its settings at the top level of
  the document, outside any root element.
- ES-DE's `gamelist.xml` is a list of `<game>` elements.
- Cemu's `settings.xml` writes a value as element text (`<logflag>0</logflag>`) and lists as repeated
  elements (`<Entry>...</Entry>`).

## YAML (RPCS3)

- Config files are block style. An empty list or mapping is written as `[]` or `{}`, which can stand on
  the line below its key.
- The patch files RPCS3 ships use flow lists (`- [ be32, 0x..., 0x... ]`), anchors and aliases, repeat the
  `Anchors:` key and run to megabytes.
