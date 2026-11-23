+++
id = "DEC-0004"
title = "Codebase is one static Rust binary with strict lints"
kind = "architecture"
status = "accepted"
supersedes = []
affects = ["DEC-0002"]
+++

## Choice and reasons

One static binary installs without a runtime, in every repository, whatever its language. Rust matches Fonderie (forbid unsafe, deny unwrap, expect and panic in libraries). Rules beyond the declarative level run in a sandboxed embedded language, chosen by a spike (DEC-0010).

## Consequences

No GPL, AGPL or LGPL dependency (enforced by `cargo deny`, see `deny.toml`). The licence of Codebase itself is DEC-0030.
