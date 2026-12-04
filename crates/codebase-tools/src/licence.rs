//! The licence of a tool: an SPDX expression, with no GPL, AGPL or LGPL in it. The manifests
//! of this registry accept no tool whose own licence is GPL, AGPL or LGPL: a choice of the
//! registry, distinct from the rule on the dependencies built into Codebase (`AGENTS.md`,
//! `deny.toml`), which does not reach the tools a repository downloads and runs. In `A OR B`
//! one acceptable side is enough, in `A AND B` every side must be acceptable.

/// What is wrong with a licence.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Problem {
    /// Not an SPDX expression; the text says where.
    Syntax(String),
    /// The copyleft identifiers that leave no acceptable choice.
    Refused(Vec<String>),
}

pub(crate) fn check(text: &str) -> Result<(), Problem> {
    let mut parser = Parser {
        tokens: tokenize(text),
        at: 0,
    };
    let verdict = parser.expression()?;
    if let Some(extra) = parser.tokens.get(parser.at) {
        return Err(Problem::Syntax(format!("unexpected `{extra}`")));
    }
    verdict.map_err(Problem::Refused)
}

fn tokenize(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut word = String::new();
    for c in text.chars() {
        if c == '(' || c == ')' || c.is_whitespace() {
            if !word.is_empty() {
                tokens.push(std::mem::take(&mut word));
            }
            if !c.is_whitespace() {
                tokens.push(c.to_string());
            }
        } else {
            word.push(c);
        }
    }
    if !word.is_empty() {
        tokens.push(word);
    }
    tokens
}

/// `Ok` when acceptable, else the refused identifiers.
type Verdict = Result<(), Vec<String>>;

struct Parser {
    tokens: Vec<String>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<&str> {
        self.tokens.get(self.at).map(String::as_str)
    }

    fn expression(&mut self) -> Result<Verdict, Problem> {
        let mut verdict = self.conjunction()?;
        while self.peek() == Some("OR") {
            self.at += 1;
            let other = self.conjunction()?;
            verdict = match (verdict, other) {
                (Ok(()), _) | (_, Ok(())) => Ok(()),
                (Err(mut left), Err(right)) => {
                    left.extend(right);
                    Err(left)
                }
            };
        }
        Ok(verdict)
    }

    fn conjunction(&mut self) -> Result<Verdict, Problem> {
        let mut verdict = self.term()?;
        while self.peek() == Some("AND") {
            self.at += 1;
            let other = self.term()?;
            verdict = match (verdict, other) {
                (Ok(()), Ok(())) => Ok(()),
                (Err(refused), Ok(())) | (Ok(()), Err(refused)) => Err(refused),
                (Err(mut left), Err(right)) => {
                    left.extend(right);
                    Err(left)
                }
            };
        }
        Ok(verdict)
    }

    fn term(&mut self) -> Result<Verdict, Problem> {
        let Some(token) = self.peek().map(str::to_owned) else {
            return Err(Problem::Syntax("the expression ends too early".to_owned()));
        };
        self.at += 1;
        if token == "(" {
            let inner = self.expression()?;
            if self.peek() != Some(")") {
                return Err(Problem::Syntax("a `(` is not closed".to_owned()));
            }
            self.at += 1;
            return Ok(inner);
        }
        if !is_identifier(&token) {
            return Err(Problem::Syntax(format!(
                "`{token}` is not a licence identifier"
            )));
        }
        if self.peek() == Some("WITH") {
            self.at += 1;
            match self.peek() {
                Some(exception) if is_identifier(exception) => self.at += 1,
                _ => return Err(Problem::Syntax("`WITH` needs an exception".to_owned())),
            }
        }
        Ok(if is_copyleft(&token) {
            Err(vec![token])
        } else {
            Ok(())
        })
    }
}

fn is_identifier(token: &str) -> bool {
    !matches!(token, "AND" | "OR" | "WITH" | ")" | "(")
        && !token.is_empty()
        && token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | ':'))
}

fn is_copyleft(identifier: &str) -> bool {
    let id = identifier.to_ascii_lowercase();
    let id = id.strip_suffix('+').unwrap_or(&id);
    ["gpl", "agpl", "lgpl"]
        .iter()
        .any(|family| id == *family || id.starts_with(&format!("{family}-")))
}
