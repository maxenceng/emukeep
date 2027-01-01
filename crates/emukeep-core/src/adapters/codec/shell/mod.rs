use crate::intent::{NativeKey, Value};

use super::Codec;
use super::error::CodecError;
use super::scalar;
use super::text::{bom_len, eol_of, line_of, splice};
use scan::{Assign, Kind, Line, scan};
use value::{Quote, decode, encode};

mod scan;
mod value;

pub(super) struct ShellFile {
    file: String,
    text: String,
    lines: Vec<Line>,
}

impl ShellFile {
    pub(super) fn open(file: &str, text: &str) -> Result<Self, CodecError> {
        Ok(Self {
            file: file.to_owned(),
            text: text.to_owned(),
            lines: scan(file, text)?,
        })
    }

    fn rescan(&mut self) -> Result<(), CodecError> {
        self.lines = scan(&self.file, &self.text)?;
        Ok(())
    }

    fn check_section(&self, key: &NativeKey) -> Result<(), CodecError> {
        match &key.section {
            Some(_) => Err(CodecError::new(
                &self.file,
                "shell assignments have no sections",
            )),
            None => Ok(()),
        }
    }

    fn find(&self, name: &str) -> Result<Option<(usize, &Assign)>, CodecError> {
        let mut found: Option<(usize, &Assign)> = None;
        for (ix, line) in self.lines.iter().enumerate() {
            let Kind::Assign(assign) = &line.kind else {
                continue;
            };
            if assign.name != name {
                continue;
            }
            if let Some((first, _)) = found {
                return Err(CodecError::between(
                    &self.file,
                    line_of(&self.text, self.lines[first].start),
                    line_of(&self.text, line.start),
                    format!("`{name}` is assigned twice"),
                ));
            }
            found = Some((ix, assign));
        }
        Ok(found)
    }

    fn literal<'a>(&self, ix: usize, assign: &'a Assign) -> Result<&'a Assign, CodecError> {
        if assign.expands {
            return Err(CodecError::at(
                &self.file,
                line_of(&self.text, self.lines[ix].start),
                format!(
                    "`{}` is expanded by the shell that sources the file, so what it holds is not what is written: it is not read or edited",
                    assign.name
                ),
            ));
        }
        Ok(assign)
    }

    fn word(&self, assign: &Assign) -> &str {
        &self.text[assign.val_start..assign.val_end]
    }

    fn encode(&self, key: &NativeKey, value: &Value, quote: Quote) -> Result<String, CodecError> {
        encode(value, quote).ok_or_else(|| {
            CodecError::new(
                &self.file,
                format!("{key} cannot hold a value over several lines"),
            )
        })
    }
}

impl Codec for ShellFile {
    fn reopen(&self, text: &str) -> Result<Box<dyn Codec>, CodecError> {
        Ok(Box::new(Self::open(&self.file, text)?))
    }

    fn get(&self, key: &NativeKey) -> Result<Option<Value>, CodecError> {
        self.check_section(key)?;
        let Some((ix, assign)) = self.find(&key.key)? else {
            return Ok(None);
        };
        let assign = self.literal(ix, assign)?;
        Ok(Some(scalar::infer(&decode(
            self.word(assign),
            assign.quote,
        ))))
    }

    fn set(&mut self, key: &NativeKey, value: &Value) -> Result<(), CodecError> {
        self.check_section(key)?;
        let Some((ix, assign)) = self.find(&key.key)? else {
            return self.append(key, value);
        };
        let assign = self.literal(ix, assign)?;
        let held = decode(self.word(assign), assign.quote);
        if scalar::same_as_text(value, &held) {
            return Ok(());
        }
        let word = self.encode(key, value, assign.quote)?;
        let range = assign.val_start..assign.val_end;
        splice(&mut self.text, range, &word);
        self.rescan()
    }

    fn unset(&mut self, key: &NativeKey) -> Result<(), CodecError> {
        self.check_section(key)?;
        let Some((ix, _)) = self.find(&key.key)? else {
            return Ok(());
        };
        let line = &self.lines[ix];
        let from = line.start
            + if line.start == 0 {
                bom_len(&self.text)
            } else {
                0
            };
        let range = from..line.next;
        splice(&mut self.text, range, "");
        self.rescan()
    }

    fn render(&self) -> &str {
        &self.text
    }
}

impl ShellFile {
    fn append(&mut self, key: &NativeKey, value: &Value) -> Result<(), CodecError> {
        let word = self.encode(key, value, Quote::Bare)?;
        let eol = eol_of(&self.text);
        let unterminated = !self.text.is_empty() && !self.text.ends_with('\n');
        let lead = if unterminated { eol } else { "" };
        let end = self.text.len();
        splice(
            &mut self.text,
            end..end,
            &format!("{lead}{}={word}{eol}", key.key),
        );
        self.rescan()
    }
}

#[cfg(test)]
mod tests;
