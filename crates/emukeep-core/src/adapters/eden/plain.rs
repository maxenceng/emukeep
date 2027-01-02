use super::CONFIG;
use crate::adapters::AdapterError;
use crate::adapters::adapter::OpenFile;
use crate::adapters::codec::{self, Codec, CodecError, Format};
use crate::intent::{NativeKey, Value};

pub(super) const SECTION: &str = "Controls";

pub(super) fn edit(
    file: &mut OpenFile,
    change: impl FnOnce(&mut dyn Codec) -> Result<(), CodecError>,
) -> Result<(), AdapterError> {
    let mut plain = codec::open(Format::QtIni, CONFIG, file.codec.render())?;
    change(plain.as_mut())?;
    file.codec = file.codec.reopen(plain.render())?;
    Ok(())
}

pub(super) fn key(name: &str) -> NativeKey {
    NativeKey::new(CONFIG, Some(SECTION), name)
}

pub(super) fn write(
    plain: &mut dyn Codec,
    name: &str,
    value: Option<&Value>,
) -> Result<(), CodecError> {
    plain.unset(&key(&format!("{name}\\use_global")))?;
    match value {
        Some(value) => plain.set(&key(name), value),
        None => plain.unset(&key(name)),
    }
}
