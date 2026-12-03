# Contributing to shop-rust

## Setup

Install `codebase`, then read `AGENTS.md`: it is written for people as much as for agents.

## Making a change

1. Create a branch from the default branch (`feat/<subject>`, `fix/<subject>`).
2. Make the change, with its tests.
3. Run `codebase run check`: it certifies the contract and runs the checks of the repository.
4. Commit with a Conventional Commit message (`feat(scope): subject`, `fix: subject`).
5. Open a pull request that says what changed and why.

Pin exact versions and commit the lockfile. No dependency under GPL, AGPL or LGPL. Never
commit a secret: if you did, rotate it first. A vulnerability is reported as `SECURITY.md`
says, never in a public issue.
