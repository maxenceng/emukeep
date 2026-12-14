//! Indexing the lines of a shell file: blank lines, comments, and `NAME=value` assignments.

use super::super::error::CodecError;
use super::super::text::{bom_len, line_next, line_of, trim_cr};
use super::value::{Quote, expands};

#[derive(Debug)]
pub(super) struct Line {
    pub start: usize,
    /// Where the next line begins.
    pub next: usize,
    pub kind: Kind,
}

#[derive(Debug)]
pub(super) enum Kind {
    Blank,
    Comment,
    Assign(Assign),
}

#[derive(Debug)]
pub(super) struct Assign {
    pub name: String,
    /// The word after the `=`, quotes included.
    pub val_start: usize,
    pub val_end: usize,
    pub quote: Quote,
    /// Whether the shell expands the word, so that what it holds is not what is written.
    pub expands: bool,
}

pub(super) fn scan(file: &str, text: &str) -> Result<Vec<Line>, CodecError> {
    let mut lines = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let next = line_next(text, start);
        let end = if text[..next].ends_with('\n') {
            trim_cr(text, next - 1)
        } else {
            next
        };
        let begin = start + if start == 0 { bom_len(text) } else { 0 };
        let number = line_of(text, start);
        let content = &text[begin..end];
        let trimmed = content.trim_start_matches([' ', '\t']);
        let kind = if trimmed.trim_end().is_empty() {
            Kind::Blank
        } else if trimmed.starts_with('#') {
            Kind::Comment
        } else {
            let lead = begin + (content.len() - trimmed.len());
            Kind::Assign(assignment(file, number, text, lead, end)?)
        };
        lines.push(Line { start, next, kind });
        start = next;
    }
    Ok(lines)
}

/// The assignment at `lead..end` of `text`.
fn assignment(
    file: &str,
    number: usize,
    text: &str,
    lead: usize,
    end: usize,
) -> Result<Assign, CodecError> {
    let line = &text[lead..end];
    let name_len = line
        .char_indices()
        .take_while(|&(i, c)| c == '_' || c.is_ascii_alphabetic() || (i > 0 && c.is_ascii_digit()))
        .count();
    if name_len == 0 || !line[name_len..].starts_with('=') {
        return Err(CodecError::at(
            file,
            number,
            "expected `NAME=value`, a comment or a blank line: anything else is a command, which is not edited",
        ));
    }
    let val_start = lead + name_len + 1;
    let word = &text[val_start..end];
    let (quote, len) = match word.chars().next() {
        Some('"') => (Quote::Double, quoted(word, '"', true)),
        Some('\'') => (Quote::Single, quoted(word, '\'', false)),
        _ => (Quote::Bare, bare(word)),
    };
    let Some(len) = len else {
        return Err(CodecError::at(
            file,
            number,
            "the value runs onto the next line (a quote not closed, or a `\\` at the end): a value over several lines is not edited",
        ));
    };
    let rest = word[len..].trim_start_matches([' ', '\t']);
    let spaced = word[len..].len() > rest.len();
    if !(rest.is_empty() || spaced && rest.starts_with('#')) {
        return Err(CodecError::at(
            file,
            number,
            "more than one word after the `=`: that is a command run with the value set, which is not edited",
        ));
    }
    let word = &word[..len];
    if quote == Quote::Bare && word.contains([';', '&', '|', '<', '>', '(', ')', '`', '"', '\'']) {
        return Err(CodecError::at(
            file,
            number,
            "the value holds shell syntax: quote it, or it is not edited",
        ));
    }
    Ok(Assign {
        name: line[..name_len].to_owned(),
        val_start,
        val_end: val_start + len,
        quote,
        expands: expands(word, quote),
    })
}

/// The length of the quoted word at the start of `word`, up to and with its closing quote;
/// `escapes` is whether a backslash escapes the next character, as in double quotes.
fn quoted(word: &str, quote: char, escapes: bool) -> Option<usize> {
    let mut chars = word.char_indices().skip(1);
    while let Some((i, c)) = chars.next() {
        if c == quote {
            return Some(i + 1);
        }
        if c == '\\' && escapes {
            chars.next();
        }
    }
    None
}

/// The length of the bare word at the start of `word`: up to the first blank, a backslash
/// keeping the character after it in the word. `None` for a word that ends in a backslash, which
/// joins the next line to it.
fn bare(word: &str) -> Option<usize> {
    let mut chars = word.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            ' ' | '\t' => return Some(i),
            '\\' => {
                chars.next()?;
            }
            _ => {}
        }
    }
    Some(word.len())
}
