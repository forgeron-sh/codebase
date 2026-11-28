//! Codebase's own parser of `run` (design/02 section 3.8): words split on blanks, `'` and `"`
//! quoting, `\` escapes inside double quotes only, `&&` chains, leading `NAME=value` words. No
//! shell: anything a shell would expand or redirect is refused, with a message saying to use
//! `script`.

/// One command of a `&&` chain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    /// The leading `NAME=value` words: the environment of this command only.
    pub env: Vec<(String, String)>,
    /// The program and its arguments.
    pub argv: Vec<String>,
}

/// Why a `run` cannot be split.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandError {
    /// One line: what is wrong and where.
    pub what: String,
}

/// What a shell would do with a character outside quotes, for the message.
fn shell_meaning(c: char) -> Option<&'static str> {
    Some(match c {
        '|' => "a pipe",
        ';' => "a command separator",
        '&' => "a background job",
        '<' | '>' => "a redirection",
        '(' | ')' => "a subshell",
        '$' => "an expansion",
        '`' => "a command substitution",
        '*' | '?' | '[' => "a glob",
        '\n' | '\r' => "a new command",
        _ => return None,
    })
}

fn refused(c: char, at: usize, meaning: &str) -> CommandError {
    CommandError {
        what: format!(
            "`{}` at column {} is {meaning} for a shell: `run` is split into words by Codebase and run without a shell",
            c.escape_default(),
            at + 1
        ),
    }
}

/// A word being read: its text, and whether a `NAME=` at its start was written unquoted.
#[derive(Default)]
struct Word {
    text: String,
    /// The word holds a quote: it exists even when empty (`""`).
    quoted: bool,
    /// The length of the text before the first quote.
    unquoted_prefix: usize,
}

impl Word {
    fn push_plain(&mut self, c: char) {
        if !self.quoted {
            self.unquoted_prefix += c.len_utf8();
        }
        self.text.push(c);
    }

    /// `NAME=value` with `NAME=` unquoted, as `(NAME, value)`.
    fn assignment(&self) -> Option<(String, String)> {
        let (name, value) = self.text.split_once('=')?;
        let valid = name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        (valid && name.len() < self.unquoted_prefix).then(|| (name.to_owned(), value.to_owned()))
    }
}

/// Splits a `run` into the commands of its `&&` chain.
///
/// # Errors
///
/// A character a shell would act on outside quotes (`|`, `;`, `&`, `<`, `>`, `(`, `)`, `$`,
/// a backquote, `*`, `?`, `[`, a new line, and `~` or `#` at the start of a word), `$` or a
/// backquote inside double quotes, a quote left open, an empty command.
pub fn parse_run(text: &str) -> Result<Vec<Segment>, CommandError> {
    let chars: Vec<char> = text.chars().collect();
    let mut segments: Vec<Vec<Word>> = vec![Vec::new()];
    let mut word: Option<Word> = None;
    let mut index = 0;
    while let Some(&c) = chars.get(index) {
        match c {
            ' ' | '\t' => {
                if let (Some(done), Some(segment)) = (word.take(), segments.last_mut()) {
                    segment.push(done);
                }
            }
            '&' if chars.get(index + 1) == Some(&'&') => {
                if let (Some(done), Some(segment)) = (word.take(), segments.last_mut()) {
                    segment.push(done);
                }
                segments.push(Vec::new());
                index += 1;
            }
            '\'' => {
                let current = word.get_or_insert_with(Word::default);
                current.quoted = true;
                let close = chars
                    .iter()
                    .skip(index + 1)
                    .position(|c| *c == '\'')
                    .ok_or_else(|| CommandError {
                        what: format!("the `'` at column {} is never closed", index + 1),
                    })?;
                current
                    .text
                    .extend(chars.iter().skip(index + 1).take(close));
                index += close + 1;
            }
            '"' => {
                let open = index;
                let current = word.get_or_insert_with(Word::default);
                current.quoted = true;
                index += 1;
                loop {
                    match chars.get(index) {
                        None => {
                            return Err(CommandError {
                                what: format!("the `\"` at column {} is never closed", open + 1),
                            });
                        }
                        Some('"') => break,
                        Some('\\') => match chars.get(index + 1).copied() {
                            Some(escaped @ ('"' | '\\' | '$' | '`')) => {
                                current.text.push(escaped);
                                index += 1;
                            }
                            Some(_) | None => current.text.push('\\'),
                        },
                        Some(&inner @ ('$' | '`')) => {
                            let meaning = shell_meaning(inner).unwrap_or("an expansion");
                            return Err(refused(inner, index, meaning));
                        }
                        Some(&other) => current.text.push(other),
                    }
                    index += 1;
                }
            }
            '~' | '#' if word.is_none() => {
                let meaning = if c == '~' {
                    "a home directory"
                } else {
                    "a comment"
                };
                return Err(refused(c, index, meaning));
            }
            other => {
                if let Some(meaning) = shell_meaning(other) {
                    return Err(refused(other, index, meaning));
                }
                if other.is_control() {
                    return Err(refused(other, index, "a control character"));
                }
                word.get_or_insert_with(Word::default).push_plain(other);
            }
        }
        index += 1;
    }
    if let (Some(done), Some(segment)) = (word.take(), segments.last_mut()) {
        segment.push(done);
    }
    let count = segments.len();
    segments
        .into_iter()
        .enumerate()
        .map(|(position, words)| {
            let mut env = Vec::new();
            let mut argv = Vec::new();
            for word in words {
                match word.assignment() {
                    Some(pair) if argv.is_empty() => env.push(pair),
                    Some(_) | None => argv.push(word.text),
                }
            }
            if argv.is_empty() {
                let what = if count == 1 {
                    "the command is empty".to_owned()
                } else {
                    format!(
                        "command {} of {count} of the `&&` chain is empty",
                        position + 1
                    )
                };
                return Err(CommandError { what });
            }
            Ok(Segment { env, argv })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<Vec<String>> {
        parse_run(text)
            .map(|segments| segments.into_iter().map(|s| s.argv).collect())
            .unwrap_or_default()
    }

    #[test]
    fn words_quotes_and_escapes() {
        assert_eq!(
            words("cargo  test\t--locked"),
            [["cargo", "test", "--locked"]]
        );
        assert_eq!(
            words("echo 'a b' \"c d\" e'f'g"),
            [["echo", "a b", "c d", "efg"]]
        );
        assert_eq!(words("echo '' \"\""), [["echo", "", ""]]);
        // `\` escapes inside double quotes only; elsewhere it is a character (Windows paths).
        assert_eq!(
            words(r#"echo "a\"b" "c\\d" "e\$f" "g\h" C:\x\y"#),
            [vec!["echo", "a\"b", "c\\d", "e$f", "g\\h", "C:\\x\\y"]]
        );
        // Single quotes keep everything, `$` and `|` included.
        assert_eq!(words("grep 'a|$b'"), [["grep", "a|$b"]]);
        assert_eq!(words("grep \"a|b\""), [["grep", "a|b"]]);
    }

    #[test]
    fn chains_and_environment_words() -> Result<(), CommandError> {
        let segments = parse_run("A=1 B='x y' build --out=dir && C=2 test X=3")?;
        assert_eq!(
            segments,
            [
                Segment {
                    env: vec![("A".into(), "1".into()), ("B".into(), "x y".into())],
                    argv: vec!["build".into(), "--out=dir".into()],
                },
                Segment {
                    env: vec![("C".into(), "2".into())],
                    argv: vec!["test".into(), "X=3".into()],
                },
            ]
        );
        assert_eq!(words("a&&b"), [["a"], ["b"]]);
        // A quoted name is not an assignment.
        assert_eq!(words("'A=1' run"), [["A=1", "run"]]);
        Ok(())
    }

    #[test]
    fn shell_syntax_is_refused() {
        for text in [
            "a | b",
            "a; b",
            "a & b",
            "a > out",
            "a < in",
            "echo $HOME",
            "echo \"$HOME\"",
            "echo `id`",
            "echo \"`id`\"",
            "ls *.rs",
            "ls a?",
            "ls [ab]",
            "(a)",
            "cd ~/x",
            "a # comment",
            "a\nb",
            "'open",
            "\"open",
            "",
            "   ",
            "&& a",
            "a &&",
            "a && && b",
            "A=1",
        ] {
            assert!(parse_run(text).is_err(), "{text:?} was accepted");
        }
        assert!(
            parse_run("a | b")
                .err()
                .is_some_and(|e| e.what.contains("a pipe") && e.what.contains("column 3"))
        );
        // `~` and `#` inside a word are characters.
        assert_eq!(words("a b~c d#e"), [["a", "b~c", "d#e"]]);
    }
}
