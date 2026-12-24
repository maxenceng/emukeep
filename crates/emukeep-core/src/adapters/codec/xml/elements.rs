//! Whole repeated elements: reading one's text, removing one and adding one. ES-DE's
//! `gamelist.xml` is a list of `<game>` elements, and a merge drops some and moves others.

use super::{CodecError, Located, Plan, XmlDocument, escape, indent_unit, path, valid_name};
use super::{eol_of, line_next, line_start, only_blank_before, splice};
use crate::intent::NativeKey;

impl XmlDocument {
    /// The text of the element a section path names, as the file has it with entities resolved;
    /// `None` when the path leads nowhere. An element that holds elements is refused.
    pub fn element_text(&self, section: &str) -> Result<Option<String>, CodecError> {
        let segments = path::segments(Some(section));
        let Some((last, parents)) = segments.split_last() else {
            return Ok(None);
        };
        // The last name (and its number) is read as a key of its parent.
        let (name, parents) = match path::index(last) {
            Some(_) => match parents.split_last() {
                Some((name, rest)) => (name, rest),
                None => return Ok(None),
            },
            None => (last, parents),
        };
        let number = path::index(last).unwrap_or(0);
        let Located::Found(scope) = self.locate(parents)? else {
            return Ok(None);
        };
        let Some(element) = scope.kids.iter().filter(|e| e.name == *name).nth(number) else {
            return Ok(None);
        };
        self.content(element).map(Some)
    }

    /// For each element called `name` inside `section`, in order, the text of its child elements
    /// called `children` (the first of each; `None` where it has none): one pass over the file,
    /// where reading each by its number would search the list again every time.
    pub fn elements_text(
        &self,
        section: Option<&str>,
        name: &str,
        children: &[&str],
    ) -> Result<Vec<Vec<Option<String>>>, CodecError> {
        let segments = path::segments(section);
        let Located::Found(scope) = self.locate(&segments)? else {
            return Ok(Vec::new());
        };
        scope
            .kids
            .iter()
            .filter(|e| e.name == name)
            .map(|element| {
                children
                    .iter()
                    .map(|child| {
                        element
                            .children
                            .iter()
                            .find(|e| e.name == *child)
                            .map(|e| self.content(e))
                            .transpose()
                    })
                    .collect()
            })
            .collect()
    }

    /// The attribute `name` of the element a section path names, with entities resolved.
    pub fn attribute(&self, section: &str, name: &str) -> Result<Option<String>, CodecError> {
        self.text(&NativeKey::new("", Some(section), &format!("@{name}")))
    }

    /// Removes the `number`th element called `name` (from 0) inside `section`, whole lines when it
    /// stands on lines of its own. Nothing happens when there is no such element.
    pub fn remove_element(
        &mut self,
        section: Option<&str>,
        name: &str,
        number: usize,
    ) -> Result<(), CodecError> {
        let segments = path::segments(section);
        let Located::Found(scope) = self.locate(&segments)? else {
            return Ok(());
        };
        let Some(element) = scope.kids.iter().filter(|e| e.name == name).nth(number) else {
            return Ok(());
        };
        let alone = only_blank_before(&self.text, element.start)
            && self.text[element.end..line_next(&self.text, element.end)]
                .trim()
                .is_empty();
        let range = if alone {
            line_start(&self.text, element.start)..line_next(&self.text, element.end)
        } else {
            element.start..element.end
        };
        splice(&mut self.text, range, "");
        self.reparse()
    }

    /// Adds an element `name` holding one child element for each of `children` (name and text) as
    /// the last element of `section`, indented like its siblings; a self-closed section is opened.
    pub fn insert_element(
        &mut self,
        section: Option<&str>,
        name: &str,
        children: &[(&str, &str)],
    ) -> Result<(), CodecError> {
        let segments = path::segments(section);
        let Located::Found(scope) = self.locate(&segments)? else {
            return Err(CodecError::new(
                &self.file,
                format!("there is no `{}` to add `{name}` to", section.unwrap_or("")),
            ));
        };
        for part in std::iter::once(name).chain(children.iter().map(|(child, _)| *child)) {
            if !valid_name(part) {
                return Err(CodecError::new(
                    &self.file,
                    format!("`{part}` cannot be an element name"),
                ));
            }
        }
        let unit = indent_unit(&self.text, &self.roots);
        let eol = eol_of(&self.text);
        let (_, indent) = self.indents(scope, &unit);
        let mut element = format!("<{name}>");
        for (child, text) in children {
            element.push_str(&format!(
                "{eol}{indent}{unit}<{child}>{}</{child}>",
                escape(text, None)
            ));
        }
        element.push_str(&format!("{eol}{indent}</{name}>"));
        match self.insert_child(scope, &element, &unit)? {
            Plan::Edit(range, with) => {
                splice(&mut self.text, range, &with);
                self.reparse()
            }
            Plan::Nothing => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::codec::Codec;

    const LIST: &str = "<?xml version=\"1.0\"?>\n<alternativeEmulator>\n\t<label>DuckStation</label>\n</alternativeEmulator>\n<gameList>\n\t<game>\n\t\t<path>./A (Disc 1).chd</path>\n\t\t<name>A &amp; B</name>\n\t</game>\n\t<game>\n\t\t<path>./A (Disc 2).chd</path>\n\t</game>\n</gameList>\n";

    #[test]
    fn a_games_text_is_read_by_its_number() {
        let doc = XmlDocument::open("gamelist.xml", LIST).unwrap();
        assert_eq!(
            doc.element_text("gameList/game/1/path").unwrap().as_deref(),
            Some("./A (Disc 2).chd")
        );
        assert_eq!(
            doc.element_text("gameList/game/0/name").unwrap().as_deref(),
            Some("A & B")
        );
        assert_eq!(doc.element_text("gameList/game/1/name").unwrap(), None);
        assert_eq!(doc.element_text("gameList/game/2/path").unwrap(), None);
    }

    #[test]
    fn the_children_of_every_game_are_read_in_one_pass() {
        let doc = XmlDocument::open("gamelist.xml", LIST).unwrap();

        let games = doc
            .elements_text(Some("gameList"), "game", &["path", "name"])
            .unwrap();

        assert_eq!(
            games,
            [
                vec![
                    Some("./A (Disc 1).chd".to_owned()),
                    Some("A & B".to_owned())
                ],
                vec![Some("./A (Disc 2).chd".to_owned()), None],
            ]
        );
        assert!(
            doc.elements_text(Some("nowhere"), "game", &["path"])
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn removing_the_second_game_takes_its_lines_and_nothing_else() {
        let mut doc = XmlDocument::open("gamelist.xml", LIST).unwrap();

        doc.remove_element(Some("gameList"), "game", 1).unwrap();

        let expected = LIST.replace(
            "\t<game>\n\t\t<path>./A (Disc 2).chd</path>\n\t</game>\n",
            "",
        );
        assert_eq!(doc.render(), expected);
    }

    #[test]
    fn removing_a_game_that_is_not_there_changes_nothing() {
        let mut doc = XmlDocument::open("gamelist.xml", LIST).unwrap();
        doc.remove_element(Some("gameList"), "game", 2).unwrap();
        doc.remove_element(Some("nowhere"), "game", 0).unwrap();
        assert_eq!(doc.render(), LIST);
    }

    #[test]
    fn a_game_is_added_after_the_last_one_with_the_files_indentation() {
        let mut doc = XmlDocument::open("gamelist.xml", LIST).unwrap();

        doc.insert_element(
            Some("gameList"),
            "game",
            &[("path", "./B.chd"), ("name", "B & C")],
        )
        .unwrap();

        let expected = LIST.replace(
            "\t</game>\n</gameList>",
            "\t</game>\n\t<game>\n\t\t<path>./B.chd</path>\n\t\t<name>B &amp; C</name>\n\t</game>\n</gameList>",
        );
        assert_eq!(doc.render(), expected);
    }

    #[test]
    fn a_game_is_added_into_a_self_closed_list() {
        let text = "<?xml version=\"1.0\"?>\n<alternativeEmulator>\n\t<label>Beetle Lynx</label>\n</alternativeEmulator>\n<gameList />\n";
        let mut doc = XmlDocument::open("gamelist.xml", text).unwrap();

        doc.insert_element(Some("gameList"), "game", &[("path", "./B.lnx")])
            .unwrap();

        assert_eq!(
            doc.render(),
            "<?xml version=\"1.0\"?>\n<alternativeEmulator>\n\t<label>Beetle Lynx</label>\n</alternativeEmulator>\n<gameList>\n\t<game>\n\t\t<path>./B.lnx</path>\n\t</game>\n</gameList>\n"
        );
    }

    #[test]
    fn crlf_files_keep_their_line_endings() {
        let text =
            "<gameList>\r\n  <game>\r\n    <path>./A.chd</path>\r\n  </game>\r\n</gameList>\r\n";
        let mut doc = XmlDocument::open("gamelist.xml", text).unwrap();
        doc.insert_element(Some("gameList"), "game", &[("path", "./B.chd")])
            .unwrap();
        assert!(!doc.render().replace("\r\n", "").contains('\n'));
        doc.remove_element(Some("gameList"), "game", 0).unwrap();
        assert_eq!(
            doc.render(),
            "<gameList>\r\n  <game>\r\n    <path>./B.chd</path>\r\n  </game>\r\n</gameList>\r\n"
        );
    }
}
