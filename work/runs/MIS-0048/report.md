# MIS-0048 report (coder, condensed by the orchestrator)

Light lane, T1. Commits 2756f69 (tests), 93133ec (release), 7eb3e64 (shop change set to base 1.2.0), 9f6e302 (review).

- `layers/base` released as 1.1.0 with `CHANGELOG.md` (README front door, logo, new questions, Proprietary licence, shorter SECURITY and CONTRIBUTING, AGENTS.md GUIDE line, what happens to `owner`, what `update` from 1.0.0 does).
- Fixture `tests/fixtures/update/base-1.0.0/` from `git archive daa7b16^`.
- New tests in `crates/codebase/tests/base_layer_update.rs` (4): new prints base@1.1.0, tree changelog, end-to-end update from 1.0.0 (owner files untouched, `kept` for 3 seeded files, logo created, answers defaults, lock pinned, check-update 0), update with `--answers`.
- Orchestrator decision under owner delegation: the shop change set base moved to 1.2.0 (update_shop.rs expectations, expect/golden files and docs/update.md changed for version text only). Logged in the mission Log.
- Gate: fmt, clippy workspace, nextest 1454 passed 10 skipped, `xtask shop --check`, `codebase check` all clean.
- Tests changed after their commit: only the version expectations in `update_shop.rs` (MIS-0017), by the decision above.
