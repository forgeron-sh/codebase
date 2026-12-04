<!-- codebase:begin agents/base -->
# shop: instructions for agents

Run `codebase check` before every commit: it certifies that the repository follows
`codebase.toml`.

- If .codebase/update/GUIDE.md exists, an update of the layers is in progress: read it first and follow it.
- Commit messages are Conventional Commits.
- Never commit a secret. Pin versions as `codebase.toml` says, and commit the lockfile.
- `CLAUDE.md` is one line, `@AGENTS.md`: edit this file, not that one.
<!-- codebase:end -->

<!-- codebase:begin agents/ts -->
## TypeScript

- Pin exact versions in every `package.json` (DEC-0032) and commit `package-lock.json`.
- An app is never imported: shared code goes to `packages/`.
- Add a project with `codebase add package <name> --lang ts` or `codebase add app <name> --lang ts`.
<!-- codebase:end -->

<!-- codebase:begin agents/rust -->
## Rust

- No `unsafe`, `unwrap`, `expect`, `panic` or indexing in library code: the workspace lints say so.
- Add a crate with `codebase add crate <name> --lang rust`. Do it first in a new repository: until it has a crate, `codebase run check` stops on CBK-0522 (its steps `fmt`, `clippy` and `test` select no task).
- Run `codebase run check`: `codebase check`, then `fmt`, `clippy` and `test` of every crate. `codebase run deny` runs `cargo deny check` when cargo-deny is installed.
<!-- codebase:end -->
