+++
id = "MIS-0034"
title = "Hardening the version sources: bounded `git ls-remote`, no silent drop, index memory, template `v`"
initiative = "INI-0003"
status = "done"
depends_on = ["MIS-0033"]
decided = ["DEC-0019", "DEC-0039", "DEC-0046"]
touches = ["crates/codebase-store/", "crates/codebase-vcs/", "crates/codebase/src/main.rs", "crates/codebase/src/tool_common.rs", "crates/codebase/tests/", "tests/fixtures/", "tests/expect/", "docs/tools.md", "docs/cli.md", "docs/store.md"]
risk = "T1"
needs_owner = []
+++

## Objective

The version sources that resolve `latest` (MIS-0031, MIS-0032) cannot hang without bound, never drop a release silently, read a large `json-index` in memory near its size, and read a tag through its template without the extra `v` that lets `bun-vv9.9.9` win. Two stale texts are corrected. Nothing else in the behaviour of `tool add`, `tool outdated` or `setup` changes.

## Why

The notebook of INI-0003 holds the leftovers of these missions: NB-0048 (no timeout on `git ls-remote`), NB-0049 (an 8 MiB index peaks at about 730 MB; a version above `u64::MAX` is dropped silently; a wrong doc comment; a byte-order mark), NB-0050 (the `v` read after a template, N-1 of the MIS-0032 review; a stale help text). Each is small, local and testable offline. The owner asked for the hardening missions to be run in autonomy, with the most conservative choice that works cleanly; Windows must not regress.

## Constraints

- **H1, `git ls-remote` is bounded.** `codebase_vcs::list_tag_names` (only this call; `list_tags` and the helper `run_bytes` of DEC-0046 keep their behaviour for their other callers) passes `-c http.lowSpeedLimit=1 -c http.lowSpeedTime=<N>` before `ls-remote`, `N` a named constant of 60 seconds documented in `docs/tools.md`: a transfer below one byte per second for `N` seconds ends with the existing error (`GitErrorKind::Failed`, the code `tool add` already gives for it). Its doc comment says what the code does: git's order kept, duplicates not removed, unless the coder makes the code match the old comment (then a test proves it). Test: an offline check that the arguments are passed (the existing local bare-repository tests still pass); a slow-server test is not required.
- **H2, no silent drop of a large version.** A core number above `u64::MAX` is either ranked by its value (compare by length, then bytes; leading zeros are already refused) or the version is refused with a count or message the user sees; it is never ignored without a trace. Choose ranking by value unless it needs a new dependency. Tests: `99999999999999999999.0.0` against `1.0.0` in an index and in tags.
- **H3, index memory.** `read_index` (`crates/codebase-store/src/latest.rs`) no longer builds a `serde_json::Value` of the whole document: each entry is deserialised keeping only the string under `path` (for example a struct with `serde_json::value::RawValue` or `IgnoredAny` for the rest, or a map visitor), with the same results, the same skipped count and the same errors and codes as today for every case of the existing tests. Measure the peak memory of the 8 MiB case before and after (the method the MIS-0031 review used, `work/runs/MIS-0031/review.md`) and give both in the report; the target is a peak within a few times the document size. No new dependency (`serde_json` features already in the workspace, or `serde` derive, are fine).
- **H4, the `v` after a template.** With a tag template, the version is what `{version}` matched, with no `v` removed: `bun-vv9.9.9` under `bun-v{version}` is not a candidate. Without a template (`json-index`, `git-tags` with no `tag`, `github-releases` with no `tag`), the leading `v` is removed as today. `docs/tools.md` states the rule. Tests: `bun-vv9.9.9` beside `bun-v1.4.5` gives `1.4.5`; `v24.22.3` in an index still gives `24.22.3`; the existing Bun and Node fixtures give the same answers.
- **H5, two texts.** The help of `tool add` in `crates/codebase/src/main.rs` says `latest` is the newest release of the tool's version source, whatever the source (NB-0050); `docs/cli.md` if it repeats the help. `docs/tools.md` says that an index starting with a byte-order mark is refused with CBK-0501 (behaviour unchanged).
- Out of these, nothing changes: not the cache format of `tool outdated`, not the lock rule of exact versions, not the build-metadata characters (NB-0049 leaves that open), not `github-releases` templates with two `{version}`.
- The rules of `AGENTS.md`; no new third-party dependency; no `unsafe`. The CI portability lessons of MIS-0026 to MIS-0033 (gated items, generous time bounds, temporary directories only, decoys only there, never a real system path written or linked); `cargo fmt --all` before every push.

## Spikes

None.

## Out of scope

Build metadata characters, BOM acceptance, a deadline in `run_bytes` for every caller, a custom CA bundle (NB-0050), the licence question (NB-0050), `LOCALAPPDATA` (NB-0047), the `github-releases` two-`{version}` check.

## Context

NB-0048, NB-0049, NB-0050; `crates/codebase-store/src/latest.rs`, `releases.rs`; `crates/codebase-vcs/src/tags.rs`, the helper of DEC-0046; `crates/codebase/src/tool_common.rs`, `main.rs`; `docs/tools.md`; MIS-0031 and MIS-0032 (Logs, reviews in `work/runs/`).

## Milestones and acceptance checks

| Id | Result | Check |
| --- | --- | --- |
| J1 | bounded `ls-remote`, the `v` after a template, the large version | `cargo nextest run -p codebase-store -p codebase-vcs` and `-p codebase --test tool_cli`: H1 arguments, H2 and H4 cases (each fails before: no `-c`, `9.9.9` chosen, the large version dropped) |
| J2 | index memory | the tests of `read_index` unchanged and passing; the report gives the peak memory before and after for an 8 MiB index |
| J3 | texts, nothing else changed | H5; `cargo nextest run --workspace --locked`, clippy, `cargo deny check`, `cargo xtask lint-selftest` and `cargo xtask shop --check` clean; CI green on the three systems |

## Stop when

H3 needs a new dependency or changes an error code; H1 needs a change of `run_bytes` for its other callers; H4 changes the answer for the real Node or Bun fixtures.

## Log

- 2026-12-01, coder: started on `claude/mis-0034-version-sources-hardening` from 95ed663. No spike. J1, J2, J3 pass locally (workspace nextest, clippy, deny, lint-selftest, shop --check). H2: ranked by value. H3 peak for the 8 MiB `{"a":1}` index: 739 528 kB before, 18 804 kB after. No stop condition met. Findings in NB-0054. CI runs on the pull request the orchestrator opens; status stays `running` until it is green on the three systems.
- 2026-12-01, orchestrator: CI green on the three systems at bfe0cf3 (`ci` 46613192934; `tools-real` 46613192977, real Node and Bun). Status `review`.
- 2026-12-01, reviewer (fresh, light lane, `work/runs/MIS-0034/review.md`, f35b1bf): valid, no blocking finding. fmt, clippy clean; nextest 1160 passed, 9 skipped. The H3 visitor matched the old `Value` reader on 600 237 results (200 079 documents, three keys each: nesting, duplicate and escaped keys, surrogates, invalid UTF-8, `1e400`, BOM, random mutations), error messages included; 8 MiB peak 731 MB before, 10 MB after. The real Bun tags and Node index give the same answers.
- 2026-12-01, orchestrator: done. The coder's report was refused to the coder by the harness and committed by the orchestrator from its text (bfe0cf3). H5's wording (name CBK-0501 in `docs/tools.md`) conflicts with an existing test; the constant is named there and the code in `docs/store.md`, accepted. `Cargo.lock` gained one line for the allowed workspace `serde`, outside the touches, accepted. Review candidates in NB-0055.
