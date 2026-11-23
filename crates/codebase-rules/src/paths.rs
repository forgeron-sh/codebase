//! `requires` and `forbids`: which files a project has.

use codebase_model::{Finding, Project};

use crate::codes;
use crate::index::{Ctx, matching, resolve};
use crate::meta::{Meta, Place};

/// Files a project must have. `?` at the end of a pattern marks an optional file.
pub(crate) fn requires(
    ctx: &Ctx<'_>,
    meta: &Meta,
    projects: &[&Project],
    patterns: &[String],
    out: &mut Vec<Finding>,
) {
    for project in projects {
        for pattern in patterns {
            if pattern.ends_with('?') {
                continue;
            }
            let absolute = resolve(&project.id, pattern);
            if !matching(&ctx.files, &absolute).is_empty() {
                continue;
            }
            let fix = if crate::index::is_glob(&absolute) {
                format!("add a file that matches `{absolute}`")
            } else {
                format!("create the file `{absolute}`")
            };
            out.push(meta.finding(
                codes::REQUIRES,
                format!("`{}` is missing `{pattern}`", project.id),
                "every project of this kind has this file",
                fix,
                Place::file(Some(&project.id), &absolute, None),
            ));
        }
    }
}

/// Files a project must not have.
pub(crate) fn forbids(
    ctx: &Ctx<'_>,
    meta: &Meta,
    projects: &[&Project],
    patterns: &[String],
    out: &mut Vec<Finding>,
) {
    for project in projects {
        for pattern in patterns {
            let absolute = resolve(&project.id, pattern);
            // A pattern without a slash stands for the file at the root of the project and
            // anywhere below it: `.env` forbids `apps/web/.env` and `apps/web/src/.env`.
            let candidates: Vec<&String> = if pattern.contains('/') || pattern.starts_with('/') {
                matching(&ctx.files, &absolute)
            } else {
                let deep = resolve(&project.id, &format!("**/{pattern}"));
                matching(&ctx.files, &deep)
            };
            for file in candidates {
                out.push(meta.finding(
                    codes::FORBIDS,
                    format!("`{}` has `{file}`, which is forbidden", project.id),
                    "this file must not be in the repository",
                    format!("remove it with `git rm {file}`"),
                    Place::file(Some(&project.id), file, None),
                ));
            }
        }
    }
}
