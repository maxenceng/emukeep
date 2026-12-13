use crate::adapters::codec::{self, Format};
use crate::adapters::inilines::append;
use crate::adapters::{AdapterError, OpenFile};

/// How an emulator reads the names in its INI files, which decides whether a name is already
/// there and what to call a section that is written.
pub(in crate::adapters) trait IniDialect {
    /// The values `key` of `section` has, one for each line it is on, as the emulator reads them.
    fn values(&self, text: &str, section: &str, key: &str) -> Vec<String>;

    /// The section and key to write `key` of `section` under: as the file spells them when it
    /// has them, else as given.
    fn place_of(&self, text: &str, section: &str, key: &str) -> (String, String);
}

/// `text` with the line `Enable = <written>` at the end of `section`, as the file spells the
/// section, unless `section` already has an `Enable` line whose value is `name`. The other
/// `Enable` lines stay, and so does everything else.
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

/// Makes `settings` hold `text`, which was made of what it rendered. Its path stays, so saving
/// it writes the same file.
pub(in crate::adapters) fn reopen(settings: &mut OpenFile, text: &str) -> Result<(), AdapterError> {
    let path = settings.path.display().to_string();
    settings.codec = codec::open(Format::Ini, &path, text)?;
    Ok(())
}
