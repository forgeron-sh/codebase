//! What `cache verify` compares (MIS-0056 J4, `design/06` §15 C6): the output tree of the record
//! of a task and the output tree of the same task run again, and nothing else.
//!
//! The trees are the files (bytes and executable bit), the links (target) and the empty
//! directories the two `ActionResult`s name. The logs, the times and the other metadata are not
//! compared: they may differ run to run without the task being wrong. The lists are compared
//! by path, in the order of the paths, so that the first difference is the same whatever the
//! order a record was written in. No value is in a line: bytes are digests, cut to 12 digits.

use std::collections::BTreeMap;

use crate::record::ActionResult;

/// What one path of a tree is.
enum Node<'a> {
    File { hash: &'a str, executable: bool },
    Link { target: &'a str },
    Dir,
}

impl Node<'_> {
    fn kind(&self) -> &'static str {
        match self {
            Self::File { .. } => "file",
            Self::Link { .. } => "link",
            Self::Dir => "empty directory",
        }
    }
}

fn tree(result: &ActionResult) -> BTreeMap<&str, Node<'_>> {
    let mut nodes = BTreeMap::new();
    for file in &result.output_files {
        nodes.insert(
            file.path.as_str(),
            Node::File {
                hash: file.digest.as_ref().map_or("", |d| d.hash.as_str()),
                executable: file.is_executable,
            },
        );
    }
    for link in &result.output_symlinks {
        nodes.insert(
            link.path.as_str(),
            Node::Link {
                target: link.target.as_str(),
            },
        );
    }
    for dir in &result.output_directories {
        nodes.insert(dir.path.as_str(), Node::Dir);
    }
    nodes
}

/// `text` for a terminal: every control character written `\u{..}`.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() {
            out.push_str(&format!("\\u{{{:x}}}", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out
}

/// A digest cut to twelve digits, as `explain hash` and `--summarize` write one.
fn short(hash: &str) -> String {
    format!("{}…", hash.chars().take(12).collect::<String>())
}

fn onoff(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// The first difference between the outputs of a record and the outputs of the same task run
/// again, as a sentence; `None` when the output trees are the same. A path the record names and
/// the re-run does not make is a difference, and so is a path the re-run makes and the record
/// does not name.
#[must_use]
pub fn first_difference(record: &ActionResult, rerun: &ActionResult) -> Option<String> {
    let old = tree(record);
    let new = tree(rerun);
    let mut paths: Vec<&str> = old.keys().chain(new.keys()).copied().collect();
    paths.sort_unstable();
    paths.dedup();
    for path in paths {
        let shown = escape(path);
        match (old.get(path), new.get(path)) {
            (Some(was), None) => {
                return Some(format!("{} {shown} is not made any more", was.kind()));
            }
            (None, Some(now)) => {
                return Some(format!(
                    "{} {shown} is new: the record does not have it",
                    now.kind()
                ));
            }
            (
                Some(Node::File {
                    hash: a,
                    executable: x,
                }),
                Some(Node::File {
                    hash: b,
                    executable: y,
                }),
            ) => {
                if a != b {
                    return Some(format!(
                        "file {shown} changed ({} → {})",
                        short(a),
                        short(b)
                    ));
                }
                if x != y {
                    return Some(format!(
                        "file {shown} executable bit changed ({} → {})",
                        onoff(*x),
                        onoff(*y)
                    ));
                }
            }
            (Some(Node::Link { target: a }), Some(Node::Link { target: b })) => {
                if a != b {
                    return Some(format!(
                        "link {shown} target changed ({} → {})",
                        escape(a),
                        escape(b)
                    ));
                }
            }
            (Some(Node::Dir), Some(Node::Dir)) => {}
            (Some(was), Some(now)) => {
                return Some(format!(
                    "{shown} was a {} and is now a {}",
                    was.kind(),
                    now.kind()
                ));
            }
            (None, None) => {}
        }
    }
    None
}
