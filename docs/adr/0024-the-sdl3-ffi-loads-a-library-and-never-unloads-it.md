# 24. emukeep calls the emulator's own libSDL3 in its process, and never unloads it

Status: accepted

## Context

The copy of SDL3 that matters is the one an emulator ships, so nothing is linked and the library is
opened at run time. `controllers/sdl3/ffi.rs` is the only module with `unsafe`
(`unsafe_code = "deny"`, with one allow). This records what each of its `unsafe` blocks relies on.

## Decision

- **`symbol`**: the caller promises that the type asked for is the type of the C function of that
  name, and keeps the library loaded as long as the pointer is called.
- **`Api::load`**: each field's type is the declaration of that function in SDL3's headers
  (`SDL_init.h`, `SDL_hints.h`, `SDL_joystick.h`, `SDL_gamepad.h`, `SDL_sensor.h`). Nothing checks
  this: a new or changed field is checked against the header by hand. The caller keeps the library
  loaded.
- **`Api::error`**: `SDL_GetError` takes nothing and returns a string SDL owns, valid until the
  next SDL call on the thread. It is copied at once.
- **`text`**: the pointer is null or a NUL-terminated string that outlives the call. It is a safe
  function, so each caller must pass only such a pointer.
- **`enumerate`, loading**: loading a library runs its initialisers. That is accepted, as it is the
  emulator's own libSDL3 or the host's.
- **`enumerate`, leaking**: after a listing the library is forgotten, not dropped. SDL starts
  threads and keeps state that `SDL_Quit` does not promise to end. This is also why the function
  pointers stay valid.
- **`already_answers`**: with `RTLD_NOLOAD` nothing is loaded and no initialiser runs. A handle
  only takes a reference that dropping it gives back. The check exists because glibc matches a
  bare name against the soname of every loaded library, and every libSDL3 has the same soname. An
  emulator's copy loaded earlier would be handed back as the host's. A name the loader's own search
  answered before is the host's (`FOUND_BY_NAME`).
- **`list`**: hint names and values are NUL-terminated strings that live through the call. A
  declined hint is not an error, as an environment variable wins over a normal one. All hints are
  set before `SDL_Init`, which needs them then. The emulator's hints go at normal priority and the
  launch environment's `SDL_` variables at override priority, as SDL would have read them from the
  process's own environment.
- **`list`, failure**: SDL allows `SDL_Quit` after a failed `SDL_Init`, and it stops what did
  start.
- **`list`, listing**: `SDL_UpdateJoysticks` runs once after the start, so SDL looks at what is
  connected now. `SDL_GetJoysticks` gets a valid place for the count and returns that many ids.
  The array is copied, then freed with `SDL_free` and not used again.
- **`Started::drop`**: one `SDL_Quit` for the one `SDL_Init` that succeeded. The guard lives while
  the pads are described.
- **`describe`** and **`details_of`**: SDL is started and the id was just listed. The calls only
  read. The mapping is null or a string SDL allocated, which is copied and then freed.
- **`sensors_of`**: the gamepad is null checked, read while open, and closed once. Null means it
  did not open or the joystick is no gamepad.
- **`serial_of`**: the joystick is null checked, its serial is copied while it is open, and it is
  closed once. SDL gives a serial only for an open joystick.
- **`face_labels`**: `SDL_GetGamepadButtonLabelForType` is a lookup in SDL's tables and needs only
  a loaded library.
- **`reason`**: `libloading` keeps the dynamic loader's message in the source of its error, so the sources
  are followed and printed too.

## Consequences

A library that loads stays in the process until it exits, and a later copy can be shadowed by it,
which `already_answers` refuses for bare names. The tests in `controllers/sdl3/mod.rs` cover files
that do not load or are not SDL3, not the calls into a real libSDL3.
