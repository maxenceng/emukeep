//! ES-DE's systems: what `es_systems.xml` says of each, from the copy compiled in (ES-DE 3.5.0,
//! the Linux file its AppImage ships) with `custom_systems/es_systems.xml` laid over it. A system
//! of the custom file replaces the compiled-in system of the same name whole, as ES-DE does.

use std::path::Path;

use crate::adapters::AdapterError;
use crate::adapters::codec::XmlDocument;

/// The Linux `es_systems.xml` of ES-DE 3.5.0, unchanged.
const SHIPPED: &str = include_str!("shipped/es_systems.xml");

/// One ES-DE system, as `es_systems.xml` describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EsSystem {
    /// The system's name, which names its folder in the ROM and media folders and its gamelist.
    pub name: String,
    /// The `<path>` as written, where `%ROMPATH%` is the ROM folder.
    pub path: String,
    /// The extensions ES-DE lists, lowercase, each with its dot: `.m3u`.
    pub extensions: Vec<String>,
    /// The commands the system can start a game with, the first being the default.
    pub commands: Vec<EsCommand>,
}

/// One `<command>` of a system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EsCommand {
    pub label: String,
    pub command: String,
}

impl EsSystem {
    /// Whether ES-DE lists `extension` (with its dot, any case) for the system.
    pub fn lists(&self, extension: &str) -> bool {
        let wanted = extension.to_lowercase();
        self.extensions.iter().any(|listed| *listed == wanted)
    }
}

/// The compiled-in systems with the custom file's laid over them. `custom` is the text of
/// `custom_systems/es_systems.xml` and where it was read from, when there is one.
pub(super) fn systems(custom: Option<(&Path, &str)>) -> Result<Vec<EsSystem>, AdapterError> {
    let mut systems = parse("es_systems.xml", SHIPPED)?;
    if let Some((path, text)) = custom {
        let name = path.display().to_string();
        for system in parse(&name, text)? {
            match systems.iter_mut().find(|held| held.name == system.name) {
                Some(held) => *held = system,
                None => systems.push(system),
            }
        }
    }
    Ok(systems)
}

fn parse(file: &str, text: &str) -> Result<Vec<EsSystem>, AdapterError> {
    let doc = XmlDocument::open(file, text)?;
    let mut found = Vec::new();
    for at in 0..doc.count(Some("systemList"), "system")? {
        let system = format!("systemList/system/{at}");
        let field = |name: &str| doc.element_text(&format!("{system}/{name}"));
        let (Some(name), Some(path)) = (field("name")?, field("path")?) else {
            continue;
        };
        let mut commands = Vec::new();
        for command in 0..doc.count(Some(&system), "command")? {
            let section = format!("{system}/command/{command}");
            let label = doc.attribute(&section, "label")?.unwrap_or_default();
            if let Some(text) = doc.element_text(&section)? {
                commands.push(EsCommand {
                    label,
                    command: text.trim().to_owned(),
                });
            }
        }
        found.push(EsSystem {
            name: name.trim().to_owned(),
            path: path.trim().to_owned(),
            extensions: field("extension")?
                .unwrap_or_default()
                .split_whitespace()
                .map(str::to_lowercase)
                .collect(),
            commands,
        });
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn system<'a>(systems: &'a [EsSystem], name: &str) -> &'a EsSystem {
        systems.iter().find(|s| s.name == name).expect("the system")
    }

    #[test]
    fn the_compiled_in_file_lists_m3u_for_psx_but_not_for_3do_or_neogeocd() {
        let all = systems(None).unwrap();

        assert!(all.len() > 150);
        assert!(system(&all, "psx").lists(".m3u"));
        assert!(system(&all, "psx").lists(".M3U"));
        assert!(!system(&all, "3do").lists(".m3u"));
        assert!(!system(&all, "neogeocd").lists(".m3u"));
        assert_eq!(system(&all, "psx").path, "%ROMPATH%/psx");
        assert_eq!(system(&all, "psx").commands[0].label, "Beetle PSX");
        assert!(
            system(&all, "psx").commands[0]
                .command
                .contains("mednafen_psx_libretro.so")
        );
    }

    #[test]
    fn a_custom_system_replaces_the_compiled_in_one_whole_and_a_new_one_is_added() {
        let custom = "<systemList>\n<system>\n<name>psx</name>\n<path>%ROMPATH%/psx</path>\n<extension>.chd .CHD</extension>\n<command label=\"Mine\">/bin/echo %ROM%</command>\n</system>\n<system>\n<name>mine</name>\n<path>~/mine</path>\n<extension>.x</extension>\n</system>\n</systemList>\n";

        let all = systems(Some((Path::new("custom/es_systems.xml"), custom))).unwrap();

        let psx = system(&all, "psx");
        assert!(!psx.lists(".m3u"), "the custom list is the whole list");
        assert_eq!(psx.commands.len(), 1);
        assert_eq!(psx.commands[0].label, "Mine");
        assert_eq!(system(&all, "mine").path, "~/mine");
        assert!(system(&all, "saturn").lists(".m3u"), "the others stay");
    }

    #[test]
    fn a_custom_file_that_is_not_xml_is_refused() {
        let err = systems(Some((Path::new("c.xml"), "<systemList>"))).unwrap_err();
        assert!(err.to_string().contains("c.xml"), "{err}");
    }
}
