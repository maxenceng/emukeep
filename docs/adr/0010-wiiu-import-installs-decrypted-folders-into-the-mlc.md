# 10. The Wii U importer installs decrypted folders into the MLC, keeps NUS dumps in a game path, and holds only while Cemu runs

Status: accepted

## Context

The Wii U importer places images, decrypted folders and NUS dumps for Cemu, which has no command
line install. Cemu reads a title from its game paths (any format) and from its MLC (decrypted
folders at `usr/title/<hi>/<lo>`); an update or DLC in either is used, the highest version winning.
The author's old scripts installed decrypted folders into the MLC and wrote a `.wiiu` title id file
that `cemu -t` starts; ES-DE has no stock system that lists `.wiiu`. The layout of `title.tmd`
(title id `u64` at `0x18C`, version `u16` at `0x1DC`, big-endian, after an RSA-2048 signature block)
was taken from the published TMD layout and was not run against a real dump.

## Decision

- **A decrypted folder is installed into the MLC and a base game is given a `.wiiu` entry,** as the
  scripts did, rather than packed into a `.wua`. Packing needs ZArchive, a tool the project would
  have to detect and could not reverse out of; the MLC is what Cemu's own install writes. No
  `zarchive` check exists.
- **A NUS dump goes whole to Cemu's first game path,** since an encrypted dump cannot live in the
  MLC. Cemu lists it from there and needs its `title.tik`.
- **The same version rules everywhere:** a newer title replaces the installed one through a rename
  (the old one is set aside as `<last 8 hex> (replaced v<N>)` and returned as `Superseded`, so the
  pass trashes it once the item is done); the same version is already in the library; an older one
  is also reported as already in the library, saying which version is installed, as the Switch
  importer reports an older update. Nothing is deleted. A title whose installed version cannot be
  read is kept, and the incoming one fails.
- **Folder names in the MLC are lower case,** as Cemu writes them, and an existing folder is found
  whatever its case, so a title another tool installed in capitals is not installed twice.
- **`title.tmd` is refused unless its signature type is RSA-2048 SHA-256 (`00010004`),** because the
  offsets are only right after that block; another type fails with that reason instead of reading
  the wrong bytes. If a real dump shows a different layout, this is the place that fails first.
- **A base game whose `.wiiu` entry cannot be listed fails whole, before anything is installed:**
  ES-DE has no wiiu system, or the active one does not list `.wiiu`. Updates, DLC and images do not
  need an entry and still import. emukeep never writes the custom system; the docs ship an example.
- **The importer holds its items only while Cemu runs.** Replacing a title Cemu has open would
  break it. A machine with no Cemu, or settings that cannot be read, holds nothing: that fails the
  folders and dumps one by one and lets images import, as the images need nothing of Cemu.
- **The doctor's checks are warnings.** A `missing` check stops `import` for every system (ADR 9);
  here a MLC or game path that is not usable fails only the folders or dumps that need it, and a
  wiiu system without `.wiiu` fails only base games.
- **The example system has two commands,** `cemu -t %INJECT%=%BASENAME%.wiiu` first (the file the
  importer writes) and `cemu -g %ROM%` for images, because ES-DE chooses a command per system or per
  game, not per extension. The user picks the second for images.

## Consequences

If a real NUS dump's `title.tmd` has another layout, dumps fail with the signature-type or
title-id reason until the offsets are corrected; decrypted folders and images are unaffected. A user
whose library is mostly images has to pick the second command in ES-DE.
