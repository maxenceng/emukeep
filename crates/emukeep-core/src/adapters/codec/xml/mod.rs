//! The XML codec. Elements and attributes are indexed with their byte spans; an edit splices
//! one span, so declarations, comments, whitespace and entity spellings elsewhere survive.
//!
//! The section is the path of element names from the top of the document (`GraphicPack/Entry`);
//! a number after a name picks one of several same-named siblings (`Entry/1`). A key names:
//!
//! - a child element, whose text is the value (`<logflag>0</logflag>`);
//! - a child element by its `name` attribute, whose `value` attribute is the value, as ES-DE
//!   writes `<bool name="Key" value="true"/>`;
//! - an attribute of the section's own element, written `@attribute`.
//!
//! The top level, `None`, is the document itself, where ES-DE keeps its settings.
//!
//! A number one past the last same-named sibling (`Entry/2` when there are two) names the one a
//! `set` adds after them, so a list grows without a key for its length.

mod elements;
mod tree;

use std::ops::Range;

use crate::intent::{NativeKey, Value};

use super::error::CodecError;
use super::path;
use super::text::{eol_of, indent_of, line_next, line_of, line_start, only_blank_before, splice};
use super::{Codec, scalar};
use tree::{Attr, Element};

/// An XML file in memory: a [`Codec`] for the entries a key names, and the counts and texts that
/// keys cannot say.
pub struct XmlDocument {
    file: String,
    text: String,
    roots: Vec<Element>,
}

/// Where a section path leads: the document, or one element, and the elements inside it.
#[derive(Clone, Copy)]
struct Scope<'a> {
    element: Option<&'a Element>,
    kids: &'a [Element],
}

enum Located<'a> {
    Found(Scope<'a>),
    /// The path stops where the next element does not exist.
    Missing {
        scope: Scope<'a>,
        rest: &'a [String],
    },
}

/// What a key addresses.
enum Slot<'a> {
    Attr(&'a Attr),
    Elem(&'a Element),
}

/// Where an element keeps its value.
enum Holder<'a> {
    Attr(&'a Attr),
    Text(&'a Element),
    Elements,
}

enum Plan {
    Nothing,
    Edit(Range<usize>, String),
}

impl XmlDocument {
    pub fn open(file: &str, text: &str) -> Result<Self, CodecError> {
        Ok(Self {
            file: file.to_owned(),
            text: text.to_owned(),
            roots: tree::parse(file, text)?,
        })
    }

    fn reparse(&mut self) -> Result<(), CodecError> {
        self.roots = tree::parse(&self.file, &self.text)?;
        Ok(())
    }

    fn refuse(&self, at: usize, message: impl Into<String>) -> CodecError {
        CodecError::at(&self.file, line_of(&self.text, at), message)
    }

    fn locate<'a>(&'a self, segments: &'a [String]) -> Result<Located<'a>, CodecError> {
        let mut scope = Scope {
            element: None,
            kids: &self.roots,
        };
        let mut i = 0;
        while i < segments.len() {
            let name = &segments[i];
            let same: Vec<&Element> = scope.kids.iter().filter(|e| e.name == *name).collect();
            let number = segments.get(i + 1).and_then(|s| path::index(s));
            let (element, used) = match (same.as_slice(), number) {
                ([], _) => {
                    return Ok(Located::Missing {
                        scope,
                        rest: &segments[i..],
                    });
                }
                (_, Some(n)) => {
                    let Some(e) = same.get(n) else {
                        if n == same.len() {
                            return Ok(Located::Missing {
                                scope,
                                rest: &segments[i..],
                            });
                        }
                        return Err(CodecError::new(
                            &self.file,
                            format!("there is no `{name}` number {n}"),
                        ));
                    };
                    (*e, 2)
                }
                ([only], None) => (*only, 1),
                ([first, second, ..], None) => {
                    return Err(CodecError::between(
                        &self.file,
                        line_of(&self.text, first.start),
                        line_of(&self.text, second.start),
                        format!(
                            "`{name}` appears more than once; follow it with a number to pick one"
                        ),
                    ));
                }
            };
            scope = Scope {
                element: Some(element),
                kids: &element.children,
            };
            i += used;
        }
        Ok(Located::Found(scope))
    }

    fn slot<'a>(&self, scope: Scope<'a>, key: &str) -> Result<Option<Slot<'a>>, CodecError> {
        if let Some(attr) = key.strip_prefix('@') {
            let Some(element) = scope.element else {
                return Err(CodecError::new(
                    &self.file,
                    format!("`{key}` is an attribute, and the top of the document has none"),
                ));
            };
            return Ok(element.attr(attr).map(Slot::Attr));
        }
        let mut found: Option<&Element> = None;
        for e in scope
            .kids
            .iter()
            .filter(|e| e.name == key || e.attr("name").is_some_and(|a| a.value == key))
        {
            if let Some(first) = found {
                return Err(CodecError::between(
                    &self.file,
                    line_of(&self.text, first.start),
                    line_of(&self.text, e.start),
                    format!("`{key}` appears twice in the same element"),
                ));
            }
            found = Some(e);
        }
        Ok(found.map(Slot::Elem))
    }

    fn holder<'a>(element: &'a Element) -> Holder<'a> {
        match element.attr("value") {
            Some(attr) => Holder::Attr(attr),
            None if element.children.is_empty() => Holder::Text(element),
            None => Holder::Elements,
        }
    }

    /// The text content of an element that has no child elements.
    fn content(&self, element: &Element) -> Result<String, CodecError> {
        let raw = &self.text[element.open_end..element.close_start];
        if raw.contains('<') {
            return Err(self.refuse(
                element.start,
                "this element holds a comment or CDATA section, which is not supported",
            ));
        }
        Ok(tree::unescape(raw))
    }

    fn held(&self, slot: &Slot<'_>) -> Result<Option<String>, CodecError> {
        match slot {
            Slot::Attr(a) => Ok(Some(a.value.clone())),
            Slot::Elem(e) => match Self::holder(e) {
                Holder::Attr(a) => Ok(Some(a.value.clone())),
                Holder::Text(e) => self.content(e).map(Some),
                Holder::Elements => Ok(None),
            },
        }
    }

    fn plan_set(&self, key: &NativeKey, value: &Value) -> Result<Plan, CodecError> {
        let segments = path::segments(key.section.as_deref());
        let token = scalar::render(value);
        match self.locate(&segments)? {
            Located::Found(scope) => match self.slot(scope, &key.key)? {
                Some(slot) => self.replace(&slot, key, value, &token),
                None => self.add(scope, key, value, &token),
            },
            Located::Missing { scope, rest } => {
                let unit = indent_unit(&self.text, &self.roots);
                let eol = eol_of(&self.text);
                let (_, child_indent) = self.indents(scope, &unit);
                let refuse = |m: String| CodecError::new(&self.file, m);
                let siblings = scope.kids.iter().filter(|e| e.name == rest[0]).count();
                let names = element_names(rest, siblings).map_err(refuse)?;
                let nested = match key.key.strip_prefix('@') {
                    // The attribute belongs to the innermost element made.
                    Some(attr) => {
                        let (own, outer) = names.split_last().ok_or_else(|| {
                            refuse(format!("`{}` has no element to hold it", key.key))
                        })?;
                        let leaf = attribute_element(own, attr, &token).map_err(refuse)?;
                        nest(outer, &leaf, &child_indent, &unit, eol).map_err(refuse)?
                    }
                    None => {
                        let leaf = self.leaf(scope, &key.key, value, &token)?;
                        nest(&names, &leaf, &child_indent, &unit, eol).map_err(refuse)?
                    }
                };
                self.insert_child(scope, &nested, &unit)
            }
        }
    }

    fn replace(
        &self,
        slot: &Slot<'_>,
        key: &NativeKey,
        value: &Value,
        token: &str,
    ) -> Result<Plan, CodecError> {
        let attr_edit = |a: &Attr| {
            if scalar::same_as_text(value, &a.value) {
                Plan::Nothing
            } else {
                Plan::Edit(a.value_start..a.value_end, escape(token, Some(a.quote)))
            }
        };
        match slot {
            Slot::Attr(a) => Ok(attr_edit(a)),
            Slot::Elem(e) => match Self::holder(e) {
                Holder::Attr(a) => Ok(attr_edit(a)),
                Holder::Text(e) => {
                    if scalar::same_as_text(value, &self.content(e)?) {
                        return Ok(Plan::Nothing);
                    }
                    let escaped = escape(token, None);
                    if e.self_closing {
                        let slash = self.text[..e.open_end - 2].trim_end().len();
                        Ok(Plan::Edit(
                            slash..e.open_end,
                            format!(">{escaped}</{}>", e.name),
                        ))
                    } else {
                        Ok(Plan::Edit(e.open_end..e.close_start, escaped))
                    }
                }
                Holder::Elements => Err(self.refuse(
                    e.start,
                    format!(
                        "`{}` holds elements; a plain value would replace them",
                        key.key
                    ),
                )),
            },
        }
    }

    fn add(
        &self,
        scope: Scope<'_>,
        key: &NativeKey,
        value: &Value,
        token: &str,
    ) -> Result<Plan, CodecError> {
        if let Some(attr) = key.key.strip_prefix('@') {
            let Some(element) = scope.element else {
                return Err(CodecError::new(
                    &self.file,
                    format!(
                        "`{}` is an attribute, and the top of the document has none",
                        key.key
                    ),
                ));
            };
            let quote = element.attrs.last().map_or('"', |a| a.quote);
            let at = element.attrs.last().map_or(element.name_end, |a| a.end);
            return Ok(Plan::Edit(
                at..at,
                format!(" {attr}={quote}{}{quote}", escape(token, Some(quote))),
            ));
        }
        let leaf = self.leaf(scope, &key.key, value, token)?;
        let unit = indent_unit(&self.text, &self.roots);
        self.insert_child(scope, &leaf, &unit)
    }

    /// The element that holds `key`: `<key>value</key>`, or ES-DE's `<type name= value=/>`
    /// when the elements beside it are written that way.
    fn leaf(
        &self,
        scope: Scope<'_>,
        key: &str,
        value: &Value,
        token: &str,
    ) -> Result<String, CodecError> {
        let by_name = scope
            .kids
            .last()
            .is_some_and(|e| e.attr("name").is_some() && e.attr("value").is_some());
        if by_name {
            let tag = match value {
                Value::Boolean(_) => "bool",
                Value::Integer(_) => "int",
                Value::Float(_) => "float",
                Value::String(_) => "string",
            };
            return Ok(format!(
                "<{tag} name=\"{}\" value=\"{}\"/>",
                escape(key, Some('"')),
                escape(token, Some('"'))
            ));
        }
        valid_name(key).then_some(()).ok_or_else(|| {
            CodecError::new(&self.file, format!("`{key}` cannot be an element name"))
        })?;
        Ok(format!("<{key}>{}</{key}>", escape(token, None)))
    }

    /// The indentation of the scope's own line and of the lines of its children.
    fn indents(&self, scope: Scope<'_>, unit: &str) -> (String, String) {
        let base = scope.element.map_or("", |e| indent_of(&self.text, e.start));
        let child = match scope.kids.last() {
            Some(last) if only_blank_before(&self.text, last.start) => {
                indent_of(&self.text, last.start).to_owned()
            }
            _ => format!("{base}{unit}"),
        };
        (base.to_owned(), child)
    }

    /// Where `child` (a whole element, possibly spanning lines) goes in `scope`.
    fn insert_child(&self, scope: Scope<'_>, child: &str, unit: &str) -> Result<Plan, CodecError> {
        let eol = eol_of(&self.text);
        let (base, indent) = self.indents(scope, unit);
        let Some(element) = scope.element else {
            return Ok(match scope.kids.last() {
                Some(last) => Plan::Edit(
                    last.end..last.end,
                    format!("{eol}{}{child}", indent_of(&self.text, last.start)),
                ),
                None => {
                    let end = self.text.len();
                    let lead = if self.text.is_empty() || self.text.ends_with('\n') {
                        ""
                    } else {
                        eol
                    };
                    Plan::Edit(end..end, format!("{lead}{child}{eol}"))
                }
            });
        };
        if let Some(last) = scope.kids.last() {
            let inline = !only_blank_before(&self.text, last.start);
            let body = if inline {
                child.to_owned()
            } else {
                format!("{eol}{indent}{child}")
            };
            return Ok(Plan::Edit(last.end..last.end, body));
        }
        if element.self_closing {
            let slash = self.text[..element.open_end - 2].trim_end().len();
            return Ok(Plan::Edit(
                slash..element.open_end,
                format!(">{eol}{indent}{child}{eol}{base}</{}>", element.name),
            ));
        }
        if !self.text[element.open_end..element.close_start]
            .trim()
            .is_empty()
        {
            return Err(self.refuse(
                element.start,
                format!(
                    "`{}` holds text; a child element would replace it",
                    element.name
                ),
            ));
        }
        Ok(Plan::Edit(
            element.open_end..element.close_start,
            format!("{eol}{indent}{child}{eol}{base}"),
        ))
    }
}

fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && chars.all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'))
}

/// `value` as XML text, or as an attribute value quoted with `quote`.
fn escape(value: &str, quote: Option<char>) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if quote == Some('"') => out.push_str("&quot;"),
            '\'' if quote == Some('\'') => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

/// The names of the elements a missing path makes, without the numbers that pick one of several
/// same-named siblings. A number is refused unless it follows a name and is the next one free:
/// `siblings` for the first name, which has that many already, and 0 inside an element being made.
/// Dropping another number would write to an element the path does not name.
fn element_names(rest: &[String], siblings: usize) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    let mut segments = rest.iter().peekable();
    while let Some(name) = segments.next() {
        if path::index(name).is_some() {
            return Err(format!("the number {name} does not follow an element name"));
        }
        let next = if names.is_empty() { siblings } else { 0 };
        if let Some(number) = segments.peek().and_then(|segment| path::index(segment)) {
            if number != next {
                return Err(format!("there is no `{name}` number {number}"));
            }
            segments.next();
        }
        names.push(name.clone());
    }
    Ok(names)
}

/// An element `name` with one attribute and nothing in it.
fn attribute_element(name: &str, attr: &str, token: &str) -> Result<String, String> {
    for part in [name, attr] {
        if !valid_name(part) {
            return Err(format!("`{part}` cannot be an element or attribute name"));
        }
    }
    Ok(format!("<{name} {attr}=\"{}\"/>", escape(token, Some('"'))))
}

/// `leaf` wrapped in the elements of `rest`, each on lines of its own, from `indent`.
fn nest(
    rest: &[String],
    leaf: &str,
    indent: &str,
    unit: &str,
    eol: &str,
) -> Result<String, String> {
    let Some((name, inner)) = rest.split_first() else {
        return Ok(leaf.to_owned());
    };
    if !valid_name(name) {
        return Err(format!("`{name}` cannot be an element name"));
    }
    let deeper = format!("{indent}{unit}");
    let body = nest(inner, leaf, &deeper, unit, eol)?;
    Ok(format!("<{name}>{eol}{deeper}{body}{eol}{indent}</{name}>"))
}

/// One level of indentation in this file, from the first element nested on its own line.
fn indent_unit(text: &str, roots: &[Element]) -> String {
    fn find(text: &str, parent: &Element) -> Option<String> {
        for child in &parent.children {
            if only_blank_before(text, child.start) {
                let (p, c) = (indent_of(text, parent.start), indent_of(text, child.start));
                if let Some(step) = c.strip_prefix(p).filter(|s| !s.is_empty()) {
                    return Some(step.to_owned());
                }
            }
            if let Some(step) = find(text, child) {
                return Some(step);
            }
        }
        None
    }
    roots
        .iter()
        .find_map(|r| find(text, r))
        .unwrap_or_else(|| "  ".to_owned())
}

impl XmlDocument {
    /// How many elements called `name` the section holds; none when the section is not there.
    pub fn count(&self, section: Option<&str>, name: &str) -> Result<usize, CodecError> {
        let segments = path::segments(section);
        Ok(match self.locate(&segments)? {
            Located::Found(scope) => scope.kids.iter().filter(|e| e.name == name).count(),
            Located::Missing { .. } => 0,
        })
    }

    /// The text of each element called `name` the section holds, in order: a list written as
    /// repeated elements (`<Entry>/mnt/a</Entry>`). An element that holds elements is no text.
    pub fn texts(&self, section: Option<&str>, name: &str) -> Result<Vec<String>, CodecError> {
        let segments = path::segments(section);
        let Located::Found(scope) = self.locate(&segments)? else {
            return Ok(Vec::new());
        };
        scope
            .kids
            .iter()
            .filter(|e| e.name == name)
            .map(|e| match Self::holder(e) {
                Holder::Elements => {
                    Err(self.refuse(e.start, "this element holds elements, not text"))
                }
                _ => self.held(&Slot::Elem(e)).map(Option::unwrap_or_default),
            })
            .collect()
    }

    /// The text of an entry as the file has it, where [`Codec::get`] reads a number or a boolean
    /// out of it.
    pub fn text(&self, key: &NativeKey) -> Result<Option<String>, CodecError> {
        let segments = path::segments(key.section.as_deref());
        let Located::Found(scope) = self.locate(&segments)? else {
            return Ok(None);
        };
        let Some(slot) = self.slot(scope, &key.key)? else {
            return Ok(None);
        };
        self.held(&slot)?.map_or_else(
            || {
                let at = if let Slot::Elem(e) = slot { e.start } else { 0 };
                Err(self.refuse(
                    at,
                    format!("`{}` holds elements, not a plain value", key.key),
                ))
            },
            |text| Ok(Some(text)),
        )
    }
}

/// The keys of the leaf elements below `elements`, and of the attributes of each element: an
/// element whose name another sibling shares is reached by its position, as a section path is.
fn leaf_keys(elements: &[Element], path: &mut Vec<String>, found: &mut Vec<NativeKey>) {
    let section = |path: &Vec<String>| (!path.is_empty()).then(|| path.join("/"));
    for element in elements {
        let same = elements.iter().filter(|e| e.name == element.name).count();
        if element.children.is_empty() {
            // The one that holds a plain value; a repeated one is not addressable by name alone.
            if same == 1 {
                found.push(NativeKey::new("", section(path).as_deref(), &element.name));
            }
            continue;
        }
        path.push(element.name.clone());
        if same > 1 {
            let position = elements
                .iter()
                .filter(|e| e.name == element.name)
                .position(|e| std::ptr::eq(e, element))
                .unwrap_or(0);
            path.push(position.to_string());
        }
        leaf_keys(&element.children, path, found);
        if same > 1 {
            path.pop();
        }
        path.pop();
    }
}

impl Codec for XmlDocument {
    fn reopen(&self, text: &str) -> Result<Box<dyn Codec>, CodecError> {
        Ok(Box::new(Self::open(&self.file, text)?))
    }

    fn keys(&self) -> Vec<NativeKey> {
        let mut found = Vec::new();
        leaf_keys(&self.roots, &mut Vec::new(), &mut found);
        found
    }

    fn get(&self, key: &NativeKey) -> Result<Option<Value>, CodecError> {
        let segments = path::segments(key.section.as_deref());
        let Located::Found(scope) = self.locate(&segments)? else {
            return Ok(None);
        };
        let Some(slot) = self.slot(scope, &key.key)? else {
            return Ok(None);
        };
        match self.held(&slot)? {
            Some(text) => Ok(Some(scalar::infer(&text))),
            None => {
                let at = if let Slot::Elem(e) = slot { e.start } else { 0 };
                Err(self.refuse(
                    at,
                    format!("`{}` holds elements, not a plain value", key.key),
                ))
            }
        }
    }

    fn set(&mut self, key: &NativeKey, value: &Value) -> Result<(), CodecError> {
        match self.plan_set(key, value)? {
            Plan::Nothing => Ok(()),
            Plan::Edit(range, with) => {
                splice(&mut self.text, range, &with);
                self.reparse()
            }
        }
    }

    fn unset(&mut self, key: &NativeKey) -> Result<(), CodecError> {
        let segments = path::segments(key.section.as_deref());
        let Located::Found(scope) = self.locate(&segments)? else {
            return Ok(());
        };
        let range = match self.slot(scope, &key.key)? {
            None => return Ok(()),
            Some(Slot::Attr(a)) => a.gap_start..a.end,
            Some(Slot::Elem(e)) => {
                let alone = only_blank_before(&self.text, e.start)
                    && self.text[e.end..line_next(&self.text, e.end)]
                        .trim()
                        .is_empty();
                if alone {
                    line_start(&self.text, e.start)..line_next(&self.text, e.end)
                } else {
                    e.start..e.end
                }
            }
        };
        splice(&mut self.text, range, "");
        self.reparse()
    }

    fn render(&self) -> &str {
        &self.text
    }
}

#[cfg(test)]
mod tests;
