# 21. A pad is its vendor, product and serial, and what SDL listed is cached until the devices change

Status: accepted

## Context

An emulator stores a pad as an id that holds details of one connection. The same pad gets another
id over USB, over Bluetooth or through another driver
([research](../research/15-ryujinx-guid-order.md)). Listing pads loads SDL3 and starts it, and for a
Flatpak starts a sandbox, which is too slow for every launch.

## Decision

- **A physical pad is its vendor and product, and its serial when both sides have one.** The bus,
  driver, version and CRC bytes of a GUID are not part of it. A GUID with vendor 0 holds only a
  name and is the same pad as nothing (`controllers/physical`).
- **The rule is `PhysicalPad::is_same_pad`, and the type has no `PartialEq`.** The rule is not
  transitive: a pad with no serial is the same as every pad of its model, whose serials differ
  from each other. A derived `==` would let `dedup` or `contains` lean on it. This is also why a
  binding, whose GUID holds no serial, names every connected pad of its kind.
- **Joy-Cons pair in the order SDL lists them**, the first left with the first right, as SDL does
  not say which goes with which. A pair is listed where its first Joy-Con is
  (`controllers/roster`, `Roster::new`).
- **A drifted binding moves to the pad of its own player slot when that is the same physical
  pad.** Else identical pads are taken by slot number, and past the last one, the last one. The
  index in a stored id is given in player order at launch and is not part of the pad's identity. A
  saved profile has no slot and takes the first (`controllers/binding`, `judge`).
- **A family of a connected pad comes from SDL's type, and of a stored id from its vendor**, as
  the id holds no type. This is lopsided on purpose. Re-pointing stays within what a stored id can
  say, and a binding it cannot place stays stale and is reported, never written wrongly
  (`controllers/family`).
- **The listing is cached, and the key is read without SDL.** The key holds the connected pads
  from sysfs (a device with a joydev node, `BTN_JOYSTICK` or `BTN_GAMEPAD`), the library's path
  and modification time, the hints, the `SDL_` variables in name order and the format version
  (`controllers/devices`, `controllers/resolve.rs`). When sysfs cannot be read, nothing is cached.
- **One entry per library, replaced when its key changes.** The file name is an FNV-1a hash of the
  library, because `DefaultHasher` does not promise the same hash on every build. The entry is
  written beside itself and renamed, so a reader never sees half of it (`controllers/cache`).
- **A cache never fails a command.** One that is missing, unreadable or not what emukeep wrote
  means listing again, and one that cannot be written only costs the next run a listing.
- **The cache and the sandbox's answer are JSON written and read by hand** (`json.rs`,
  `json_read.rs`), as a serialiser would be a larger dependency than these small flat values.
  `json_read` refuses fractions and exponents, which emukeep never writes.
- **A pad that names no vendor is in no group of the roster, and is a player of its own all the same**
  (`controllers/layouts/order.rs` `order`).
- **In Ryubing, `Player1` is slot 0 and the handheld is the first player's.** `Auto` and `Unknown` name no
  slot, so a stale id there is not pointed at a pad (`adapters/ryubing/bindings.rs` `slot_of`).
- **While `launch` watches for the pads' buttons, a device that cannot be opened is tried again next time,**
  as it may not be the user's or may be gone (`launch/evdev.rs`).

## Consequences

Two pads of one model with no serial cannot be told apart. A third-party pad's own stale binding is
re-pointed only to that model, even when SDL types the pad as a maker's. Known limit: `judge` still counts
slots in the order SDL lists the pads (`Roster::groups`), not in the order the glossary gives a player
slot and `controllers/layouts/order.rs` applies, so it can take another player's pad (a possible bug
noted on #190). A change to what
the cache holds needs a new format version in the key.
