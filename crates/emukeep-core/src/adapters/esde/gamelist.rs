use crate::adapters::AdapterError;
use crate::adapters::codec::{Codec, XmlDocument};
use crate::intent::{NativeKey, Value};

const FILE: &str = "gamelist.xml";
const GAMES: &str = "gameList";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameEntry {
    pub index: usize,
    pub path: String,
    pub name: Option<String>,
    pub emulator: Option<String>,
}

impl GameEntry {
    pub fn file(&self) -> Option<&str> {
        self.path.strip_prefix("./")
    }
}

pub struct Gamelist {
    doc: XmlDocument,
}

impl Gamelist {
    pub fn parse(text: &str) -> Result<Self, AdapterError> {
        Ok(Self {
            doc: XmlDocument::open(FILE, text)?,
        })
    }

    pub fn system_emulator(&self) -> Result<Option<String>, AdapterError> {
        let key = NativeKey::new(FILE, Some("alternativeEmulator"), "label");
        Ok(self
            .doc
            .text(&key)?
            .filter(|label| !label.trim().is_empty()))
    }

    pub fn games(&self) -> Result<Vec<GameEntry>, AdapterError> {
        let rows = self
            .doc
            .elements_text(Some(GAMES), "game", &["path", "name", "altemulator"])?;
        Ok(rows
            .into_iter()
            .enumerate()
            .filter_map(|(index, mut row)| {
                let emulator = row.pop()?;
                let name = row.pop()?;
                let path = row.pop()??;
                Some(GameEntry {
                    index,
                    path,
                    name,
                    emulator: emulator.filter(|label| !label.trim().is_empty()),
                })
            })
            .collect())
    }

    pub fn set_path(&mut self, index: usize, path: &str) -> Result<(), AdapterError> {
        self.set(index, "path", path)
    }

    pub fn set_name(&mut self, index: usize, name: &str) -> Result<(), AdapterError> {
        self.set(index, "name", name)
    }

    pub fn empty() -> Result<Self, AdapterError> {
        Self::parse("<?xml version=\"1.0\"?>\n<gameList>\n</gameList>\n")
    }

    pub fn add(&mut self, path: &str, name: &str, emulator: &str) -> Result<(), AdapterError> {
        let index = self.doc.count(Some(GAMES), "game")?;
        self.set(index, "path", path)?;
        self.set(index, "name", name)?;
        self.set(index, "altemulator", emulator)
    }

    pub fn remove(&mut self, index: usize) -> Result<(), AdapterError> {
        Ok(self.doc.remove_element(Some(GAMES), "game", index)?)
    }

    pub fn text(&self) -> &str {
        self.doc.render()
    }

    fn set(&mut self, index: usize, field: &str, value: &str) -> Result<(), AdapterError> {
        let key = NativeKey::new(FILE, Some(&format!("{GAMES}/game/{index}")), field);
        Ok(self.doc.set(&key, &Value::String(value.to_owned()))?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "<?xml version=\"1.0\"?>\n<alternativeEmulator>\n\t<label>DuckStation (Standalone)</label>\n</alternativeEmulator>\n<gameList>\n\t<game>\n\t\t<path>./A (Disc 1).chd</path>\n\t\t<name>A (Disc 1)</name>\n\t\t<desc>Keep &amp; me</desc>\n\t</game>\n\t<game>\n\t\t<path>./A (Disc 2).chd</path>\n\t\t<altemulator>PCSX2</altemulator>\n\t</game>\n</gameList>\n";

    #[test]
    fn the_system_emulator_and_the_games_are_read() {
        let list = Gamelist::parse(LIST).unwrap();

        assert_eq!(
            list.system_emulator().unwrap().as_deref(),
            Some("DuckStation (Standalone)")
        );
        let games = list.games().unwrap();
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].file(), Some("A (Disc 1).chd"));
        assert_eq!(games[0].name.as_deref(), Some("A (Disc 1)"));
        assert_eq!(games[1].emulator.as_deref(), Some("PCSX2"));
        assert_eq!(games[1].name, None);
    }

    #[test]
    fn a_list_with_no_alternative_emulator_has_none_and_an_empty_list_no_games() {
        let list = Gamelist::parse("<?xml version=\"1.0\"?>\n<gameList />\n").unwrap();
        assert_eq!(list.system_emulator().unwrap(), None);
        assert!(list.games().unwrap().is_empty());
    }

    #[test]
    fn a_game_is_added_after_the_others_with_its_own_emulator_and_nothing_else_changes() {
        let mut list = Gamelist::parse(LIST).unwrap();

        list.add(
            "./Game & Co.ps3",
            "Game & Co",
            "RPCS3 Game Serial (Standalone)",
        )
        .unwrap();

        let games = list.games().unwrap();
        assert_eq!(games.len(), 3);
        assert_eq!(games[2].file(), Some("Game & Co.ps3"));
        assert_eq!(games[2].name.as_deref(), Some("Game & Co"));
        assert_eq!(
            games[2].emulator.as_deref(),
            Some("RPCS3 Game Serial (Standalone)")
        );
        assert!(
            list.text()
                .starts_with(&LIST[..LIST.len() - "</gameList>\n".len()])
        );
        assert_eq!(
            list.system_emulator().unwrap().as_deref(),
            Some("DuckStation (Standalone)")
        );
    }

    #[test]
    fn a_game_is_added_to_an_empty_list_and_to_a_list_that_is_not_there_yet() {
        for start in [
            Gamelist::parse("<?xml version=\"1.0\"?>\n<gameList />\n").unwrap(),
            Gamelist::parse("<?xml version=\"1.0\"?>\n<gameList>\n</gameList>\n").unwrap(),
            Gamelist::empty().unwrap(),
        ] {
            let mut list = start;

            list.add("./Game.iso", "Game", "RPCS3 ISO (Standalone)")
                .unwrap();

            let games = list.games().unwrap();
            assert_eq!(games.len(), 1, "{}", list.text());
            assert_eq!(games[0].file(), Some("Game.iso"));
            assert_eq!(games[0].emulator.as_deref(), Some("RPCS3 ISO (Standalone)"));
        }
    }

    #[test]
    fn a_merge_edit_changes_the_path_and_name_and_drops_the_other_game_and_nothing_else() {
        let mut list = Gamelist::parse(LIST).unwrap();

        list.set_path(0, "./A.m3u").unwrap();
        list.set_name(0, "A").unwrap();
        list.remove(1).unwrap();

        assert_eq!(
            list.text(),
            "<?xml version=\"1.0\"?>\n<alternativeEmulator>\n\t<label>DuckStation (Standalone)</label>\n</alternativeEmulator>\n<gameList>\n\t<game>\n\t\t<path>./A.m3u</path>\n\t\t<name>A</name>\n\t\t<desc>Keep &amp; me</desc>\n\t</game>\n</gameList>\n"
        );
    }
}
