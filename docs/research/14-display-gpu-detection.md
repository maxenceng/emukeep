# 14 — Detecting the active display and GPU capability at launch

Question (ticket #14): at launch on Steam Deck (Game Mode under gamescope, docked, Desktop Mode) and desktop Linux (Hyprland/Wayland, X11), how can a launch wrapper read the active output's resolution and refresh, and identify the GPU, cheaply and without root? Does gamescope's output resolution differ from what the emulator sees?

Sources: gamescope `master` at commit `37c1d3f` (2026-12-08); ChimeraOS `gamescope-session`; Linux `drivers/gpu/drm/drm_sysfs.c`; `pci.ids`. I verified the desktop path on an Arch/CachyOS desktop running Hyprland with an RTX 3070 and gamescope 3.17.0, and I verified the nested-gamescope path with a headless gamescope. **I did not test any of this on a Steam Deck.** The Deck-specific statements below come from reading the source code.

## TL;DR

1. **The emulator sees gamescope's *nested* (Xwayland) size, not the panel or TV size.** The `-w/-h` flags set this size. Without them it defaults to the output size `-W/-H`. In Steam Game Mode, Steam can also change it per game through the `GAMESCOPE_XWAYLAND_MODE_CONTROL` root atom. gamescope then scales the frame up to the output. To get the size the emulator will render into, query X on the emulator's `$DISPLAY` (`xrandr --current` or the root window geometry). Do not use DRM or the compositor for this.
2. **Handheld vs docked:** read the root atom `GAMESCOPE_DISPLAY_IS_EXTERNAL` (0 or 1). gamescope sets it from the connector type of its current output: eDP, LVDS and DSI count as internal. You can also run `gamescopectl` and test bit `0x1` (`internal_display`) of the "Display Flags" line. Outside gamescope, check DRM sysfs for a connector that is not eDP and has `status=connected` and `enabled=enabled`.
3. **GPU:** read `/sys/class/drm/card*/device/{vendor,device}`. These files are world-readable and take microseconds. `1002:163f` is the Deck LCD APU (VanGogh). `1002:1435` is the Deck OLED APU (Sephiroth). `vulkaninfo --summary` also works but took 0.38 s here, and it is not guaranteed to be installed.
4. **Trap:** gamescope does not clear `HYPRLAND_INSTANCE_SIGNATURE`, so `hyprctl` inside a nested gamescope reports the *parent* monitor. Check `GAMESCOPE_WAYLAND_DISPLAY` first.

## 1. What resolution the emulator sees under gamescope

`gamescope --help` (3.17.0):

```
-W, --output-width   output width        -w, --nested-width   game width
-H, --output-height  output height       -h, --nested-height  game height
-r, --nested-refresh game refresh rate   -S/-F scaler / filter (fsr, nis, ...)
```

How `src/main.cpp` sets the nested size (around L1056-1067):

```c
if ( g_nNestedHeight == 0 ) {
    if ( g_nNestedWidth != 0 ) { fprintf(stderr, "Cannot specify -w without -h\n"); return 1; }
    g_nNestedWidth = g_nOutputWidth;
    g_nNestedHeight = g_nOutputHeight;
}
if ( g_nNestedWidth == 0 )
    g_nNestedWidth = g_nNestedHeight * 16 / 9;
```

- When no `-w/-h` is given, the nested size equals the output size. When only `-h` is given, the width is derived as 16:9.
- Steam (and any other root-atom writer) can change the nested size at runtime through `GAMESCOPE_XWAYLAND_MODE_CONTROL = {server_idx, w, h, allowSuperRes}`. The code clamps the size to the current output unless `allowSuperRes` is set (`src/steamcompmgr.cpp` ~L7558-7590). The per-game "Game resolution" setting in Game Mode works this way.
- **Verified empirically** with `gamescope --backend headless -W 1920 -H 1080 -w 1280 -h 720 -- sh -c ...`. The child process saw:
  - `DISPLAY=:1`, `GAMESCOPE_WAYLAND_DISPLAY=gamescope-0`, `WAYLAND_DISPLAY` empty, `XDG_CURRENT_DESKTOP=gamescope`, `STEAM_GAME_DISPLAY_0=:1`
  - `xrandr --current` → `Screen 0: current 1280 x 720`. This is the nested size; the output size of 1920x1080 does not appear here.
  - `HYPRLAND_INSTANCE_SIGNATURE` was **still set**, inherited from the parent.

So the nested size is the only resolution that matters for render-scale decisions. The output size matters only for deciding "is this a TV/4K?", and gamescope does not expose the output size to clients through an env var or atom. It exposes only the external mode list (below).

**Deck panel orientation:** the Deck LCD panel natively reports a portrait mode (800x1280). For internal displays, gamescope auto-detects portrait (`hdisplay < vdisplay` → rotate 270, `src/Backends/DRMBackend.cpp` ~L2557). The game therefore gets a landscape 1280x800 output. If emukeep reads raw DRM sysfs on a Deck, it has to swap the axes for eDP.

## 2. gamescope environment variables and atoms (no root needed)

Set by gamescope for its children (`src/main.cpp`):

| Variable | Meaning |
|---|---|
| `GAMESCOPE_WAYLAND_DISPLAY` (always set) | Most reliable "running under gamescope" signal |
| `XDG_CURRENT_DESKTOP=gamescope` | Same, weaker: a user script could override it |
| `DISPLAY`, `STEAM_GAME_DISPLAY_<n>` | The Xwayland(s) for games. With `--xwayland-count >1`, Steam is on server 0 and games are on server 1+ |
| `STEAM_GAMESCOPE_*_SUPPORTED`, `STEAM_MULTIPLE_XWAYLANDS` | Only set in `--steam` mode, so they indicate "Steam Game Mode" rather than "a nested gamescope the user started" |

Root-window atoms on **Xwayland server 0** (`update_mode_atoms`, `src/steamcompmgr.cpp` ~L9831):

- `GAMESCOPE_DISPLAY_IS_EXTERNAL` (CARDINAL): 0 when the current connector is internal (eDP/LVDS/DSI, `DRMBackend.cpp` L430-437), 1 otherwise.
- `GAMESCOPE_DISPLAY_MODE_LIST_EXTERNAL` (STRING `"WxH@R WxH@R ..."`): set only for external displays.
- `GAMESCOPE_DISPLAY_EDID_PATH`: path to the (patched) EDID of the active display.

Read them with `xprop -root -display <server0> GAMESCOPE_DISPLAY_IS_EXTERNAL`. Headless gamescope returned `= 0` here. Caveat: with several Xwaylands, a game's `$DISPLAY` is server 1, and the atoms are published only on server 0. That is usually the session's `:0`, but nothing in the env names it reliably.

**Better alternative:** `gamescopectl` with no arguments. It connects to `$GAMESCOPE_WAYLAND_DISPLAY` and prints the `gamescope_control.active_display_info` event: connector name, make, model, flags (`0x1` internal, `0x2` HDR, `0x4` VRR) and valid refresh rates (`protocol/gamescope-control.xml`). The gamescope build installs it (`src/meson.build` L236). Verified output in the headless run: `Connector Name: Headless / Display Flags: 0x1 / ValidRefreshRates: 60`. emukeep could also speak the `gamescope_control` Wayland protocol directly instead of parsing that output.

### Telling handheld from docked on a Deck

- `gamescope-session` passes `--prefer-output *,eDP-1` (ChimeraOS `gamescope-session-plus`: `OUTPUT_CONNECTOR:=*,eDP-1`). Any external connector therefore beats the panel. `get_connector_priority` / `setup_best_connector` in `DRMBackend.cpp` pick the lowest priority among *connected* connectors. **Assumption:** Valve's SteamOS session uses the same ordering. Its session script is not in a public repo I could read.
- So "docked" means "gamescope's current connector is external" (`IS_EXTERNAL=1`, or the `gamescopectl` flag lacks `0x1`). In DRM sysfs, the same state shows up as a non-eDP connector with `status=connected` and `enabled=enabled`, while `card0-eDP-1/enabled` reads `disabled` (inferred from gamescope driving only one connector; not tested on a Deck).
- Deck panel identity, if needed (gamescope `scripts/00-gamescope/displays/valve.steamdeck.*.lua`): the LCD matches EDID vendor/model `VLV`/`ANX`/`WLC` + `ANX7530 U`, or `VLV` + `Jupiter`. The OLED matches `VLV` product `0x3003` (SDC) or `0x3004` (BOE). Dynamic refresh is 40-60 Hz on the LCD and 45-90 Hz on the OLED.

### `SteamDeck=1` and the Steam API

The Steam client is widely reported to export `SteamDeck=1` to processes it launches on Deck hardware, in **both** Game Mode and Desktop Mode. No Valve document confirms this; it comes from community reports (Unreal forum guide, Klei forum, steamtinkerlaunch wiki). It identifies the device, not the mode. Steamworks `IsSteamRunningOnSteamDeck` is irrelevant for a wrapper (emulators are not Steamworks apps), and SDK 1.65 reportedly removed it in favor of `IsRunningOnSteamHardware`. For the device check, use DMI instead: `/sys/class/dmi/id/board_vendor` = `Valve` and `product_name` = `Jupiter` (LCD) or `Galileo` (OLED). These files are world-readable (`-r--r--r--`, verified here; `product_serial` is root-only).

## 3. Outside gamescope: desktop and Deck Desktop Mode

| Environment | Command | Gives | Notes |
|---|---|---|---|
| Hyprland | `hyprctl monitors -j` | per monitor: `name`, `width`, `height`, `refreshRate`, `scale`, `transform`, `focused`, `disabled`, `x/y` | Verified: `DP-1 3440x1440 @240.001, focused:true`. Gated on `HYPRLAND_INSTANCE_SIGNATURE`. width/height are the mode in pixels; the logical size is width/scale |
| wlroots (Sway, etc.) | `wlr-randr --json` | outputs, current mode, scale | Not installed here, so not verified. KWin and Mutter do not implement wlr-output-management |
| KDE Plasma (Deck Desktop Mode) | `kscreen-doctor -j` | outputs, current mode, priority | Not verified here |
| Any X11 / Xwayland | `xrandr --current` | the `*` mode per output | Verified under Xwayland (`3440x1440 239.92*+`). xrandr prints a warning that Xwayland's view may be emulated |
| Kernel, any session | `/sys/class/drm/card*-*/{status,enabled,modes}` | connected / driven / **probed** mode list | All world-readable. `modes` lists the probed modes, preferred one first, **without refresh and without marking the current mode** (`drm_sysfs.c` `modes_show` iterates `connector->modes`; `enabled_show` is `connector->encoder != NULL`). The current mode needs a KMS ioctl on `/dev/dri/card*` |

**Multiple monitors.** The emulator usually opens on the compositor's focused output. With Hyprland, take `focused:true`; if a rule pins the emulator to a workspace or monitor, take that monitor instead. With xrandr, take the `primary` output. The sysfs fallback cannot tell which output is "active", so use it only as "is any external screen driven". Under gamescope there is exactly one output, so the question doesn't arise.

## 4. GPU capability without root

- `/sys/class/drm/card*/device/vendor` and `/device` hold PCI ids. Verified here: `0x10de 0x2484` (GA104 / RTX 3070), driver `nvidia`, `boot_vga=1`. `pci.ids`: `1002:163f VanGogh [AMD Custom GPU 0405]`, `1002:1435 Sephiroth [AMD Custom GPU 0405]`.
- With several GPUs, prefer the card that has a connected and enabled connector, or else `boot_vga=1`.
- AMD exposes `mem_info_vram_total` under `device/`. NVIDIA does not (not present here). The Deck APU's VRAM figure is only the UMA carve-out, so it is not a useful capability signal.
- `vulkaninfo --summary` gives `deviceName`, `vendorID`, `deviceID`, `deviceType` (DISCRETE/INTEGRATED) and `apiVersion`. It took 0.38 s here. Treat it as optional.
- Flatpak: the wrapper runs outside the sandbox (it calls `flatpak run`), so sysfs, `hyprctl` and `xprop` all behave as on the host.

## 5. Recommended detection order for emukeep

1. `GAMESCOPE_WAYLAND_DISPLAY` is set → gamescope path. Render size = `xrandr --current` on `$DISPLAY` (nested). Docked = `gamescopectl` flags lack `0x1` (fallback: `xprop` `GAMESCOPE_DISPLAY_IS_EXTERNAL` on `:0`). **Ignore** `HYPRLAND_INSTANCE_SIGNATURE` here.
2. Else, `HYPRLAND_INSTANCE_SIGNATURE` is set → `hyprctl monitors -j`, focused monitor.
3. Else, KDE → `kscreen-doctor -j`. wlroots → `wlr-randr --json`. `DISPLAY` set → `xrandr --current`.
4. Last resort → DRM sysfs connected+enabled connectors and their preferred mode (no refresh; swap axes on Deck eDP).
5. Device class: DMI `Valve`/`Jupiter|Galileo` or PCI `1002:163f|1435` → Deck. Otherwise take the PCI vendor plus the optional `vulkaninfo` deviceType.

Every step is a sub-millisecond file read or a single short process spawn, and none needs root.

## Limits

- No Deck was available, so the Deck sysfs connector names (`card0-eDP-1`, `card0-DP-1`), the eDP `enabled` state when docked, Valve's exact session flags, and whether `xprop`/`gamescopectl` are on SteamOS's PATH are inferred, not observed.
- `SteamDeck=1` is community-documented only.
- Under gamescope the output resolution itself (as opposed to nested size and the external mode list) is not exposed to clients by any atom I found.

## Sources

- gamescope source: https://github.com/ValveSoftware/gamescope (`src/main.cpp`, `src/steamcompmgr.cpp`, `src/Backends/DRMBackend.cpp`, `protocol/gamescope-control.xml`, `src/Apps/gamescopectl.cpp`, `scripts/00-gamescope/displays/valve.steamdeck.{lcd,oled}.lua`)
- ChimeraOS gamescope-session: https://github.com/ChimeraOS/gamescope-session (`usr/share/gamescope-session-plus/gamescope-session-plus`)
- Linux DRM sysfs: https://github.com/torvalds/linux/blob/master/drivers/gpu/drm/drm_sysfs.c
- PCI ids: `/usr/share/hwdata/pci.ids` (https://pci-ids.ucw.cz)
- `SteamDeck=1` reports: https://forums.unrealengine.com/t/steam-deck-and-ue4-ue5-a-guide/503473/10 , https://forums.kleientertainment.com/forums/topic/166396-steam-deck-linux/ , https://www.github.com/sonic2kk/steamtinkerlaunch/wiki/Steam-Deck
- Steamworks SDK 1.65 change: https://www.gamingonlinux.com/2026/07/valves-steamworks-sdk-v1-65-brings-changes-for-steam-machine-steam-frame-and-steam-deck/
- Local verification: `hyprctl monitors -j`, `xrandr --current`, `vulkaninfo --summary`, `ls -l /sys/class/{drm,dmi/id}`, `gamescope --backend headless -W 1920 -H 1080 -w 1280 -h 720`
