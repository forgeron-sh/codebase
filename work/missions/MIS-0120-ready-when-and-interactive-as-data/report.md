# MIS-0120 report (coder)

## What was built

- **Contract** (`crates/codebase-contract/src/schema.rs`, `validate.rs`, `parse.rs`). `Task.ready_when` is `Option<ReadyWhen>` (`port` as `u32`, `log`, `http`, `timeout`, `deny_unknown_fields`) and `Task.interactive` is `Option<bool>`. `ReadyWhen::problems()` holds the shape rules (no probe, a port outside 1 to 65535, an empty `log`, an `http` that does not start with `http://`, has no host or has user information, a `timeout` that is not a duration or is over `1h`); `READY_TIMEOUT_DEFAULT` (`60s`) and `READY_TIMEOUT_MAX_MS` are exported for the scheduler. Each problem is a CBK-0108 (invalid value) at the line of the faulty key. The old string form is a CBK-0108 too: `from_serde` recognises serde's "invalid type: string ... expected struct ReadyWhen" and writes a message that names the table form. `schema/codebase-1.json` regenerated (port has min/max, log min length, http a pattern).
- **Plan** (`crates/codebase-plan/src/resolve.rs`, `types.rs`). `Task` carries `ready_when` (the table, nothing filled in) and `interactive`; `interactive` is a scalar override, `ready_when` is replaced whole by a `[project."x".tasks.<name>]` table; both have provenance. `schema/codebase-plan-1.json` regenerated.
- **Checks** (`crates/codebase-plan/src/graph.rs`, `codes.rs`). `long_running` runs in `checked()` over every task of the plan that is built, after the `needs` are resolved (so `^name` and selectors are checked after they are resolved): CBK-0660 `ready_when` without `persistent = true`; CBK-0661 a `ready_when` that `problems()` refuses; CBK-0662 a task that needs a persistent task with no `ready_when` (one error per edge, at the `needs` entry); CBK-0663 `persistent` with `retries` or `timeout` (one error naming both); CBK-0664 an interactive task whose `needs` closure holds a persistent task (one error listing them). Cycles do not loop (the closure is a visited set).
- **Cache.** `key_vs_affected.rs` clears `interactive` with the other non-hashed fields; no key changed.
- **Docs.** `docs/run.md` line 3 and `docs/plan.md` "Limits" say the cache is on by default (DEC-0066); the run table says the fields are read and checked and that `run` refuses them (CBK-0528) until MIS-0122; `docs/plan.md` has a section on the three fields and the five codes described once.

## Milestones and checks

| Id | Check | Result |
| --- | --- | --- |
| R1 | `cargo test -p codebase-contract --test parse --test merge --test json_schema`: 12 invalid fixtures `ready-when-*` (no probe, empty table, port 0 and 65536, empty log, `https://`, userinfo, no host, timeout over `1h`, bad timeout, unknown key, string form), valid fixture `ready-when.toml` (each probe alone, all three, a `1h` timeout, `interactive`), `all-sections.toml` moved to the table form, schema in step | pass |
| R2 | `cargo test -p codebase-plan --test resolve`: the fields and their provenance, nothing filled in when absent, a project override replaces the table whole, `resolve-overrides.json` and `schema/codebase-plan-1.json` updated; every other plan golden unchanged | pass |
| R3 | `cargo test -p codebase-plan --test graph` (a failing and a passing case for each of (a) to (e), a selector `needs`, an unselected faulty task, a shape error on a hand-built contract) and `cargo test -p codebase --test plan_cli` (JSON of a valid plan, exit 1 with the four constructible codes, exit 2 for the string form, every code described once in `docs/plan.md`) | pass |
| R4 | `plan_cli` docs test (no "off unless" in the two docs, fields documented); `cargo test -p codebase --test cache_run --test run_env --test explain_hash` pass, no key changed | pass |

`cargo nextest` is not installed here: `cargo test -p <crate> --test <name>` was used. `cargo fmt --all` and `cargo clippy --workspace --all-targets --locked -- -D warnings` are clean.

## Where the contract left room

- **Where each rule lives.** The shape of `ready_when` is in the contract crate (`ReadyWhen::problems`, reported as CBK-0108 with the line when a text is read). The plan runs the same function on the merged tasks (CBK-0661), so a table built by hand or merged from layers is checked too; the cross-task rules (CBK-0660, 0662, 0663, 0664) are plan only.
- **Codes.** CBK-0660 to CBK-0664 (the range CBK-0660 to CBK-0669 was free on `main`). CBK-0665 to CBK-0669 stay free. `codes::ALL` has them after CBK-0526; the "every code follows the last" test of `plan_cli` was changed to expect three ranges (517.., 660..664, 701..), since a gap was its point and the gap is now by design.
- **Layers.** Between two texts of `[tasks.<name>]` the contract merge goes by key (DEC-0016 table rule), exactly as `resources` does today: a layer's `port` and the repository's `log` are both kept. Only a `[project."x".tasks.<name>]` replaces the table whole. I read "like `resources`" as this, and did not change DEC-0015 or DEC-0016. If the owner wants a later `[tasks.x]` to replace the table whole, that is a change to the merge rule and needs a decision.
- **Fixture.** `tests/fixtures/plan/resolve/codebase.toml` had `persistent = false` with a `ready_when`, which CBK-0660 now refuses; it is `persistent = true` with a table, and the golden's line numbers moved by one for the tasks after it. New fixtures `long-running` and `long-running-bad`.
- **Test fixed after its commit.** None weakened. The test commit of R1 expected the string-form message to contain "`ready_when`" with backticks; the real message names the path (`tasks.dev.ready_when`), so the assertion became "ready_when". A line number of a plan test (the origin of CBK-0660) was written for the table header and corrected to the `ready_when` line.
- The R3 tests commit (`532e43b`) names the codes, which I declared in the same commit so it compiles; the checks came in the next commit.

## What I could not do or left out

- Nothing in this mission makes `codebase run` accept the fields (MIS-0122, MIS-0123).
- DEC-0080 point 6, "at most one interactive task is selected per run (a plan error otherwise)", is not in this mission's constraints and is not implemented; MIS-0123 should take it, with a code in the free CBK-0665 to CBK-0669.
- `docs/` has no page for CBK-0108 itself; the contract crate's codes are documented where they were, not extended here.
