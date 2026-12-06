+++
id = "TSK-0054"
title = "MIS-0034 leftovers: docs/tools.md names only its crate's codes, Cargo.lock outside touches, no --help in the binary"
status = "triage"
priority = ""
source = "NB-0054 (archive/notebook/NB-0054-mis-0034-version-sources-hardening-leftovers.md)"
closed_by = ""
+++

From MIS-0034 (the coder, `docs/tools.md`, `crates/codebase-store/Cargo.toml`, `crates/codebase/src/main.rs`).

- H5 asked `docs/tools.md` to say that an index starting with a byte-order mark is refused "with CBK-0501". `crates/codebase-tools/tests/schema.rs` (`every_code_of_the_crate_is_listed_and_listed_once`) refuses any `CBK-nnnn` in `docs/tools.md` that is not a code of `codebase-tools`: naming CBK-0501 (or CBK-0460 for the low-speed limit) there fails the workspace tests. `docs/tools.md` names the code by its constant (`codebase_store::codes::RELEASE_UNREADABLE`) and points to `docs/store.md`, whose CBK-0501 entry now names the byte-order mark. A contract that asks for a code in `docs/tools.md` should name it through `docs/store.md` or `docs/cli.md` instead.
- The streaming reader of `read_index` needs the `serde` traits (`DeserializeSeed`, `Visitor`): `codebase-store` now depends on `serde` (a workspace dependency, no new crate), which adds one line to `Cargo.lock`, a file not in the `touches` of MIS-0034. Any mission that adds a workspace dependency to a crate touches `Cargo.lock`; contracts could list it.
- The binary is built with clap without its `help` feature: `codebase tool add --help` is "unexpected argument", so the `.help(...)` texts of `main.rs` are never shown to a user. The H5 test reads the text from `command()` in a unit test of `main.rs`. Whether the help should be reachable is for the owner.
- `serde::de::IgnoredAny` is not a drop-in for passing over a value in `serde_json`: it skips numbers without the range check, so `1e400` that a `Value` parse refuses would be accepted. `read_index` uses its own `AnyValue` visitor (through `deserialize_any`) so that the same documents are JSON as before; a later change to `IgnoredAny` would loosen the reader silently (the test `an_index_entry_keeps_only_the_string_under_its_key` has the `1e400` case).
- `tool add` does not keep its `latest` answer in `cache/releases/` (only `tool outdated` does): a `tool outdated` right after a `tool add @latest` asks the source again. Not a bug; the first H4 command test assumed otherwise and was corrected.
