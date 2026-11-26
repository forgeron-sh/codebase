//! The templates of a manifest: `{version}`, `{os}`, `{arch}`, `{libc}` and `{ext}`, and
//! nothing else. No expression, no condition.

use crate::model::{Artifact, Platform};

/// A placeholder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Var {
    Version,
    Os,
    Arch,
    Libc,
    Ext,
}

impl Var {
    pub(crate) const ALL: [Var; 5] = [Self::Version, Self::Os, Self::Arch, Self::Libc, Self::Ext];

    /// The name between the braces.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Version => "version",
            Self::Os => "os",
            Self::Arch => "arch",
            Self::Libc => "libc",
            Self::Ext => "ext",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|var| var.name() == name)
    }
}

/// A piece of a template.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Piece {
    Literal(String),
    Var(Var),
}

/// Why a text is not a template.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SyntaxError {
    /// A `{` that is not closed, at this character position (from 1).
    Unclosed(usize),
    /// A `}` that closes nothing, at this character position (from 1).
    Stray(usize),
    /// A name that is not a placeholder.
    Unknown(String),
}

/// Cuts a text into literals and placeholders.
pub(crate) fn parse(text: &str) -> Result<Vec<Piece>, SyntaxError> {
    let mut pieces = Vec::new();
    let mut literal = String::new();
    let mut open: Option<(usize, String)> = None;
    for (position, c) in text.chars().enumerate() {
        let position = position + 1;
        match (&mut open, c) {
            (None, '{') => open = Some((position, String::new())),
            (None, '}') => return Err(SyntaxError::Stray(position)),
            (None, c) => literal.push(c),
            (Some((at, _)), '{') => return Err(SyntaxError::Unclosed(*at)),
            (Some((_, name)), '}') => {
                let var = Var::from_name(name).ok_or_else(|| SyntaxError::Unknown(name.clone()))?;
                if !literal.is_empty() {
                    pieces.push(Piece::Literal(std::mem::take(&mut literal)));
                }
                pieces.push(Piece::Var(var));
                open = None;
            }
            (Some((_, name)), c) => name.push(c),
        }
    }
    if let Some((at, _)) = open {
        return Err(SyntaxError::Unclosed(at));
    }
    if !literal.is_empty() {
        pieces.push(Piece::Literal(literal));
    }
    Ok(pieces)
}

/// Why a template cannot be filled in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ExpandError {
    Syntax(SyntaxError),
    /// The placeholder has no value for this platform and artifact.
    NoValue(Var),
}

/// Fills `text` in for `platform` and `version`. `{os}`, `{arch}` and `{libc}` are looked
/// up in the mapping tables of the artifact, and the platform's own word is used when the
/// table has no entry.
pub(crate) fn expand(
    text: &str,
    artifact: &Artifact,
    platform: Platform,
    version: &str,
) -> Result<String, ExpandError> {
    let mapped = |table: &std::collections::BTreeMap<String, String>, word: &str| {
        table
            .get(word)
            .map_or_else(|| word.to_owned(), Clone::clone)
    };
    let mut out = String::new();
    for piece in parse(text).map_err(ExpandError::Syntax)? {
        match piece {
            Piece::Literal(text) => out.push_str(&text),
            Piece::Var(Var::Version) => out.push_str(version),
            Piece::Var(Var::Os) => out.push_str(&mapped(&artifact.os, platform.os())),
            Piece::Var(Var::Arch) => out.push_str(&mapped(&artifact.arch, platform.arch())),
            Piece::Var(Var::Libc) => {
                let libc = platform.libc().ok_or(ExpandError::NoValue(Var::Libc))?;
                out.push_str(&mapped(&artifact.libc, libc));
            }
            Piece::Var(Var::Ext) => {
                out.push_str(
                    artifact
                        .archive
                        .ext()
                        .ok_or(ExpandError::NoValue(Var::Ext))?,
                );
            }
        }
    }
    Ok(out)
}
