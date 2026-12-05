# Product

The current state of what the product is. It changes through a decision's delta or a question's answer, in the same pull request.

## Identity

A repository has a shape: the files it must carry, the kinds of project it holds, who may depend on whom, which licence covers which folder, which toolchains are pinned. Today that shape lives in people's heads and in scripts copied from repository to repository, so it drifts.

Codebase is the contract of a repository. A `codebase.toml` says what the repository must be; Codebase creates it that way, verifies it stays that way, updates it when the standard changes, and, in time, runs its tasks and caches their results with no other tool installed. It works the same for TypeScript, Rust, Python, Go and whatever comes next.

It succeeds when a new repository is born conformant in one command, when a drifting one says exactly what is wrong and how to fix it, and when a fleet of repositories can be kept on one standard without anyone copying files by hand.

## Glossary

| Id | Term | Meaning |
| --- | --- | --- |

## Features

| Id | Feature | Status | Since |
| --- | --- | --- | --- |

Status: `proposed`, `building`, `live`, `deprecated`, `removed`.
