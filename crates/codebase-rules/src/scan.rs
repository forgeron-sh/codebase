//! `max_size` and `forbids_content`: how big a file is, and what it says anywhere in it.

use codebase_model::{Finding, Project, glob_matches};
use regex::bytes::Regex;

use crate::Failure;
use crate::codes;
use crate::index::{Ctx, resolve};
use crate::meta::{Meta, Place};

/// How many bytes at the start of a file are looked at for a NUL byte, which makes it binary.
const BINARY_PROBE: usize = 8192;

/// The `paths` of a rule: globs that select files, and globs that start with `!` that leave
/// some out. No selecting glob means every file.
pub(crate) struct Globs {
    include: Vec<String>,
    exclude: Vec<String>,
}

impl Globs {
    pub(crate) fn new(paths: &[String]) -> Self {
        let mut include = Vec::new();
        let mut exclude = Vec::new();
        for path in paths {
            match path.strip_prefix('!') {
                Some(rest) => exclude.push(rest.to_owned()),
                None => include.push(path.clone()),
            }
        }
        Self { include, exclude }
    }

    fn selects(&self, project: &str, file: &str) -> bool {
        let hit = |glob: &String| {
            // As `forbids`: a glob without a slash stands for the name at any depth.
            let absolute = if glob.contains('/') {
                resolve(project, glob)
            } else {
                resolve(project, &format!("**/{glob}"))
            };
            glob_matches(&absolute, file)
        };
        (self.include.is_empty() || self.include.iter().any(hit)) && !self.exclude.iter().any(hit)
    }
}

/// The bytes of a file, `None` when it is gone.
fn bytes(ctx: &Ctx<'_>, path: &str) -> Result<Option<Vec<u8>>, Failure> {
    match ctx.input.source.read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.not_found => Ok(None),
        Err(error) => Err(Failure::Source {
            path: path.to_owned(),
            message: error.message,
        }),
    }
}

/// A file of the project is over `limit` bytes.
pub(crate) fn max_size(
    ctx: &Ctx<'_>,
    meta: &Meta,
    projects: &[&Project],
    limit: u64,
    paths: &Globs,
    out: &mut Vec<Finding>,
) -> Result<(), Failure> {
    for project in projects {
        for file in ctx.owned(project) {
            if !paths.selects(&project.id, file) {
                continue;
            }
            let Some(content) = bytes(ctx, file)? else {
                continue;
            };
            let size = u64::try_from(content.len()).unwrap_or(u64::MAX);
            if size <= limit {
                continue;
            }
            out.push(meta.finding(
                codes::MAX_SIZE,
                format!("`{file}` is {size} bytes, over the limit of {limit} bytes"),
                "a large file does not belong in the repository",
                format!(
                    "remove `{file}`, or keep it outside the repository (git LFS, a release asset, a download)"
                ),
                Place::file(Some(&project.id), file, None),
            ));
        }
    }
    Ok(())
}

/// A file of the project has a text that matches `pattern`, anywhere. A binary file (a NUL
/// byte in its first 8 KiB) is not read. The finding names the line the first match starts
/// on, and never the text that matched.
pub(crate) fn forbids_content(
    ctx: &Ctx<'_>,
    meta: &Meta,
    projects: &[&Project],
    pattern: &Regex,
    paths: &Globs,
    out: &mut Vec<Finding>,
) -> Result<(), Failure> {
    for project in projects {
        for file in ctx.owned(project) {
            if !paths.selects(&project.id, file) {
                continue;
            }
            let Some(content) = bytes(ctx, file)? else {
                continue;
            };
            let probe = content.get(..BINARY_PROBE).unwrap_or(&content);
            if probe.contains(&0) {
                continue;
            }
            let Some(found) = pattern.find(&content) else {
                continue;
            };
            let before = content.get(..found.start()).unwrap_or(&[]);
            let newlines = before.iter().filter(|byte| **byte == b'\n').count();
            let line = u32::try_from(newlines + 1).unwrap_or(u32::MAX);
            out.push(meta.finding(
                codes::FORBIDS_CONTENT,
                format!("`{file}` has content that this rule forbids, at line {line}"),
                "this text must not be in the repository",
                format!("remove the text at line {line} of `{file}`"),
                Place::file(Some(&project.id), file, Some(line)),
            ));
        }
    }
    Ok(())
}
