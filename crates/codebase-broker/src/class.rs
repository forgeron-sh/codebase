//! Class names: validated before they reach a path.

/// A valid class name: ASCII letters, digits, `-` and `_`, 1 to 64 characters, not starting
/// with `-` (nor `.`, which no valid name holds). Only a value of this type is ever joined to
/// a path, so a name that is not valid cannot reach one.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClassName(String);

/// The longest name, in characters (ASCII: in bytes too).
const MAX_LENGTH: usize = 64;

/// Why a text is not a valid class name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidClass(pub &'static str);

impl std::fmt::Display for InvalidClass {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl ClassName {
    /// The class `text`, if it is a valid name.
    ///
    /// # Errors
    ///
    /// Why it is not.
    pub fn new(text: &str) -> Result<Self, InvalidClass> {
        if text.is_empty() {
            return Err(InvalidClass("it is empty"));
        }
        if !text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(InvalidClass(
                "it holds a character other than ASCII letters, digits, `-` and `_`",
            ));
        }
        if text.len() > MAX_LENGTH {
            return Err(InvalidClass("it is longer than 64 characters"));
        }
        if text.starts_with('-') {
            return Err(InvalidClass("it starts with `-`"));
        }
        Ok(Self(text.to_owned()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for ClassName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
