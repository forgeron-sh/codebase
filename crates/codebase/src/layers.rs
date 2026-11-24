//! Resolving layer sources: a directory on this machine, or a directory of a git repository
//! fetched through `codebase-vcs`. Each layer comes with its pin (tag, commit, tree hash).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use codebase_model::MemorySource;
use codebase_template::{Layer, LayerSource, Pin, TemplateError, codes, read_directory};
use codebase_vcs::{Fetcher, GitError};

/// Why a command failed, and with which exit status (design/03 section 6).
pub(crate) enum Failure {
    /// A mistake in the layers, the answers or the repository: exit 1.
    Template(Box<TemplateError>),
    /// The lock or the answers file is missing or invalid: exit 2.
    Invalid(Box<TemplateError>),
    /// `git` is missing or a fetch failed: exit 4.
    Git(GitError),
    /// Anything else the user can fix: exit 1.
    Message(String),
}

impl From<TemplateError> for Failure {
    fn from(error: TemplateError) -> Self {
        Self::Template(Box::new(error))
    }
}

impl From<GitError> for Failure {
    fn from(error: GitError) -> Self {
        Self::Git(error)
    }
}

impl Failure {
    pub(crate) fn message(text: impl Into<String>) -> Self {
        Self::Message(text.into())
    }

    /// The failure of a lock or an answers file that cannot be used: exit 2 instead of 1.
    pub(crate) fn invalid(self) -> Self {
        match self {
            Self::Template(error) | Self::Invalid(error) => Self::Invalid(error),
            Self::Git(error) => Self::Git(error),
            Self::Message(text) => Self::Message(text),
        }
    }

    /// Prints the failure and gives the exit status.
    pub(crate) fn report(&self) -> ExitCode {
        match self {
            Self::Template(error) => {
                eprintln!("{error}");
                ExitCode::from(1)
            }
            Self::Invalid(error) => {
                eprintln!("{error}");
                ExitCode::from(2)
            }
            Self::Git(error) => {
                eprintln!("error: {}", error.message);
                eprintln!(" = fix: check the source, your network and your git credentials");
                ExitCode::from(4)
            }
            Self::Message(text) => {
                eprintln!("error: {text}");
                ExitCode::from(1)
            }
        }
    }
}

/// A layer as just resolved.
pub(crate) struct Resolved {
    pub(crate) layer: Layer,
    pub(crate) pin: Pin,
    /// The source as the lock records it: a `path:` source is made absolute.
    pub(crate) source: LayerSource,
}

pub(crate) struct Resolver {
    fetcher: Fetcher,
    cwd: PathBuf,
}

impl Resolver {
    pub(crate) fn new(cwd: PathBuf) -> Self {
        Self {
            fetcher: Fetcher::new(),
            cwd,
        }
    }

    /// An absolute path with `/` separators, for a lock that is portable.
    fn absolute(&self, path: &str) -> Result<(PathBuf, String), Failure> {
        let full = if Path::new(path).is_absolute() {
            PathBuf::from(path)
        } else {
            self.cwd.join(path)
        };
        let absolute = std::path::absolute(&full)
            .map_err(|error| Failure::message(format!("cannot resolve `{path}`: {error}")))?;
        let text = absolute.to_string_lossy().replace('\\', "/");
        Ok((absolute, text.trim_end_matches('/').to_owned()))
    }

    pub(crate) fn resolve(&mut self, source: &LayerSource) -> Result<Resolved, Failure> {
        if let Some(path) = source.local_path() {
            let (directory, text) = self.absolute(path)?;
            if !directory.is_dir() {
                return Err(TemplateError::new(
                    codes::UNREADABLE,
                    format!("`{}` is not a directory", directory.display()),
                    "a `path:` source is a layer directory",
                    "check the path of the layer",
                )
                .into());
            }
            let files =
                read_directory(&directory).map_err(|error| Failure::message(error.message))?;
            let layer = Layer::load(&files)?;
            let pin = Pin {
                tag: None,
                commit: None,
                tree: layer.tree_hash(),
            };
            return Ok(Resolved {
                layer,
                pin,
                source: LayerSource::Path(text),
            });
        }
        let url = source
            .url()
            .ok_or_else(|| Failure::message("a source with no location"))?;
        let fetched = self
            .fetcher
            .fetch(&url, source.reference(), source.subdir())?;
        let mut files = MemorySource::new();
        for (path, bytes) in fetched.files {
            files.insert(path, bytes);
        }
        let layer = Layer::load(&files)?;
        Ok(Resolved {
            layer,
            pin: Pin {
                tag: source.reference().map(str::to_owned),
                commit: Some(fetched.commit),
                tree: fetched.tree,
            },
            source: source.clone(),
        })
    }

    /// The text of `shapes/<shape>.toml` of a policy.
    pub(crate) fn read_shape(
        &mut self,
        policy: &LayerSource,
        shape: &str,
    ) -> Result<String, Failure> {
        let missing = |why: &str| {
            Failure::from(TemplateError::new(
                codes::UNKNOWN_KIND,
                format!("there is no shape `{shape}` in the policy `{policy}`: {why}"),
                "`--shape` names a file of the policy's `shapes/` directory",
                "check the name of the shape and the `--policy` source",
            ))
        };
        if let Some(path) = policy.local_path() {
            let (directory, _) = self.absolute(path)?;
            let file = directory.join("shapes").join(format!("{shape}.toml"));
            return std::fs::read_to_string(&file)
                .map_err(|error| missing(&format!("{}: {error}", file.display())));
        }
        let url = policy
            .url()
            .ok_or_else(|| Failure::message("a source with no location"))?;
        let shapes = policy.join("shapes");
        let fetched = self
            .fetcher
            .fetch(&url, policy.reference(), shapes.subdir())?;
        let bytes = fetched
            .files
            .get(&format!("{shape}.toml"))
            .ok_or_else(|| missing("no such file"))?;
        String::from_utf8(bytes.clone()).map_err(|_| missing("the file is not UTF-8"))
    }
}
