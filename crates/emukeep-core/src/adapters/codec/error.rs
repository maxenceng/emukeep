//! Why a codec refused a file or an edit.

use std::fmt;

/// A refusal, with the logical file and, when the file is the cause, the line.
///
/// `also` is the second line of a conflict, such as a key that appears twice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodecError {
    pub file: String,
    pub line: Option<usize>,
    pub also: Option<usize>,
    pub message: String,
}

impl CodecError {
    /// A refusal that names no line, such as an edit asking for the wrong kind of value.
    pub(in crate::adapters) fn new(file: &str, message: impl Into<String>) -> Self {
        Self {
            file: file.to_owned(),
            line: None,
            also: None,
            message: message.into(),
        }
    }

    /// A refusal caused by one line of the file.
    pub(super) fn at(file: &str, line: usize, message: impl Into<String>) -> Self {
        Self {
            line: Some(line),
            ..Self::new(file, message)
        }
    }

    /// A refusal caused by two lines of the file.
    pub(super) fn between(
        file: &str,
        line: usize,
        also: usize,
        message: impl Into<String>,
    ) -> Self {
        Self {
            also: Some(also),
            ..Self::at(file, line, message)
        }
    }
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "{}:{line}: {}", self.file, self.message)?,
            None => write!(f, "{}: {}", self.file, self.message)?,
        }
        if let Some(also) = self.also {
            write!(f, " (also at line {also})")?;
        }
        Ok(())
    }
}

impl std::error::Error for CodecError {}
