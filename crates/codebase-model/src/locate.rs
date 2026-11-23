//! Lines of the contract text, for the diagnostics and the provenance of declared edges.
//! The typed contract carries no spans; the text is parsed again, only when it is given.

use codebase_contract::Location;
use toml::de::{DeArray, DeTable};

use crate::path::line_at;

/// A step in the contract document.
pub(crate) enum Step<'a> {
    Key(&'a str),
    Index(usize),
}

/// The contract text, ready to answer "where is this".
pub(crate) struct Locator<'a> {
    text: &'a str,
    table: Option<toml::Spanned<DeTable<'a>>>,
}

impl<'a> Locator<'a> {
    pub(crate) fn new(text: Option<&'a str>) -> Self {
        Self {
            text: text.unwrap_or(""),
            table: text.and_then(|t| DeTable::parse(t).ok()),
        }
    }

    /// The place of the key (or the array element) at `path`.
    pub(crate) fn location(&self, path: &[Step<'_>]) -> Option<Location> {
        let span = self.span(path)?;
        Some(Location::of_span(self.text, &span))
    }

    /// The line of the key (or the array element) at `path`.
    pub(crate) fn line(&self, path: &[Step<'_>]) -> Option<u32> {
        let span = self.span(path)?;
        Some(line_at(self.text, span.start))
    }

    fn span(&self, path: &[Step<'_>]) -> Option<std::ops::Range<usize>> {
        let root = self.table.as_ref()?;
        let mut table: Option<&DeTable<'_>> = Some(root.get_ref());
        let mut array: Option<&DeArray<'_>> = None;
        let mut span = None;
        for step in path {
            match step {
                Step::Key(name) => {
                    let (key, value) =
                        table?.iter().find(|(k, _)| k.get_ref().as_ref() == *name)?;
                    span = Some(key.span());
                    table = value.get_ref().as_table();
                    array = value.get_ref().as_array();
                }
                Step::Index(index) => {
                    let value = array?.get(*index)?;
                    span = Some(value.span());
                    table = value.get_ref().as_table();
                    array = value.get_ref().as_array();
                }
            }
        }
        span
    }
}
