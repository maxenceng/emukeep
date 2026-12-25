//! One system's `gamelist.xml`: the games it lists and the few edits a merge makes. Every other
//! byte of the file stays as it is, `<alternativeEmulator>` and the games' own fields included.

use crate::adapters::AdapterError;
use crate::adapters::codec::{Codec, XmlDocument};
use crate::intent::{NativeKey, Value};

const FILE: &str = "gamelist.xml";
const GAMES: &str = "gameList";

/// One `<game>` of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameEntry {
    /// Where the game stands in the list now; an edit that removes a game moves the later ones up.
    pub index: usize,
    /// The `<path>` as written: `./Chrono Cross (USA).m3u`.
    pub path: String,
    pub name: Option<String>,
    /// The `<altemulator>` label of a game that is not started with the system's emulator.
    pub emulator: Option<String>,
}

impl GameEntry {
    /// The file the entry names, when its path is relative to the system's folder (`./name`).
    pub fn file(&self) -> Option<&str> {
        self.path.strip_prefix("./")
    }
}

/// A `gamelist.xml` in memory.
pub struct Gamelist {
    doc: XmlDocument,
}

impl Gamelist {
    pub fn parse(text: &str) -> Result<Self, AdapterError> {
        Ok(Self {
            doc: XmlDocument::open(FILE, text)?,
        })
    }

    /// The label of the emulator the system starts its games with instead of its default, when
    /// the list names one.
    pub fn system_emulator(&self) -> Result<Option<String>, AdapterError> {
        let key = NativeKey::new(FILE, Some("alternativeEmulator"), "label");
        Ok(self
            .doc
            .text(&key)?
            .filter(|label| !label.trim().is_empty()))
    }

    /// Every game, in list order.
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

    /// Points the game at `index` at `path`.
    pub fn set_path(&mut self, index: usize, path: &str) -> Result<(), AdapterError> {
        self.set(index, "path", path)
    }

    /// Renames the game at `index`.
    pub fn set_name(&mut self, index: usize, name: &str) -> Result<(), AdapterError> {
        self.set(index, "name", name)
    }

    /// A list with no game in it, for a system that has none yet.
    pub fn empty() -> Self {
        Self::parse("<?xml version=\"1.0\"?>\n<gameList>\n</gameList>\n")
            .expect("an empty list parses")
    }

    /// Adds a game after the others: its `path` (`./Game.ps3`), its name, and the label of the
    /// command ES-DE starts it with, whatever the system's own emulator is.
    pub fn add(&mut self, path: &str, name: &str, emulator: &str) -> Result<(), AdapterError> {
        let index = self.doc.count(Some(GAMES), "game")?;
        self.set(index, "path", path)?;
        self.set(index, "name", name)?;
        self.set(index, "altemulator", emulator)
    }

    /// Removes the game at `index` whole.
    pub fn remove(&mut self, index: usize) -> Result<(), AdapterError> {
        Ok(self.doc.remove_element(Some(GAMES), "game", index)?)
    }

    /// The file as it is now.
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
            Gamelist::empty(),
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
