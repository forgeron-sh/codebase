//! Finds where things are in the source: from a path in the document to a byte range, and
//! from a byte range back to a path. The typed contract carries no spans; this does.

use std::ops::Range;

use toml::Spanned;
use toml::de::{DeString, DeTable, DeValue};

/// One step in a path through the document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Seg {
    Key(String),
    Index(usize),
}

impl Seg {
    pub(crate) fn key(name: &str) -> Self {
        Self::Key(name.to_owned())
    }
}

/// A node found in the document.
pub(crate) struct Node<'a, 'i> {
    /// The span of the key that names it, when it has one.
    pub key_span: Option<Range<usize>>,
    pub value: &'a Spanned<DeValue<'i>>,
}

pub(crate) struct Locator<'a, 'i> {
    root: &'a DeTable<'i>,
    root_span: Range<usize>,
}

fn entry<'a, 'i>(
    table: &'a DeTable<'i>,
    name: &str,
) -> Option<(&'a Spanned<DeString<'i>>, &'a Spanned<DeValue<'i>>)> {
    table.iter().find(|(k, _)| k.get_ref().as_ref() == name)
}

impl<'a, 'i> Locator<'a, 'i> {
    pub(crate) fn new(root: &'a Spanned<DeTable<'i>>) -> Self {
        Self {
            root: root.get_ref(),
            root_span: root.span(),
        }
    }

    /// The node at `path`.
    pub(crate) fn node(&self, path: &[Seg]) -> Option<Node<'a, 'i>> {
        let mut found: Option<Node<'a, 'i>> = None;
        for seg in path {
            let next = match (seg, found.as_ref()) {
                (Seg::Key(name), None) => entry(self.root, name),
                (Seg::Key(name), Some(node)) => entry(node.value.get_ref().as_table()?, name),
                (Seg::Index(index), Some(node)) => {
                    let value = node.value.get_ref().as_array()?.get(*index)?;
                    found = Some(Node {
                        key_span: None,
                        value,
                    });
                    continue;
                }
                (Seg::Index(_), None) => return None,
            };
            let (key, value) = next?;
            found = Some(Node {
                key_span: Some(key.span()),
                value,
            });
        }
        found
    }

    /// The span to underline for `path`: the key when the path ends in one, else the value.
    pub(crate) fn span(&self, path: &[Seg]) -> Option<Range<usize>> {
        let node = self.node(path)?;
        Some(node.key_span.unwrap_or_else(|| node.value.span()))
    }

    /// The span of the value at `path`.
    pub(crate) fn value_span(&self, path: &[Seg]) -> Option<Range<usize>> {
        Some(self.node(path)?.value.span())
    }

    /// What a span of the source designates, as a path: `(path, true)` when it is a key,
    /// `(path, false)` when it is a value. The path of the root is empty.
    pub(crate) fn path_of(&self, span: &Range<usize>) -> Option<(Vec<Seg>, bool)> {
        let mut path = Vec::new();
        if let Some(found) = find_in_table(self.root, span, &mut path) {
            return Some(found);
        }
        (*span == self.root_span).then(|| (Vec::new(), false))
    }
}

fn find_in_table(
    table: &DeTable<'_>,
    target: &Range<usize>,
    path: &mut Vec<Seg>,
) -> Option<(Vec<Seg>, bool)> {
    for (key, value) in table {
        path.push(Seg::Key(key.get_ref().to_string()));
        if key.span() == *target {
            let found = path.clone();
            path.pop();
            return Some((found, true));
        }
        if let Some(found) = find_in_value(value, target, path) {
            return Some(found);
        }
        path.pop();
    }
    None
}

fn find_in_value(
    value: &Spanned<DeValue<'_>>,
    target: &Range<usize>,
    path: &mut Vec<Seg>,
) -> Option<(Vec<Seg>, bool)> {
    // The deepest match wins: the only element of `[[rule]]` has the span of the array.
    if let Some(table) = value.get_ref().as_table()
        && let Some(found) = find_in_table(table, target, path)
    {
        return Some(found);
    }
    if let Some(array) = value.get_ref().as_array() {
        for (index, item) in array.iter().enumerate() {
            path.push(Seg::Index(index));
            if let Some(found) = find_in_value(item, target, path) {
                return Some(found);
            }
            path.pop();
        }
    }
    (value.span() == *target).then(|| (path.clone(), false))
}

/// A path as a TOML-like string: `kinds.app`, `rule[0]`, `project."packages/runtime"`.
pub(crate) fn render_path(path: &[Seg]) -> String {
    let mut out = String::new();
    for seg in path {
        match seg {
            Seg::Key(name) => {
                if !out.is_empty() {
                    out.push('.');
                }
                let bare = !name.is_empty()
                    && name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
                if bare {
                    out.push_str(name);
                } else {
                    out.push('"');
                    out.push_str(name);
                    out.push('"');
                }
            }
            Seg::Index(index) => out.push_str(&format!("[{index}]")),
        }
    }
    out
}
