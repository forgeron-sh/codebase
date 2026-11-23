# Contributing to shop-rust

Thank you for helping. A few rules keep the repository easy to change.

## Before you start

- Read `AGENTS.md`: it is written for people as much as for agents.
- Open an issue for a change that is not obvious, before you write it.

## Making a change

1. Create a branch from the default branch.
2. Make the change, with its tests.
3. Run `codebase check`, and the checks the repository lists in `AGENTS.md`.
4. Commit with a Conventional Commit message (`feat(scope): subject`, `fix: subject`).
5. Open a pull request that says what changed and why.

## Dependencies

Pin exact versions where `codebase.toml` asks for it, and commit the lockfile.
Do not add a dependency whose licence is GPL, AGPL or LGPL.

## Secrets

Never commit a secret. If you did, rotate it first, then remove it.

## Reporting a vulnerability

Do not open a public issue. Follow `SECURITY.md`.
