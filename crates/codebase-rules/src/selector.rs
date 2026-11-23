//! Selectors: which projects a rule applies to (design/02 sections 3.4 and 3.10).
//!
//! ```text
//! kind:app | kind:package        any of
//! lang:rust & !kind:spike        all of, and not
//! (kind:app | tag:public) & !path:apps/legacy
//! npm:@forgeron/sdk              a project by alias
//! *                              every project
//! ```
//!
//! Terms: `kind:<glob>` (a project with no kind matches no `kind:` term), `tag:<glob>`,
//! `lang:<glob>`, `path:<glob>` (the id of the project), `<ecosystem>:<name>` (an alias),
//! a bare path, and `*`. Globs follow `codebase_model::glob_matches`.

use std::error::Error;
use std::fmt;

use codebase_model::{Project, glob_matches};

/// A selector that cannot be parsed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectorError(String);

impl fmt::Display for SelectorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for SelectorError {}

#[derive(Clone, Debug)]
enum Node {
    Any,
    Kind(String),
    Tag(String),
    Lang(String),
    Path(String),
    Alias(String),
    Not(Box<Node>),
    And(Vec<Node>),
    Or(Vec<Node>),
}

/// A parsed selector.
#[derive(Clone, Debug)]
pub struct Selector(Node);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    Open,
    Close,
    Or,
    And,
    Not,
    Term(String),
}

fn tokens(text: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut term = String::new();
    let flush = |term: &mut String, out: &mut Vec<Token>| {
        if !term.is_empty() {
            out.push(Token::Term(std::mem::take(term)));
        }
    };
    for c in text.chars() {
        let token = match c {
            '(' => Some(Token::Open),
            ')' => Some(Token::Close),
            '|' => Some(Token::Or),
            '&' => Some(Token::And),
            '!' => Some(Token::Not),
            c if c.is_whitespace() => None,
            c => {
                term.push(c);
                continue;
            }
        };
        flush(&mut term, &mut out);
        out.extend(token);
    }
    flush(&mut term, &mut out);
    out
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn or(&mut self) -> Result<Node, SelectorError> {
        let mut items = vec![self.and()?];
        while self.peek() == Some(&Token::Or) {
            self.at += 1;
            items.push(self.and()?);
        }
        Ok(if items.len() == 1 {
            items.pop().unwrap_or(Node::Any)
        } else {
            Node::Or(items)
        })
    }

    fn and(&mut self) -> Result<Node, SelectorError> {
        let mut items = vec![self.not()?];
        while self.peek() == Some(&Token::And) {
            self.at += 1;
            items.push(self.not()?);
        }
        Ok(if items.len() == 1 {
            items.pop().unwrap_or(Node::Any)
        } else {
            Node::And(items)
        })
    }

    fn not(&mut self) -> Result<Node, SelectorError> {
        if self.peek() == Some(&Token::Not) {
            self.at += 1;
            return Ok(Node::Not(Box::new(self.not()?)));
        }
        self.atom()
    }

    fn atom(&mut self) -> Result<Node, SelectorError> {
        let token = self.peek().cloned();
        self.at += 1;
        match token {
            Some(Token::Open) => {
                let inner = self.or()?;
                if self.peek() == Some(&Token::Close) {
                    self.at += 1;
                    Ok(inner)
                } else {
                    Err(SelectorError("a `(` is never closed".to_owned()))
                }
            }
            Some(Token::Term(term)) => Ok(term_node(&term)),
            Some(Token::Close) => Err(SelectorError("unexpected `)`".to_owned())),
            Some(Token::Or | Token::And | Token::Not) => Err(SelectorError(
                "an operator (`|`, `&`, `!`) has nothing to apply to".to_owned(),
            )),
            None => Err(SelectorError("the selector ends too early".to_owned())),
        }
    }
}

fn term_node(term: &str) -> Node {
    if term == "*" {
        return Node::Any;
    }
    match term.split_once(':') {
        Some(("kind", glob)) => Node::Kind(glob.to_owned()),
        Some(("tag", glob)) => Node::Tag(glob.to_owned()),
        Some(("lang", glob)) => Node::Lang(glob.to_owned()),
        Some(("path", glob)) => Node::Path(glob.to_owned()),
        Some(_) => Node::Alias(term.to_owned()),
        None => Node::Path(term.to_owned()),
    }
}

impl Node {
    fn matches(&self, project: &Project) -> bool {
        match self {
            Self::Any => true,
            Self::Kind(glob) => project
                .kind
                .as_deref()
                .is_some_and(|kind| glob_matches(glob, kind)),
            Self::Tag(glob) => project.tags.iter().any(|tag| glob_matches(glob, tag)),
            Self::Lang(glob) => project.languages.iter().any(|l| glob_matches(glob, l)),
            Self::Path(glob) => glob_matches(glob, &project.id),
            Self::Alias(glob) => project.aliases.iter().any(|a| glob_matches(glob, a)),
            Self::Not(inner) => !inner.matches(project),
            Self::And(items) => items.iter().all(|item| item.matches(project)),
            Self::Or(items) => items.iter().any(|item| item.matches(project)),
        }
    }
}

impl Selector {
    /// Parses a selector.
    ///
    /// # Errors
    ///
    /// The text is empty, has an operator with nothing to apply to, or has unbalanced
    /// parentheses.
    pub fn parse(text: &str) -> Result<Self, SelectorError> {
        let mut parser = Parser {
            tokens: tokens(text),
            at: 0,
        };
        let node = parser.or()?;
        if parser.at < parser.tokens.len() {
            return Err(SelectorError(
                "unexpected text after the selector".to_owned(),
            ));
        }
        Ok(Self(node))
    }

    /// Whether the project is selected.
    #[must_use]
    pub fn matches(&self, project: &Project) -> bool {
        self.0.matches(project)
    }
}
