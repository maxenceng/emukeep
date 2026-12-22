//! The calls into libSDL3. Every `unsafe` block says what it relies on.
//!
//! The signatures are SDL3's (`SDL_init.h`, `SDL_hints.h`, `SDL_joystick.h`, `SDL_gamepad.h`,
//! `SDL_sensor.h`).
//! SDL3's `bool` is a C `bool`, its `SDL_JoystickID` a `Uint32` and its `SDL_GUID` sixteen bytes
//! returned by value.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::Path;
use std::sync::Mutex;

use libloading::Library;

use crate::controllers::{ConnectedPad, EnumerateError, PadDetails, PadType, SdlGuid, Setup};
use crate::layout::{Face, FaceLabels};

/// `SDL_INIT_JOYSTICK | SDL_INIT_GAMEPAD`: the joystick and gamepad subsystems, with no video, so
/// nothing needs a display.
const INIT_FLAGS: u32 = 0x0000_0200 | 0x0000_2000;

/// `SDL_HINT_NORMAL`: an environment variable of the same name wins over it, as it does for the
/// emulator, which sets its hints this way.
const HINT_NORMAL: c_int = 1;
/// `SDL_HINT_OVERRIDE`: the launch environment's `SDL_` variables, which SDL would have read
/// from the process's own environment.
const HINT_OVERRIDE: c_int = 2;

/// `RTLD_NOLOAD` (glibc and musl): open a library only when it is loaded already.
const RTLD_NOLOAD: c_int = 0x4;

/// The bare names (`libSDL3.so.0`) the dynamic loader's own search answered in this process.
static FOUND_BY_NAME: Mutex<Vec<String>> = Mutex::new(Vec::new());

type JoystickId = u32;

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data: [u8; 16],
}

/// The functions used, resolved from one library.
struct Api {
    set_hint: unsafe extern "C" fn(*const c_char, *const c_char, c_int) -> bool,
    init: unsafe extern "C" fn(u32) -> bool,
    quit: unsafe extern "C" fn(),
    get_error: unsafe extern "C" fn() -> *const c_char,
    update_joysticks: unsafe extern "C" fn(),
    get_joysticks: unsafe extern "C" fn(*mut c_int) -> *mut JoystickId,
    free: unsafe extern "C" fn(*mut c_void),
    guid_for_id: unsafe extern "C" fn(JoystickId) -> Guid,
    vendor_for_id: unsafe extern "C" fn(JoystickId) -> u16,
    product_for_id: unsafe extern "C" fn(JoystickId) -> u16,
    name_for_id: unsafe extern "C" fn(JoystickId) -> *const c_char,
    gamepad_type_for_id: unsafe extern "C" fn(JoystickId) -> c_int,
    open_joystick: unsafe extern "C" fn(JoystickId) -> *mut c_void,
    close_joystick: unsafe extern "C" fn(*mut c_void),
    serial: unsafe extern "C" fn(*mut c_void) -> *const c_char,
    player_index_for_id: unsafe extern "C" fn(JoystickId) -> c_int,
    mapping_for_id: unsafe extern "C" fn(JoystickId) -> *mut c_char,
    label_for_type: unsafe extern "C" fn(c_int, c_int) -> c_int,
    open_gamepad: unsafe extern "C" fn(JoystickId) -> *mut c_void,
    close_gamepad: unsafe extern "C" fn(*mut c_void),
    gamepad_has_sensor: unsafe extern "C" fn(*mut c_void, c_int) -> bool,
}

/// The function `name` of `library`, which must have the type `T`.
///
/// # Safety
/// `T` must be the type of the C function called `name`, and the library must stay loaded for as
/// long as the returned pointer is called.
unsafe fn symbol<T: Copy>(library: &Library, name: &str) -> Result<T, EnumerateError> {
    let terminated = format!("{name}\0");
    // SAFETY: the caller promises `T` is the function's type.
    let found = unsafe { library.get::<T>(terminated.as_bytes()) };
    found
        .map(|symbol| *symbol)
        .map_err(|_| EnumerateError::new(format!("the library has no `{name}`, so it is not SDL3")))
}

impl Api {
    /// # Safety
    /// `library` must be kept loaded for as long as the functions are called.
    unsafe fn load(library: &Library) -> Result<Self, EnumerateError> {
        // SAFETY: each type below is the declaration in SDL3's headers of the function named,
        // and the caller keeps the library loaded.
        unsafe {
            Ok(Self {
                set_hint: symbol(library, "SDL_SetHintWithPriority")?,
                init: symbol(library, "SDL_Init")?,
                quit: symbol(library, "SDL_Quit")?,
                get_error: symbol(library, "SDL_GetError")?,
                update_joysticks: symbol(library, "SDL_UpdateJoysticks")?,
                get_joysticks: symbol(library, "SDL_GetJoysticks")?,
                free: symbol(library, "SDL_free")?,
                guid_for_id: symbol(library, "SDL_GetJoystickGUIDForID")?,
                vendor_for_id: symbol(library, "SDL_GetJoystickVendorForID")?,
                product_for_id: symbol(library, "SDL_GetJoystickProductForID")?,
                name_for_id: symbol(library, "SDL_GetJoystickNameForID")?,
                gamepad_type_for_id: symbol(library, "SDL_GetGamepadTypeForID")?,
                open_joystick: symbol(library, "SDL_OpenJoystick")?,
                close_joystick: symbol(library, "SDL_CloseJoystick")?,
                serial: symbol(library, "SDL_GetJoystickSerial")?,
                player_index_for_id: symbol(library, "SDL_GetJoystickPlayerIndexForID")?,
                mapping_for_id: symbol(library, "SDL_GetGamepadMappingForID")?,
                label_for_type: symbol(library, "SDL_GetGamepadButtonLabelForType")?,
                open_gamepad: symbol(library, "SDL_OpenGamepad")?,
                close_gamepad: symbol(library, "SDL_CloseGamepad")?,
                gamepad_has_sensor: symbol(library, "SDL_GamepadHasSensor")?,
            })
        }
    }

    /// SDL's last error, as text.
    fn error(&self) -> String {
        // SAFETY: `SDL_GetError` takes nothing and returns a string SDL owns, valid until the
        // next SDL call on this thread.
        text(unsafe { (self.get_error)() }).unwrap_or_else(|| "SDL gave no reason".to_owned())
    }
}

/// The text of a C string SDL owns, or `None` for a null pointer.
fn text(pointer: *const c_char) -> Option<String> {
    if pointer.is_null() {
        return None;
    }
    // SAFETY: SDL returns null or a NUL-terminated string that outlives this call.
    Some(
        unsafe { CStr::from_ptr(pointer) }
            .to_string_lossy()
            .into_owned(),
    )
}

/// An error and what caused it, as the dynamic loader says it (`libloading` keeps its message in the
/// source of the error).
fn reason(err: &dyn std::error::Error) -> String {
    let mut said = err.to_string();
    let mut source = err.source();
    while let Some(cause) = source {
        said.push_str(": ");
        said.push_str(&cause.to_string());
        source = cause.source();
    }
    said
}

/// SDL started, and stopped again when this is dropped.
struct Started<'a>(&'a Api);

impl Drop for Started<'_> {
    fn drop(&mut self) {
        // SAFETY: `SDL_Quit` is called once for the `SDL_Init` that succeeded.
        unsafe { (self.0.quit)() }
    }
}

/// The pads the copy of libSDL3 at `path` lists, started with `setup`'s hints and environment.
pub(super) fn enumerate(path: &Path, setup: &Setup) -> Result<Vec<ConnectedPad>, EnumerateError> {
    let bare = bare_name(path);
    if let Some(name) = bare
        && already_answers(name)
    {
        return Err(EnumerateError::new(format!(
            "{name}: a copy of libSDL3 loaded earlier, an emulator's own, answers to that name, so \
             the dynamic loader would hand it back and not search for the host's"
        )));
    }
    // SAFETY: loading a library runs its initialisers, which is the point: it is the
    // emulator's own libSDL3, or the host's.
    let library = unsafe { Library::new(path) }.map_err(|err| {
        EnumerateError::new(format!(
            "{} does not load: {}",
            path.display(),
            reason(&err)
        ))
    })?;
    // SAFETY: the library is leaked below, so it outlives every call through the functions.
    let api = unsafe { Api::load(&library) }
        .map_err(|err| EnumerateError::new(format!("{}: {err}", path.display())))?;
    if let Some(name) = bare {
        let mut found = FOUND_BY_NAME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !found.iter().any(|known| known == name) {
            found.push(name.to_owned());
        }
    }
    let listed = list(&api, setup);
    // SDL starts threads and keeps state in the library that `SDL_Quit` does not promise to end,
    // so the library stays loaded for the rest of the process, as a program's own would.
    std::mem::forget(library);
    listed.map_err(|err| EnumerateError::new(format!("{}: {err}", path.display())))
}

/// The name of `path` when it is a bare file name, which the dynamic loader searches for.
fn bare_name(path: &Path) -> Option<&str> {
    path.to_str().filter(|name| !name.contains('/'))
}

/// Whether a library emukeep did not find by `name` is loaded already and answers to it. glibc
/// matches a bare name against the soname of every library loaded, and every libSDL3 has the same
/// soname, so an emulator's copy loaded earlier in this process would be handed back as the
/// host's. A name the loader's own search answered before is the host's, and is not refused.
fn already_answers(name: &str) -> bool {
    let found = FOUND_BY_NAME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if found.iter().any(|known| known == name) {
        return false;
    }
    drop(found);
    // SAFETY: with `RTLD_NOLOAD` nothing is loaded and no initialiser runs; the handle, when one
    // is returned, only takes a reference that dropping it gives back.
    let loaded = unsafe {
        libloading::os::unix::Library::open(
            Some(name),
            libloading::os::unix::RTLD_LAZY | RTLD_NOLOAD,
        )
    };
    loaded.is_ok()
}

fn list(api: &Api, setup: &Setup) -> Result<Vec<ConnectedPad>, EnumerateError> {
    let hints = setup.hints().iter().map(|hint| (hint, HINT_NORMAL));
    let env = setup.env().iter().map(|var| (var, HINT_OVERRIDE));
    for ((name, value), priority) in hints.chain(env) {
        let (Ok(name), Ok(value)) = (CString::new(name.as_str()), CString::new(value.as_str()))
        else {
            return Err(EnumerateError::new(format!(
                "the hint {name} holds a NUL character"
            )));
        };
        // SAFETY: both are NUL-terminated strings that live through the call. A hint SDL
        // declines (the environment wins over a normal one) is not an error.
        unsafe { (api.set_hint)(name.as_ptr(), value.as_ptr(), priority) };
    }
    // SAFETY: the hints are set, which SDL needs before it starts.
    if !unsafe { (api.init)(INIT_FLAGS) } {
        let err = EnumerateError::new(format!("SDL would not start: {}", api.error()));
        // SAFETY: SDL allows `SDL_Quit` after a failed start, and it stops what did start, as
        // the library stays loaded for the next target.
        unsafe { (api.quit)() };
        return Err(err);
    }
    let _started = Started(api);
    // SAFETY: SDL is started. Updating once makes it look at what is connected now.
    unsafe { (api.update_joysticks)() };
    let mut count: c_int = 0;
    // SAFETY: SDL is started and `count` is a place for an int.
    let ids = unsafe { (api.get_joysticks)(&raw mut count) };
    if ids.is_null() {
        return Err(EnumerateError::new(format!(
            "SDL could not list the joysticks: {}",
            api.error()
        )));
    }
    let count = usize::try_from(count).unwrap_or(0);
    // SAFETY: `SDL_GetJoysticks` returned `count` ids at `ids`.
    let found: Vec<JoystickId> = unsafe { std::slice::from_raw_parts(ids, count) }.to_vec();
    // SAFETY: the array came from SDL and is not used again; SDL asks for it to be freed with
    // `SDL_free`.
    unsafe { (api.free)(ids.cast()) };
    Ok(found
        .into_iter()
        .enumerate()
        .map(|(order, id)| describe(api, order, id))
        .collect())
}

/// The pad SDL lists as `id`, `order`th.
fn describe(api: &Api, order: usize, id: JoystickId) -> ConnectedPad {
    // SAFETY: SDL is started and `id` was just listed. Each call only reads.
    let (guid, vendor, product, name, kind) = unsafe {
        (
            (api.guid_for_id)(id),
            (api.vendor_for_id)(id),
            (api.product_for_id)(id),
            text((api.name_for_id)(id)),
            (api.gamepad_type_for_id)(id),
        )
    };
    ConnectedPad {
        order,
        guid: SdlGuid::from_bytes(guid.data),
        vendor,
        product,
        serial: serial_of(api, id),
        name: name.unwrap_or_default(),
        kind: pad_type(kind),
        details: details_of(api, id, kind),
    }
}

/// `SDL_GAMEPAD_BUTTON_SOUTH`, `EAST`, `WEST` and `NORTH`.
const FACE_BUTTONS: [c_int; 4] = [0, 1, 2, 3];

/// What SDL says of joystick `id`, a gamepad of SDL type number `kind`, beyond who it is.
fn details_of(api: &Api, id: JoystickId, kind: c_int) -> PadDetails {
    // SAFETY: SDL is started and `id` was just listed. `SDL_GetJoystickPlayerIndexForID` reads
    // and returns -1 for none.
    let index = unsafe { (api.player_index_for_id)(id) };
    // SAFETY: SDL is started and `id` is listed; the mapping is null for a joystick that is no
    // gamepad, and otherwise a string SDL allocated, which is copied and freed here.
    let mapping = unsafe {
        let raw = (api.mapping_for_id)(id);
        let copied = text(raw);
        if !raw.is_null() {
            (api.free)(raw.cast());
        }
        copied
    };
    PadDetails {
        player_index: u32::try_from(index).ok(),
        mapping: mapping.filter(|mapping| !mapping.is_empty()),
        labels: face_labels(api, kind),
        sensors: sensors_of(api, id),
    }
}

/// `SDL_SENSOR_ACCEL` to `SDL_SENSOR_GYRO_R`: an accelerometer or a gyro, of the pad or of the
/// left or right half of a pair of Joy-Cons.
const MOTION_SENSORS: [c_int; 6] = [1, 2, 3, 4, 5, 6];

/// Whether SDL reads a gyro or an accelerometer on joystick `id`; `None` when it cannot open it
/// as a gamepad.
fn sensors_of(api: &Api, id: JoystickId) -> Option<bool> {
    // SAFETY: SDL is started and `id` is listed; a null gamepad is a failure to open it, or a
    // joystick that is no gamepad.
    let gamepad = unsafe { (api.open_gamepad)(id) };
    if gamepad.is_null() {
        return None;
    }
    let found = MOTION_SENSORS
        .iter()
        // SAFETY: `gamepad` is open until it is closed below; the call only reads.
        .any(|sensor| unsafe { (api.gamepad_has_sensor)(gamepad, *sensor) });
    // SAFETY: `gamepad` was opened above and is closed once.
    unsafe { (api.close_gamepad)(gamepad) };
    Some(found)
}

/// The letters SDL prints on a pad of type `kind`'s four face buttons, or `None` when SDL gives
/// one no letter. A PlayStation pad's cross counts as an A, its circle as a B, and so on.
fn face_labels(api: &Api, kind: c_int) -> Option<FaceLabels> {
    let label = |button: c_int| {
        // SAFETY: a pure lookup in SDL's tables, which needs SDL to be loaded and no more.
        match unsafe { (api.label_for_type)(kind, button) } {
            1 | 5 => Some(Face::A),
            2 | 6 => Some(Face::B),
            3 | 7 => Some(Face::X),
            4 | 8 => Some(Face::Y),
            _ => None,
        }
    };
    let [south, east, west, north] = FACE_BUTTONS.map(label);
    Some(FaceLabels {
        south: south?,
        east: east?,
        west: west?,
        north: north?,
    })
}

/// The serial of joystick `id`, which SDL gives only for one that is open; `None` when it reports
/// none (a DS4 over HIDAPI reports its MAC, most pads nothing).
fn serial_of(api: &Api, id: JoystickId) -> Option<String> {
    // SAFETY: SDL is started and `id` is listed; a null joystick is a failure to open it.
    let joystick = unsafe { (api.open_joystick)(id) };
    if joystick.is_null() {
        return None;
    }
    // SAFETY: `joystick` is open until it is closed below, and the string is copied before.
    let serial = text(unsafe { (api.serial)(joystick) });
    // SAFETY: `joystick` was opened above and is not used again.
    unsafe { (api.close_joystick)(joystick) };
    serial.filter(|serial| !serial.is_empty())
}

/// The type for SDL's `SDL_GamepadType` number; a number SDL3 does not have yet is `Unknown`.
fn pad_type(number: c_int) -> PadType {
    match number {
        1 => PadType::Standard,
        2 => PadType::Xbox360,
        3 => PadType::XboxOne,
        4 => PadType::Ps3,
        5 => PadType::Ps4,
        6 => PadType::Ps5,
        7 => PadType::SwitchPro,
        8 => PadType::JoyConLeft,
        9 => PadType::JoyConRight,
        10 => PadType::JoyConPair,
        11 => PadType::GameCube,
        12 => PadType::Steam,
        _ => PadType::Unknown,
    }
}
