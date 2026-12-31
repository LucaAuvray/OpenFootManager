//! Community contents: texts in a folder or in one file, checked as a whole, then laid over the game. The engine knows
//! nothing of them.

mod adapter;
mod api;
mod assemble;
mod blocks;
mod draft;
mod files;
mod fixtures;
mod pack;
mod plugins;
mod table;

use std::fmt;

pub use adapter::{Import, import};
pub use assemble::{Setup, assemble};
pub use draft::{Draft, Found, Sheet, find, installed, plain};
pub use files::{Files, archive, read, read_archive, write_dir};
pub use pack::{
    ClubLine, CountryLine, DivisionFile, FORMAT, FixtureLine, Manifest, NationFile, Pack,
    PlayerLine, attributes,
};
pub use plugins::{API_VERSION, Plugins, Told};

/// Something to put right in a content, and where.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Problem {
    /// The content, when there are several.
    pub pack: String,
    /// The file, by its path in the content.
    pub file: String,
    pub line: Option<usize>,
    pub text: String,
}

impl Problem {
    pub(crate) fn new(file: impl Into<String>, text: impl Into<String>) -> Problem {
        Problem {
            file: file.into(),
            text: text.into(),
            ..Problem::default()
        }
    }

    pub(crate) fn at(self, line: usize) -> Problem {
        Problem {
            line: Some(line),
            ..self
        }
    }

    pub(crate) fn of(self, pack: &str) -> Problem {
        Problem {
            pack: pack.into(),
            ..self
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.pack.is_empty() {
            write!(f, "[{}] ", self.pack)?;
        }
        write!(f, "{}", self.file)?;
        if let Some(line) = self.line {
            write!(f, ", ligne {line}")?;
        }
        write!(f, " : {}", self.text)
    }
}

impl std::error::Error for Problem {}
