# gamescope, X11, Hyprland, the GPU in sysfs, processes and systemd

Ticket: [#190](https://github.com/maxenceng/emukeep/issues/190). Saved from the code's comments on
2027-01-01, when comments were removed. These facts were not checked again against upstream. Unless
a line says observed, it is what the code relies on, and the comments did not say how it was found.

See also [the display detection research](14-display-gpu-detection.md),
[headless probing](20-headless-probing-steamos.md) (why no `xdotool`) and
[the real probes](45-real-probes.md) (the lost close request).

## X11

- RandR resizes the root window when the screen changes size. So the root window's geometry is the
  screen size `xrandr` prints as `current W x H` (`display/system.rs`).
- A CRTC's size is the one on the screen, after rotation.
- The host pid of the client that owns a window comes from the X-Resource extension (version 1.2,
  `LOCAL_CLIENT_PID`). The server reads it from the client's socket, so it exists only for a local
  client (`x11.rs`, `client_pid`).
- `_NET_WM_PID` is what the application reports. In a Flatpak it is the sandbox's pid, the same
  small number in every Flatpak app.
- A client's window can sit several levels below the root, under a window manager's frames.
  emukeep walks 4 levels (`x11.rs`, `DEPTH`).
- An emulator owns more windows than its main one, such as GTK's hidden helpers and dialogs.
  emukeep picks the largest visible one that lists `WM_DELETE_WINDOW` (`x11.rs`, `choose`).
- A request that is only written is lost when the connection closes before the server reads it.
  Waiting for the reply of any later request prevents it (observed, see the real probes).
- `tests/x11_close.rs` shows the loss only in a release build:
  `cargo test --release --test x11_close -- --ignored`, with gamescope installed.
- A window can be gone by the time it is asked about. An error for one window then means it is no candidate,
  not that the search failed (`x11.rs`, `candidate` and `client_pid`).

## Hyprland

- Its socket is `<dir>/hypr/<HYPRLAND_INSTANCE_SIGNATURE>/.socket.sock`. `<dir>` is
  `$XDG_RUNTIME_DIR` since Hyprland 0.40 and `/tmp` before.
- The plain `monitors` request answers blocks that start `Monitor <name> (ID <n>):`, with a
  `<W>x<H>@<rate> at <x>x<y>` line, `transform: <n>` and `focused: yes` or `no`.
- The mode is not rotated. `transform` 1, 3, 5 and 7 are the quarter turns, so width and height
  swap.

## GPU class from sysfs

Used in `display/gpu.rs`.

- The kernel shows amdgpu's `vddnb` voltage sensor (hwmon `in1_label`) only on APUs
  (`amdgpu_hwmon_attributes_visible`, since at least Linux 5.10). An amdgpu hwmon without it is a
  discrete card.
- VRAM size does not tell an APU from a discrete card: an APU's carve-out can be as large.
- Every Intel integrated GPU sits at PCI slot `0000:00:02.0`. An Intel GPU elsewhere is discrete
  (Arc).
- PCI vendors: `10de` NVIDIA, `8086` Intel, `1002` AMD. The slot is `PCI_SLOT_NAME` and the id
  `PCI_ID` in the device's `uevent`.

## Processes

- A process in a Flatpak's sandbox has a pid of its own pid namespace (`NSpid`), 1, 2 or 3 in
  every sandbox. Only host pids can tell two Flatpak apps apart (`procs.rs`).
- In `/proc/<pid>/stat` the command is in parentheses and may hold spaces and parentheses. The
  parent pid is the second field after the last `)`.
- A program a command started can keep the command's output pipe open after the command ended. A
  reader that waits for end of file then waits for that program (`capped.rs`).
- A command whose output is not read while it runs never ends once it fills the pipe.
- With no user manager, `systemctl` waits on D-Bus. With no notification daemon, `notify-send`
  does too. So both are given a time limit (`systemd.rs`, `notify.rs`).
- `/proc/<pid>/exe` cannot be read for another user's process and is gone for one that exited. Such a
  process is left out of the list of executables (`adapters/process.rs`).
- A process may exit between being listed and being read, and then counts as not there (`procs.rs`).

## systemd unit files

- systemd cuts the whitespace that ends a line, and a `\` at the end of a line continues it
  (`systemd.rs`, `path_text`).
- `%` starts a specifier.
- In a quoted `ExecStart=` program, a quote or a backslash would end or change the quoting
  (`exec_start`).
