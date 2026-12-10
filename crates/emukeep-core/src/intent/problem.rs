//! A reason the intent is refused, with the place it was found.

use std::fmt;
use std::path::PathBuf;

/// A line of a file in the intent dir. The path is relative to the intent dir.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    pub file: PathBuf,
    pub line: usize,
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.file.display(), self.line)
    }
}

/// One reason the intent is refused. `also` is the other place of a conflict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub at: Place,
    pub message: String,
    pub also: Option<Place>,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.at, self.message)?;
        if let Some(also) = &self.also {
            write!(f, " (also at {also})")?;
        }
        Ok(())
    }
}
