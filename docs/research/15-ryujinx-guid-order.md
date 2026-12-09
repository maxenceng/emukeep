# Does EmuDeck's Ryujinx GUID order match Ryubing's SDL3 ids?

Ticket: maxenceng/emukeep#15. Researched 2026-12-09 from source. Follows #4 (`4-emudeck-automap.md`) and #6 (`6-ryubing-config-and-emudeck.md`).

**Answer: yes, byte for byte.** For any SDL3 GUID, EmuDeck's `ryujinxGamepads.py` and Ryubing's `SDL3GamepadDriver.GenerateGamepadId` produce the same string. The SDL2 driver in Flathub's 1.3.3 also produces the same string for every device that has a USB VID/PID. Where the two disagree, the cause is which devices get enumerated and how the `<n>-` index is assigned, not byte order. Those differences are listed in section 5.

Sources read (pinned):

- Ryubing, `https://git.ryujinx.app/ryubing/ryujinx`, `master` at `c2c26dee1a1a` (2026-12-09): `src/Ryujinx.Input.SDL3/SDL3GamepadDriver.cs` (last changed `fa72b5a298`, 2026-05-27), `src/Ryujinx.SDL3.Common/SDL3Driver.cs`, `src/Ryujinx.Common/Configuration/Hid/InputBackendType.cs`, `Directory.Packages.props`.
- Ryubing tag `1.3.3` (`e2143d43bcb6`): `src/Ryujinx.Input.SDL2/SDL2GamepadDriver.cs`, `src/Ryujinx.SDL2.Common/SDL2Driver.cs`, `InputBackendType.cs`.
- EmuDeck, `https://github.com/dragoonDorise/EmuDeck`, `main` at `ef32537277d3`: `tools/gamepads/ryujinxGamepads.py`, `functions/EmuScripts/emuDeckRyujinx.sh`, `functions/helperFunctions.sh`, `tools/launchers/ryujinx.sh`.
- SDL, `https://github.com/libsdl-org/SDL`, `main` at `26e7e7a63b79`: `src/joystick/SDL_joystick.c`, `src/joystick/SDL_gamepad.c`, `src/joystick/SDL_gamepad_db.h`, `src/joystick/hidapi/SDL_hidapijoystick.c`, `src/joystick/linux/SDL_sysjoystick.c`, `src/hidapi/linux/hid.c`, `include/SDL3/SDL_hints.h`.

## 1. The SDL3 GUID layout

`SDL_CreateJoystickGUID` (`SDL_joystick.c:4060`) fills 16 bytes as little-endian `Uint16`s:

| bytes | content |
|---|---|
| b0 b1 | bus (`0x03` USB, `0x05` Bluetooth), LE |
| b2 b3 | CRC16 of `"<vendor_name> <product_name>"` (or the product name alone), LE |
| b4 b5 | vendor id, LE |
| b6 b7 | 0 |
| b8 b9 | product id, LE |
| b10 b11 | 0 |
| b12 b13 | version, LE |
| b14 | driver signature (`'h'` = 0x68 for HIDAPI, 0 for Linux evdev) |
| b15 | driver data (0 for both) |

When the vendor id is 0, bytes 4 to 13 (4 to 15 when there is no driver signature) hold the product name instead (`SDL_joystick.c:4089-4100`).

What fills these fields on Linux:

- **HIDAPI** (`SDL_hidapijoystick.c:961-967`): bus is `BLUETOOTH` when hidapi reports a BT device and `USB` otherwise. Version is `info->release_number` (`:928`). Signature is `'h'`. On Linux hidraw, `release_number` is the USB `bcdDevice` for USB devices and **0 for Bluetooth** (`hidapi/linux/hid.c:781,814-815,829-833`).
- **evdev** (`linux/SDL_sysjoystick.c:352`): bus, vendor, product and version all come from the kernel's `input_id`, and the signature is 0.

`SDL_GetJoystickGUIDForID` returns `device->guid` unchanged (`SDL_joystick.c:4758`). Steam virtual-gamepad remapping only affects the vendor/product/name getters, not the GUID.

## 2. Ryubing SDL3 (`SDL3GamepadDriver.cs:71-117`)

`SDLGuidToString` turns the 16 bytes into 32 lowercase hex characters `s` (byte i is at `s[2i..2i+2]`), then returns:

```
s[4..6] s[6..8] s[2..4] s[0..2] - s[10..12] s[8..10] - s[12..16] - s[16..20] - s[20..32]
=  b2    b3      b1      b0     -  b5        b4      -  b6 b7    -  b8 b9    -  b10..b15
```

`GenerateGamepadId` parses that with `Guid.Parse` and prints it back with `ToString()`. That round trip leaves the text unchanged (lowercase, `D` format). An all-zero GUID returns `null`, and the device is skipped. The code then replaces the first 4 characters (b2 b3, the CRC) with `0000` and prefixes `<n>-`, where `n` is the smallest index not already used by a connected pad, single Joy-Con or linked Joy-Con:

```
<n>-0000 b1b0 - b5b4 - b6b7 - b8b9 - b10b11b12b13b14b15
```

## 3. EmuDeck (`tools/gamepads/ryujinxGamepads.py:47-61`)

```python
guid = "0000" + h(1) + h(0) + "-" + h(5) + h(4) + "-" + h(6) + h(7) + "-" + \
       h(8) + h(9) + "-" + "".join("%02x" % x for x in b[10:16])
dup = seen.get(guid, 0); seen[guid] = dup + 1
id = "%d-%s" % (dup, guid)
```

This is the same sequence `0000 b1b0 - b5b4 - b6b7 - b8b9 - b10..b15`, also in lowercase hex. The bytes come from `SDL_GetJoystickGUIDForID` on each id returned by `SDL_GetGamepads`. Ryubing gets the same set from `SDL_GetJoysticks` filtered by `SDL_IsGamepad`.

## 4. Ryubing 1.3.3, SDL2 (`SDL2GamepadDriver.cs:51-79`)

`SDL_JoystickGetDeviceGUID` is marshalled straight into `System.Guid`. Its `ToString()` prints Data1 (b0 to b3) as a LE int32, then Data2 (b4 b5) LE, then Data3 (b6 b7) LE, then b8 to b15 in order. That gives `b3b2b1b0-b5b4-b7b6-b8b9-b10..b15`. After the `0000` replacement:

```
<n>-0000 b1b0 - b5b4 - b7b6 - b8b9 - b10..b15
```

The only difference from SDL3 and EmuDeck is the third group, which is `b7b6` instead of `b6b7`. For any device with a vendor id those bytes are both 0, so the strings are identical. They differ only for name-only GUIDs (vendor 0), where bytes 6 and 7 are product-name characters.

## 5. Worked examples

Checked by running all three formatters (reimplemented exactly as above) on GUIDs built with SDL's layout. The CRC is set to an arbitrary value because every formatter zeroes it.

| device | raw SDL GUID (CRC shown as `cccc`) | EmuDeck | Ryubing SDL3 | Ryubing 1.3.3 SDL2 |
|---|---|---|---|---|
| Steam virtual pad 28de:11ff, evdev, version 1 | `0300cccc de280000 ff110000 01000000` | `0-00000003-28de-0000-ff11-000001000000` | same | same |
| DualShock 4 v2 054c:09cc, USB, HIDAPI, bcdDevice 0x0100 | `0300cccc 4c050000 cc090000 00016800` | `0-00000003-054c-0000-cc09-000000016800` | same | same |
| DualShock 4 v2, Bluetooth, HIDAPI (release 0) | `0500cccc 4c050000 cc090000 00006800` | `0-00000005-054c-0000-cc09-000000006800` | same | same |
| DualShock 4 v2, USB, evdev fallback (kernel version 0x8111, as in SDL's DB entry `030000004c050000cc09000011810000`) | `0300cccc 4c050000 cc090000 11810000` | `0-00000003-054c-0000-cc09-000011810000` | same | same |
| name-only GUID (vendor 0), e.g. `"MyPadName"` | `1900cccc 4d795061 644e616d 65000000` | `0-00000019-794d-5061-644e-616d65000000` | same | `...-794d-6150-...` (**differs**) |

What the examples show:

- The product appears byte-swapped (`ff11`, `cc09`) and the vendor does not (`28de`, `054c`). That is how Ryubing itself writes it, and EmuDeck copies it faithfully.
- **The same DS4 gives three different ids**: USB plus HIDAPI, Bluetooth plus HIDAPI (bus `0005`, version `0000`), and evdev (signature byte `00`, kernel version). Behind Steam Input it also appears as a fourth id, the 28de:11ff virtual pad. The id identifies the connection path as well as the pad. So a `pads` rule that looks only at vendor/product would match ids that Ryubing itself treats as different. That is a feature for a fuzzy "this is probably the same pad" suggestion, but `pads` must write the exact id that the current connection produces.
- The virtual pad's version (`0001`) is the value Ryubing writes in practice (#6). SDL's own DB lists it as `...ff11000000000000` because DB matching ignores the version. The exact value does not change the comparison.

## 6. Where EmuDeck and Ryubing can still disagree (not byte order)

1. **Joy-Cons.** Ryubing sets `SDL_HINT_JOYSTICK_HIDAPI_JOY_CONS=1` and `SDL_HINT_JOYSTICK_HIDAPI_COMBINE_JOY_CONS=0` (`SDL3Driver.cs:65,70`; the same in 1.3.3's `SDL2Driver.cs`), and builds a synthetic `"<leftId>_<rightId>"` id for a pair. The Python helper sets no hints, so SDL's default applies: combining is on (`SDL_hints.h`, "(default)"; `SDL_hidapijoystick.c:576`). It sees one combined Joy-Con device and writes an id that Ryubing never generates. **AutoMap's ids are wrong for Joy-Cons.**
2. **The `<n>-` index.** EmuDeck counts duplicates in one enumeration pass. Ryubing assigns the lowest free index at connect time and frees it on disconnect. With two identical pads these agree at startup, assuming the same SDL enumeration order. After a hotplug during a session, they can diverge.
3. **All-zero GUID.** Ryubing drops the device (`guid == Guid.Empty`). EmuDeck would emit `0-00000000-0000-0000-0000-000000000000`. This is rare and harmless.
4. **SDL build.** `Ryujinx_findSdlLib` tries `$emusFolder/publish/libSDL3.so` first, which is the library Ryubing ships through `Ryujinx.SDL3-CS` 2026.707.0. It then falls back to the system `/usr/lib*/libSDL3.so*`. If the fallback is used, a different SDL version could pick a different backend (HIDAPI or evdev) for a device and so produce a different GUID. I did not confirm that the Canary tarball contains `libSDL3.so` under that name.
5. **Environment: this corrects #6.** #6 says the `SDL_*_IGNORE_DEVICES` export "reaches only the Python helper". That is wrong. `tools/launchers/ryujinx.sh` calls `emulatorInit` in its own shell (`helperFunctions.sh:1153-1182`), which runs `Ryujinx_launch_fixes` and then `Ryujinx_set_gamepad_name`. That function does `export SDL_GAMECONTROLLER_IGNORE_DEVICES="0x28de/0x11ff"` (and `SDL_JOYSTICK_IGNORE_DEVICES`, which SDL3 has no hint for) without a subshell (`emuDeckRyujinx.sh:369-372`). The emulator is then started from the same shell, so **Ryubing inherits the same filter**, and the Python helper and Ryubing see the same device set. This is what makes AutoMap's ids line up with what Ryubing sees. Two side effects:
   - The export replaces any `SDL_GAMECONTROLLER_IGNORE_DEVICES` value that Steam set for the launched game (the variable is a single VID/PID list; `SDL_gamepad.c:170,3285-3340`). With more than one pad, both processes stop seeing the Steam virtual pads and start seeing the raw devices (for example 28de:1205 and the DS4 over HIDAPI). The ids written are then raw-device ids, not `...-28de-0000-ff11-...`.
   - If Ryubing is started **any other way** (its own desktop entry, ES-DE configured without the EmuDeck launcher, a Steam shortcut to the binary), it sees a different set, for example only the 11ff virtual pads under Steam. AutoMap's ids from the last EmuDeck launch then do not match, and Ryubing silently falls back to the keyboard (#6 §5).
6. **Flathub 1.3.3.** The SDL2 build only knows the backends `GamepadSDL2` and `WindowKeyboard`. `GamepadSDL3` does not exist there (`InputBackendType.cs` at 1.3.3 vs master). EmuDeck never targets it: it writes `~/.config/Ryujinx`, not the Flatpak's `~/.var/app/...` config, and its launch fix migrates any `GamepadSDL2` config to the Canary tarball. The id string format would match anyway (section 4). But anything that writes `backend: "GamepadSDL3"` into a 1.3.3 config gets the file renamed to `.invalid` (#6 §2).

## 7. What this means for emukeep

- `pads` can compute Ryubing ids with the EmuDeck formula (`"%d-0000%02x%02x-%02x%02x-%02x%02x-%02x%02x-%s"` over b1 b0, b5 b4, b6 b7, b8 b9, b10..b15). It is exactly Ryubing's SDL3 algorithm, and also its SDL2 algorithm for any device with a vendor id. Ids that AutoMap has already written are valid references that `pads` can accept.
- Do not reuse AutoMap's ids, or its device enumeration, for **Joy-Cons**. Enumerate with `JOY_CONS=1`, `COMBINE_JOY_CONS=0`, and build `<left>_<right>` pair ids the way Ryubing does.
- Enumerate with **the environment Ryubing will run under**. Under EmuDeck that means applying the same `SDL_GAMECONTROLLER_IGNORE_DEVICES` override the launcher applies when more than one pad is present. Otherwise use the environment of the Steam session or the desktop. The same physical pad has different ids through Steam Input, HIDAPI USB, HIDAPI BT and evdev. Use the SDL3 library the Ryubing build ships.
- For "this stale id is probably that pad" suggestions, match on vendor and product (b4 b5, b8 b9), then pick the connected device's exact current id. Never rewrite only the bus or version bytes by hand.
- Only write `GamepadSDL3` when the installed build's `InputBackendType` has it (≥ 1.4 / config v73). Keep `GamepadSDL2` for 1.3.3.
