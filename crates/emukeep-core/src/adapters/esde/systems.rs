use std::path::Path;

use crate::adapters::AdapterError;
use crate::adapters::codec::XmlDocument;

const SHIPPED: &str = include_str!("shipped/es_systems.xml");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EsSystem {
    pub name: String,
    pub path: String,
    pub extensions: Vec<String>,
    pub commands: Vec<EsCommand>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EsCommand {
    pub label: String,
    pub command: String,
}

impl EsSystem {
    pub fn lists(&self, extension: &str) -> bool {
        let wanted = extension.to_lowercase();
        self.extensions.contains(&wanted)
    }
}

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
