//! A JSON file as an index: every value with the byte span it occupies. Nothing is kept of the
//! whitespace between the spans, which is why it survives untouched.
//!
//! Trailing commas are accepted, because hand-edited files have them and an editor must keep
//! them; comments are not JSON and are refused.

use crate::adapters::codec::error::CodecError;
use crate::adapters::codec::text::{bom_len, line_of};

const MAX_DEPTH: usize = 128;

#[derive(Debug)]
pub(super) struct Node {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) kind: Kind,
}

#[derive(Debug)]
pub(super) enum Kind {
    Null,
    Bool(bool),
    /// The number as written.
    Number(String),
    String(String),
    Object(Container),
    Array(Container),
}

impl Kind {
    pub(super) fn describe(&self) -> &'static str {
        match self {
            Self::Object(_) => "an object",
            Self::Array(_) => "an array",
            _ => "a plain value",
        }
    }
}

#[derive(Debug)]
pub(super) struct Container {
    pub(super) open: usize,
    pub(super) close: usize,
    pub(super) members: Vec<Member>,
}

#[derive(Debug)]
pub(super) struct Member {
    /// `None` for an array item.
    pub(super) name: Option<String>,
    /// Where the member begins: its key, or its value for an array item.
    pub(super) start: usize,
    pub(super) value: Node,
    /// The comma after the member, when it has one.
    pub(super) comma: Option<usize>,
}

pub(super) fn parse(file: &str, text: &str) -> Result<Node, CodecError> {
    let mut p = Parser {
        file,
        text,
        bytes: text.as_bytes(),
        pos: bom_len(text),
    };
    p.skip_ws();
    let root = p.value(0)?;
    p.skip_ws();
    if p.pos < text.len() {
        return Err(p.error("unexpected content after the top-level value"));
    }
    Ok(root)
}

struct Parser<'a> {
    file: &'a str,
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl Parser<'_> {
    fn error(&self, message: &str) -> CodecError {
        CodecError::at(self.file, line_of(self.text, self.pos), message)
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\r' | b'\n')
        {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn value(&mut self, depth: usize) -> Result<Node, CodecError> {
        if depth > MAX_DEPTH {
            return Err(self.error("nested too deeply"));
        }
        let start = self.pos;
        let kind = match self.peek() {
            Some(b'{') => Kind::Object(self.container(b'{', b'}', depth)?),
            Some(b'[') => Kind::Array(self.container(b'[', b']', depth)?),
            Some(b'"') => Kind::String(self.string()?),
            Some(b't') => self.literal("true", Kind::Bool(true))?,
            Some(b'f') => self.literal("false", Kind::Bool(false))?,
            Some(b'n') => self.literal("null", Kind::Null)?,
            Some(b'-' | b'0'..=b'9') => Kind::Number(self.number()?),
            Some(b'/') => return Err(self.error("comments are not JSON")),
            Some(_) => return Err(self.error("expected a value")),
            None => return Err(self.error("the file ends where a value should be")),
        };
        Ok(Node {
            start,
            end: self.pos,
            kind,
        })
    }

    fn literal(&mut self, word: &str, kind: Kind) -> Result<Kind, CodecError> {
        if self.text[self.pos..].starts_with(word) {
            self.pos += word.len();
            Ok(kind)
        } else {
            Err(self.error("expected a value"))
        }
    }

    fn number(&mut self) -> Result<String, CodecError> {
        let start = self.pos;
        while self.pos < self.bytes.len()
            && matches!(
                self.bytes[self.pos],
                b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E'
            )
        {
            self.pos += 1;
        }
        let lexeme = &self.text[start..self.pos];
        if lexeme.parse::<f64>().is_err() {
            self.pos = start;
            return Err(self.error("not a number"));
        }
        Ok(lexeme.to_owned())
    }

    fn string(&mut self) -> Result<String, CodecError> {
        let open = self.pos;
        self.pos += 1;
        let mut out = String::new();
        loop {
            let Some(c) = self.text[self.pos..].chars().next() else {
                self.pos = open;
                return Err(self.error("string is never closed"));
            };
            self.pos += c.len_utf8();
            match c {
                '"' => return Ok(out),
                '\\' => out.push(self.escape()?),
                '\n' => {
                    self.pos = open;
                    return Err(self.error("string is never closed"));
                }
                c => out.push(c),
            }
        }
    }

    fn escape(&mut self) -> Result<char, CodecError> {
        let Some(c) = self.text[self.pos..].chars().next() else {
            return Err(self.error("string is never closed"));
        };
        self.pos += c.len_utf8();
        Ok(match c {
            '"' | '\\' | '/' => c,
            'b' => '\u{8}',
            'f' => '\u{c}',
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'u' => {
                let high = self.hex4()?;
                if (0xd800..0xdc00).contains(&high) && self.text[self.pos..].starts_with("\\u") {
                    self.pos += 2;
                    let low = self.hex4()?;
                    let code =
                        0x10000 + ((high - 0xd800) << 10) + (low.wrapping_sub(0xdc00) & 0x3ff);
                    char::from_u32(code).unwrap_or('\u{fffd}')
                } else {
                    char::from_u32(high).unwrap_or('\u{fffd}')
                }
            }
            _ => return Err(self.error("unknown escape in a string")),
        })
    }

    fn hex4(&mut self) -> Result<u32, CodecError> {
        let digits = self.text.get(self.pos..self.pos + 4).unwrap_or("");
        match u32::from_str_radix(digits, 16) {
            Ok(n) if digits.len() == 4 => {
                self.pos += 4;
                Ok(n)
            }
            _ => Err(self.error("bad \\u escape in a string")),
        }
    }

    fn container(&mut self, open: u8, close: u8, depth: usize) -> Result<Container, CodecError> {
        let open_at = self.pos;
        let keyed = open == b'{';
        self.pos += 1;
        let mut members: Vec<Member> = Vec::new();
        loop {
            self.skip_ws();
            match self.peek() {
                Some(c) if c == close => {
                    let close_at = self.pos;
                    self.pos += 1;
                    return Ok(Container {
                        open: open_at,
                        close: close_at,
                        members,
                    });
                }
                None => return Err(self.error("the file ends inside an object or array")),
                _ => {}
            }
            let start = self.pos;
            let name = if keyed {
                if self.peek() != Some(b'"') {
                    return Err(self.error("expected a quoted key"));
                }
                let key = self.string()?;
                self.skip_ws();
                if self.peek() != Some(b':') {
                    return Err(self.error("expected `:` after the key"));
                }
                self.pos += 1;
                self.skip_ws();
                Some(key)
            } else {
                None
            };
            let value = self.value(depth + 1)?;
            self.skip_ws();
            let comma = match self.peek() {
                Some(b',') => {
                    let at = self.pos;
                    self.pos += 1;
                    Some(at)
                }
                Some(c) if c == close => None,
                _ => return Err(self.error("expected `,` or the closing bracket")),
            };
            members.push(Member {
                name,
                start,
                value,
                comma,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(text: &str) -> Node {
        parse("f.json", text).unwrap()
    }

    #[test]
    fn spans_cover_exactly_the_value() {
        let text = " {\"a\": [1, 2.5], \"b\": \"x\"} ";
        let Kind::Object(c) = root(text).kind else {
            panic!("object")
        };
        let a = &c.members[0];
        assert_eq!(&text[a.value.start..a.value.end], "[1, 2.5]");
        assert_eq!(
            &text[c.members[1].value.start..c.members[1].value.end],
            "\"x\""
        );
        assert_eq!(a.comma, Some(text.find("],").unwrap() + 1));
    }

    #[test]
    fn strings_are_decoded() {
        let Kind::Object(c) = root(r#"{"k": "a\"bé😀"}"#).kind else {
            panic!("object")
        };
        let Kind::String(s) = &c.members[0].value.kind else {
            panic!("string")
        };
        assert_eq!(s, "a\"bé😀");
    }

    #[test]
    fn a_trailing_comma_is_accepted() {
        let Kind::Object(c) = root("{\"a\": 1,}").kind else {
            panic!("object")
        };
        assert!(c.members[0].comma.is_some());
    }

    #[test]
    fn errors_name_the_line() {
        let err = parse("Config.json", "{\n  \"a\": 1\n  \"b\": 2\n}").unwrap_err();
        assert_eq!((err.file.as_str(), err.line), ("Config.json", Some(3)));
        assert!(parse("c.json", "{\"a\": }").is_err());
        assert!(parse("c.json", "{\"a\": 1} x").is_err());
        assert!(parse("c.json", "{\"a\": 1 // c\n}").is_err());
        assert!(parse("c.json", "").is_err());
    }
}
