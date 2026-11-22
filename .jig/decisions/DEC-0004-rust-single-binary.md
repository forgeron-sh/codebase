+++
id = "DEC-0004"
title = "Hallmark is one static Rust binary with strict lints"
kind = "architecture"
supersedes = []
enforced_by = []
advisory = true
affects = ["DEC-0002"]
+++

## Choice and reasons

One static binary installs without a runtime, in every repository, whatever its language. Rust matches Fonderie (forbid unsafe, deny unwrap, expect and panic in libraries) and Jig. Rules beyond the declarative level run in a sandboxed embedded language, to be chosen by a Bench spike.

## Consequences

No GPL, AGPL or LGPL dependency (see `[licences]` in `.jig/config.toml`). The licence of Hallmark itself is not decided: it is a question for the owners, with the open-core boundary.
