# Contributing to Codebase

Codebase is built by missions, not by ad hoc changes. The process is in `work/README.md`.

## Before you start

- Read `AGENTS.md` and `work/README.md`. The accepted decisions in `work/decisions/` are the
  authority: when another document disagrees with one, the decision wins.
- A change that is not a mission starts with an issue.

## Making a change

1. Create a branch from the default branch.
2. Write the check of the change first (a failing test or command), then make it pass.
3. Run what CI runs: `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`,
   `cargo nextest run --workspace --locked`, `cargo deny check`, `cargo xtask lint-selftest`
   and `cargo run -p codebase --locked -- check`.
4. Commit with a Conventional Commit message, with no attribution line.
5. Open a pull request that says what changed and why.

## Dependencies

Pin exact versions (no `^`, no `*`) and commit `Cargo.lock`. Do not add a dependency whose
licence is GPL, AGPL or LGPL: `cargo deny check` refuses it.

## Secrets

Never commit a secret, not even in a fixture or a log. Fixtures use obviously fake values.

## Reporting a vulnerability

Do not open a public issue. Follow `SECURITY.md`.
