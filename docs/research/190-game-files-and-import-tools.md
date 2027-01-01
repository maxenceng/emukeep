# Game file formats and what import reads of them

Ticket: [#190](https://github.com/maxenceng/emukeep/issues/190). Saved from the code's comments on 2027-01-01, when comments were removed. A fact here was not checked again against upstream unless it says so. Paths are relative to `crates/emukeep-core/src`.

What the import tools print and exit with is in [import](../import.md), [ADR 8](../adr/0008-ps3-import-judged-on-disk.md) and [ADR 9](../adr/0009-ps4-import-judged-on-disk.md). How ES-DE and the emulators treat installed games and disc sets is in [research 52](52-game-install-paths.md) and [research 53](53-multi-disc.md).

## PARAM.SFO (PS3 and PS4)

Read by `import/sfo.rs` `Sfo::parse`.

- Magic `\0PSF`, little endian.
- Header: key table offset at `0x08`, data table offset at `0x0C`, entry count at `0x10`.
- Entries start at `0x14`, 16 bytes each: key offset (u16), format (u16), length (u32), 4 bytes not read, data offset (u32).
- Formats: `0x0004` is text without its NUL, `0x0204` text with it, `0x0404` a number.
- Keys import reads: `TITLE_ID`, `TITLE`, `CATEGORY`, `APP_VER`, `CONTENT_ID`.
- `CATEGORY` values: PS3 `HG`, `DG`, `GD`; PS4 `gd` game, `gp` update, `ac` DLC.

## PS3 package header

Read by `import/ps3/pkg.rs` `read`, without decrypting. Numbers are big endian.

| Offset | Content |
|---|---|
| `0x00` | magic `\x7FPKG` (`\x7FCNT` is a PS4 package) |
| `0x08` | offset of the metadata (u32) |
| `0x0C` | number of metadata packets (u32) |
| `0x18` | size the package says it has (u64) |
| `0x30` to `0x54` | content id, such as `UP0001-NPUB30133_00-0000000000000001` |

- The serial is characters 7 to 16 of the content id (`NPUB30133`). It names the folder the package installs into.
- A metadata packet is an id (u32), a size (u32) and that many bytes. Packet 2 is the content type: `5` game executable, `4` game data (update or DLC).

## PS3 disc images and RPCS3

- A PS3 disc image keeps its ISO 9660 file system in the part that is never encrypted. The folders of an encrypted image read like a decrypted one's; the bytes of a file in an encrypted part do not (`import/ps3/iso.rs` `Iso`).
- So `PARAM.SFO` may not be readable from an encrypted image (`import/ps3/image.rs` `inspect`).
- A decrypted `EBOOT.BIN` starts with `SCE\0` (`import/ps3/folder.rs` `DECRYPTED`).
- An error line of `RPCS3.log` starts with `·E ` or `·F `, then the time, then the message, such as `·E 0:00:00.060305 PKG: PKG file size mismatch` (`import/ps3/package.rs` `last_error`).

## Switch containers

Read by `import/switch/container.rs` `inspect`. Numbers are little endian.

- **PFS0** (NSP, NSZ): `PFS0`, file count (u32), name table size (u32), 4 reserved bytes. Then `0x18` bytes per file: offset, size (u64 each), name offset (u32), 4 reserved. Then the name table, then the data. File offsets count from the start of the data.
- **XCI, XCZ**: `HEAD` at `0x100`. The u32 at `0x118` is the end of the valid data in `0x200` byte units, counted from 0, so the data is that value plus one units long. The u64 at `0x130` is the offset of the root HFS0.
- **HFS0**: like PFS0 with magic `HFS0` and `0x40` bytes per file: offset, size, name offset, hashed size, 8 reserved, a 32 byte hash. The root holds one HFS0 for each partition.
- **NCZ** (the compressed NCA that nsz writes): the first `0x4000` bytes of the NCA as they are, then `NCZSECTN`, a u64 section count and `0x40` bytes per section. Only when it was compressed in blocks, `NCZBLOCK` and the block header follow; a solid one has the compressed stream there. Read from nsz's own decompressor (`Decompressor.py`, `Header.py`). Eden reads only the block form.
- A ticket is named `<rights id>.tik`; the rights id is the title id (16 hex digits) and 16 more digits.

## Disc sheets

Read by `import/sheets.rs` `tracks`.

- `.cue`: each `FILE` line (any case, possibly after a BOM) names a track file, quoted when it has spaces.
- `.gdi`: the first line is skipped; the file name is the fifth word of each line.

## Cemu folder names

Cemu reads the names of its title folders in any case, and so does `import/wiiu/put.rs` `entry_named`, so that a title another tool installed in capitals is found.

## 7-Zip

`import/pass/extract.rs` `extract` runs `7z x -y -o<folder> <archive>` on the first volume only. 7-Zip opens the other volumes beside it itself.
