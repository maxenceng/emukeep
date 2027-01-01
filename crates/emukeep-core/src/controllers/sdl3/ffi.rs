use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::Path;
use std::sync::Mutex;

use libloading::Library;

use crate::controllers::{ConnectedPad, EnumerateError, PadDetails, PadType, SdlGuid, Setup};
use crate::layout::{Face, FaceLabels};

const INIT_FLAGS: u32 = 0x0000_0200 | 0x0000_2000;

const HINT_NORMAL: c_int = 1;
const HINT_OVERRIDE: c_int = 2;

const RTLD_NOLOAD: c_int = 0x4;

static FOUND_BY_NAME: Mutex<Vec<String>> = Mutex::new(Vec::new());

type JoystickId = u32;

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data: [u8; 16],
}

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

unsafe fn symbol<T: Copy>(library: &Library, name: &str) -> Result<T, EnumerateError> {
    let terminated = format!("{name}\0");
    let found = unsafe { library.get::<T>(terminated.as_bytes()) };
    found
        .map(|symbol| *symbol)
        .map_err(|_| EnumerateError::new(format!("the library has no `{name}`, so it is not SDL3")))
}

impl Api {
    unsafe fn load(library: &Library) -> Result<Self, EnumerateError> {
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

    fn error(&self) -> String {
        text(unsafe { (self.get_error)() }).unwrap_or_else(|| "SDL gave no reason".to_owned())
    }
}

fn text(pointer: *const c_char) -> Option<String> {
    if pointer.is_null() {
        return None;
    }
    Some(
        unsafe { CStr::from_ptr(pointer) }
            .to_string_lossy()
            .into_owned(),
    )
}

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

struct Started<'a>(&'a Api);

impl Drop for Started<'_> {
    fn drop(&mut self) {
        unsafe { (self.0.quit)() }
    }
}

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
    let library = unsafe { Library::new(path) }.map_err(|err| {
        EnumerateError::new(format!(
            "{} does not load: {}",
            path.display(),
            reason(&err)
        ))
    })?;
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
    std::mem::forget(library);
    listed.map_err(|err| EnumerateError::new(format!("{}: {err}", path.display())))
}

fn bare_name(path: &Path) -> Option<&str> {
    path.to_str().filter(|name| !name.contains('/'))
}

fn already_answers(name: &str) -> bool {
    let found = FOUND_BY_NAME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if found.iter().any(|known| known == name) {
        return false;
    }
    drop(found);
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
        unsafe { (api.set_hint)(name.as_ptr(), value.as_ptr(), priority) };
    }
    if !unsafe { (api.init)(INIT_FLAGS) } {
        let err = EnumerateError::new(format!("SDL would not start: {}", api.error()));
        unsafe { (api.quit)() };
        return Err(err);
    }
    let _started = Started(api);
    unsafe { (api.update_joysticks)() };
    let mut count: c_int = 0;
    let ids = unsafe { (api.get_joysticks)(&raw mut count) };
    if ids.is_null() {
        return Err(EnumerateError::new(format!(
            "SDL could not list the joysticks: {}",
            api.error()
        )));
    }
    let count = usize::try_from(count).unwrap_or(0);
    let found: Vec<JoystickId> = unsafe { std::slice::from_raw_parts(ids, count) }.to_vec();
    unsafe { (api.free)(ids.cast()) };
    Ok(found
        .into_iter()
        .enumerate()
        .map(|(order, id)| describe(api, order, id))
        .collect())
}

fn describe(api: &Api, order: usize, id: JoystickId) -> ConnectedPad {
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

const FACE_BUTTONS: [c_int; 4] = [0, 1, 2, 3];

fn details_of(api: &Api, id: JoystickId, kind: c_int) -> PadDetails {
    let index = unsafe { (api.player_index_for_id)(id) };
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

const MOTION_SENSORS: [c_int; 6] = [1, 2, 3, 4, 5, 6];

fn sensors_of(api: &Api, id: JoystickId) -> Option<bool> {
    let gamepad = unsafe { (api.open_gamepad)(id) };
    if gamepad.is_null() {
        return None;
    }
    let found = MOTION_SENSORS
        .iter()
        .any(|sensor| unsafe { (api.gamepad_has_sensor)(gamepad, *sensor) });
    unsafe { (api.close_gamepad)(gamepad) };
    Some(found)
}

fn face_labels(api: &Api, kind: c_int) -> Option<FaceLabels> {
    let label = |button: c_int| match unsafe { (api.label_for_type)(kind, button) } {
        1 | 5 => Some(Face::A),
        2 | 6 => Some(Face::B),
        3 | 7 => Some(Face::X),
        4 | 8 => Some(Face::Y),
        _ => None,
    };
    let [south, east, west, north] = FACE_BUTTONS.map(label);
    Some(FaceLabels {
        south: south?,
        east: east?,
        west: west?,
        north: north?,
    })
}

fn serial_of(api: &Api, id: JoystickId) -> Option<String> {
    let joystick = unsafe { (api.open_joystick)(id) };
    if joystick.is_null() {
        return None;
    }
    let serial = text(unsafe { (api.serial)(joystick) });
    unsafe { (api.close_joystick)(joystick) };
    serial.filter(|serial| !serial.is_empty())
}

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
