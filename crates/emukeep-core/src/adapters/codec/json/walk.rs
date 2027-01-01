use std::ops::Range;

use super::tree::{self, Container, Kind, Node};
use crate::adapters::codec::error::CodecError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonString {
    pub path: Vec<String>,
    pub span: Range<usize>,
    pub value: String,
}

pub fn json_strings(file: &str, text: &str) -> Result<Vec<JsonString>, CodecError> {
    let root = tree::parse(file, text)?;
    let mut found = Vec::new();
    walk(&root, &mut Vec::new(), &mut found);
    Ok(found)
}

fn walk(node: &Node, path: &mut Vec<String>, found: &mut Vec<JsonString>) {
    match &node.kind {
        Kind::String(value) => found.push(JsonString {
            path: path.clone(),
            span: node.start..node.end,
            value: value.clone(),
        }),
        Kind::Object(container) | Kind::Array(container) => members(container, path, found),
        Kind::Null | Kind::Bool(_) | Kind::Number(_) => {}
    }
}

fn members(container: &Container, path: &mut Vec<String>, found: &mut Vec<JsonString>) {
    for (index, member) in container.members.iter().enumerate() {
        path.push(member.name.clone().unwrap_or_else(|| index.to_string()));
        walk(&member.value, path, found);
        path.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::json_strings;

    #[test]
    fn every_string_is_listed_with_its_path_and_the_bytes_of_its_quotes() {
        let text = "{ \"a\": [ \"x\", {\"b\": \"y\\n\"} ], \"n\": 1 }";

        let found = json_strings("demo", text).expect("JSON");

        assert_eq!(found.len(), 2);
        assert_eq!(found[0].path, ["a", "0"]);
        assert_eq!(&text[found[0].span.clone()], "\"x\"");
        assert_eq!(found[1].path, ["a", "1", "b"]);
        assert_eq!(found[1].value, "y\n");
        assert_eq!(&text[found[1].span.clone()], "\"y\\n\"");
    }

    #[test]
    fn a_file_that_is_not_json_is_refused_with_its_line() {
        let err = json_strings("demo", "{\n \"a\": }").expect_err("not JSON");

        assert!(err.to_string().contains("demo:2"), "{err}");
    }
}
