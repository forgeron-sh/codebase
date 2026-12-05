//! What every rule shares: the list of files, the contents read so far, and the paths of a
//! project.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound;
use std::rc::Rc;

use codebase_model::{Project, glob_matches};

use crate::{Failure, Input};

/// The files of the repository, sorted, with prefix queries.
#[derive(Clone)]
pub(crate) struct FileIndex {
    files: BTreeSet<String>,
}

impl FileIndex {
    pub(crate) fn contains(&self, path: &str) -> bool {
        self.files.contains(path)
    }

    /// The files under the directory `dir` (`.` is the root), in order.
    pub(crate) fn under<'a>(&'a self, dir: &str) -> Box<dyn Iterator<Item = &'a String> + 'a> {
        if dir == "." || dir.is_empty() {
            return Box::new(self.files.iter());
        }
        let prefix = format!("{dir}/");
        let start = prefix.clone();
        Box::new(
            self.files
                .range::<str, _>((Bound::Included(start.as_str()), Bound::Unbounded))
                .take_while(move |file| file.starts_with(&prefix)),
        )
    }

    /// Whether `path` is a file, or a directory with files under it.
    pub(crate) fn exists(&self, path: &str) -> bool {
        self.contains(path) || self.under(path).next().is_some()
    }
}

/// The shared state of one evaluation.
pub(crate) struct Ctx<'a> {
    pub(crate) input: &'a Input<'a>,
    pub(crate) files: FileIndex,
    /// The projects the evaluation is restricted to (`--staged`), when it is.
    pub(crate) affected: Option<BTreeSet<String>>,
    texts: RefCell<BTreeMap<String, Option<Rc<String>>>>,
}

impl<'a> Ctx<'a> {
    pub(crate) fn new(input: &'a Input<'a>) -> Result<Self, Failure> {
        let listed = input.source.files().map_err(|error| Failure::Source {
            path: String::new(),
            message: error.message,
        })?;
        let files = FileIndex {
            files: listed.into_iter().collect(),
        };
        let affected = input.staged.map(|staged| {
            input
                .workspace
                .projects
                .iter()
                .filter(|project| staged.iter().any(|path| contains_path(&project.id, path)))
                .map(|project| project.id.clone())
                .collect()
        });
        Ok(Self {
            input,
            files,
            affected,
            texts: RefCell::new(BTreeMap::new()),
        })
    }

    /// The text of a file, `None` when the repository has no such file. Invalid UTF-8 is
    /// replaced, never an error.
    pub(crate) fn read(&self, path: &str) -> Result<Option<Rc<String>>, Failure> {
        if let Some(known) = self.texts.borrow().get(path) {
            return Ok(known.clone());
        }
        let text = if self.files.contains(path) {
            match self.input.source.read(path) {
                Ok(bytes) => Some(Rc::new(String::from_utf8_lossy(&bytes).into_owned())),
                Err(error) if error.not_found => None,
                Err(error) => {
                    return Err(Failure::Source {
                        path: path.to_owned(),
                        message: error.message,
                    });
                }
            }
        } else {
            None
        };
        self.texts
            .borrow_mut()
            .insert(path.to_owned(), text.clone());
        Ok(text)
    }

    /// The files that belong to `project`: those under it that no deeper project of the
    /// workspace claims, so that a file is looked at once, for its nearest project.
    pub(crate) fn owned(&self, project: &Project) -> Vec<&String> {
        let deeper: Vec<&str> = self
            .input
            .workspace
            .projects
            .iter()
            .map(|other| other.id.as_str())
            .filter(|other| {
                *other != project.id.as_str() && *other != "." && contains_path(&project.id, other)
            })
            .collect();
        self.files
            .under(&project.id)
            .filter(|file| !deeper.iter().any(|other| contains_path(other, file)))
            .collect()
    }

    /// The projects a rule applies to: those the selector picks, among the affected ones.
    pub(crate) fn selected<'p>(&'p self, selector: Option<&crate::Selector>) -> Vec<&'p Project> {
        self.input
            .workspace
            .projects
            .iter()
            .filter(|project| selector.is_none_or(|s| s.matches(project)))
            .filter(|project| self.is_affected(&project.id))
            .collect()
    }

    pub(crate) fn is_affected(&self, project: &str) -> bool {
        self.affected
            .as_ref()
            .is_none_or(|affected| affected.contains(project))
    }

    /// Whether the evaluation looks at `path` (always, unless restricted to staged files).
    pub(crate) fn is_staged(&self, path: &str) -> bool {
        self.input
            .staged
            .is_none_or(|staged| staged.iter().any(|s| s == path))
    }
}

/// Whether `path` is inside the project `id`.
pub(crate) fn contains_path(id: &str, path: &str) -> bool {
    id == "."
        || path == id
        || path
            .strip_prefix(id)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// `rel` as a path of the repository: relative to the project, or to the root when it starts
/// with `/`.
pub(crate) fn resolve(project: &str, rel: &str) -> String {
    if let Some(root_relative) = rel.strip_prefix('/') {
        root_relative.to_owned()
    } else if project == "." || project.is_empty() {
        rel.to_owned()
    } else {
        format!("{project}/{rel}")
    }
}

/// Whether the text has glob characters.
pub(crate) fn is_glob(text: &str) -> bool {
    text.contains(['*', '?', '['])
}

/// The files of the repository a path or a glob stands for, in order. A plain path stands for
/// itself when it is a file, or for the files under it when it is a directory.
pub(crate) fn matching<'a>(files: &'a FileIndex, absolute: &str) -> Vec<&'a String> {
    if is_glob(absolute) {
        let dir = absolute
            .split('/')
            .take_while(|segment| !is_glob(segment))
            .collect::<Vec<_>>()
            .join("/");
        let base = if dir.is_empty() { "." } else { dir.as_str() };
        files
            .under(base)
            .filter(|file| glob_matches(absolute, file))
            .collect()
    } else if let Some(file) = files.files.get(absolute) {
        vec![file]
    } else {
        files.under(absolute).collect()
    }
}
