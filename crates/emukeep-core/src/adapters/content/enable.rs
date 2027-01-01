use crate::adapters::codec::{self, Format};
use crate::adapters::inilines::append;
use crate::adapters::{AdapterError, OpenFile};

pub(in crate::adapters) trait IniDialect {
    fn values(&self, text: &str, section: &str, key: &str) -> Vec<String>;

    fn place_of(&self, text: &str, section: &str, key: &str) -> (String, String);
}

pub(in crate::adapters) fn with_enable_line(
    ini: &dyn IniDialect,
    text: &str,
    section: &str,
    name: &str,
    written: &str,
) -> String {
    if ini
        .values(text, section, "Enable")
        .iter()
        .any(|value| value == name)
    {
        return text.to_owned();
    }
    let (section, _) = ini.place_of(text, section, "Enable");
    append(text, &section, &[format!("Enable = {written}")])
}

pub(in crate::adapters) fn reopen(settings: &mut OpenFile, text: &str) -> Result<(), AdapterError> {
    let path = settings.path.display().to_string();
    settings.codec = codec::open(Format::Ini, &path, text)?;
    Ok(())
}
