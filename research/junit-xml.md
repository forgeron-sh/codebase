# JUnit XML: real samples and the XML parser (MIS-0041, spike S6)

Written on 2026-12-03 by the coder of MIS-0041, from reports produced in this session by the runners themselves and from the parsers' own sources and behaviour. Nothing here is from memory: every report quoted is committed under `tests/fixtures/junit/`, and every measure below was taken on the machine of the session (Linux x86_64).

## 1. The samples

Each runner was run on a small throwaway project in a scratch directory outside the repository. Each project has the same four tests: one that passes (`adds`), one that always fails (`subtracts wrongly`), one skipped (`divides later`) and one that fails on its first run and passes afterwards (`fails once then passes`: it writes a marker file into the directory `S6_MARKER_DIR` names, a fresh temporary directory per run, and fails when the marker did not exist yet). Each runner was run twice, each time with a fresh marker directory:

- `report.xml`: without retries, so `fails once then passes` fails;
- `report-retry.xml`: with one retry, so `fails once then passes` fails and then passes, and `subtracts wrongly` fails twice.

| Runner | Version | How it was obtained | Command (from the project directory) | Date (UTC) |
| --- | --- | --- | --- | --- |
| vitest | 5.1.2 (newest stable on the npm registry that day) | `npm install --save-exact vitest@5.1.2` | `npx vitest run --reporter=junit --outputFile=report.xml`; `npx vitest run --retry=1 --reporter=junit --outputFile=report-retry.xml` | 2026-12-03 10:18 |
| cargo-nextest | 0.9.152 (commit 26ebeda79, the one installed in the session) | `~/.cargo/bin/cargo-nextest`, rustc 1.93.0 | `cargo nextest run --no-fail-fast` and `cargo nextest run --profile retry --no-fail-fast`, `RUST_BACKTRACE=0`, with the `.config/nextest.toml` below | 2026-12-03 10:19 |
| bun test | 1.4.5 (the version `registry/tools/README.md` records and its fixture `bun-v1.4.5-SHASUMS256.txt` pins) | `npm install --save-exact @oven/bun-linux-x64-baseline@1.4.5`, `bin/bun --version` printed `1.4.5` | `bun test --reporter=junit --reporter-outfile=report.xml`; `bun test --retry=1 --reporter=junit --reporter-outfile=report-retry.xml` | 2026-12-03 10:19 |

The nextest configuration of the scratch project:

```toml
[profile.default.junit]
path = "junit.xml"
report-skipped = "ignored"
store-success-output = false

[profile.retry]
retries = 1

[profile.retry.junit]
path = "junit.xml"
report-skipped = "ignored"
```

Without `report-skipped`, nextest 0.9.152 writes no `<testcase>` for an `#[ignore]` test at all (its own configuration schema: "Skipped tests are not emitted by default to keep machine-readable output stable"); a first run without it gave a report of three cases and `skipped="0"`. `report-skipped = "ignored"` is nextest's own opt-in and is what a repository wanting skips in its report sets. The Rust tests of the scratch project are in `src/lib.rs`, module `math`, the skipped one `#[ignore = "divides later"]`.

Edits made to the reports before committing them, and nothing else (each file is otherwise as the runner wrote it, byte for byte):

| File | Edit |
| --- | --- |
| `vitest/report.xml`, `vitest/report-retry.xml` | `hostname="vm"` replaced by `hostname="host"`; the `timestamp` of the `<testsuite>` replaced by `2026-12-03T00:00:00.000Z` (one line each) |
| `nextest/report.xml`, `nextest/report-retry.xml` | every `timestamp="2026-12-03T…+00:00"` replaced by `timestamp="2026-12-03T00:00:00.000+00:00"` (4 lines and 6 lines). The `uuid` of the run and the thread numbers in the messages are kept: they are neither a host, a user, a path nor a time |
| `bun/report.xml`, `bun/report-retry.xml` | `hostname="vm"` replaced by `hostname="host"` (2 lines each) |

No report holds an absolute path or a user name: vitest and bun write paths relative to the project, nextest writes `src/lib.rs`. No secret: the reports hold the test names, the assertion messages and, for nextest, the captured output of the failing tests.

## 2. How each runner writes an outcome

| | vitest 5.1.2 | cargo-nextest 0.9.152 | bun test 1.4.5 |
| --- | --- | --- | --- |
| Root | `<testsuites name="vitest tests">` | `<testsuites name="nextest-run">` | `<testsuites name="bun test">` |
| Suites | one `<testsuite>` per file, `name` = the file relative to the root | one `<testsuite>` per test binary, `name` = the binary id (`nextest` here, the crate's name) | **nested**: one `<testsuite>` per file (`name` = the file), and inside it one `<testsuite>` per `describe` block |
| `classname` | the file | the binary id | the innermost `describe` name |
| `name` | the `describe` names and the test name joined by ` > ` | the test path (`math::adds`) | the test name only |
| Pass | `<testcase>` without child element | `<testcase/>` | `<testcase/>` |
| Failure | `<failure message="…" type="…">` with the stack as text | `<failure message="…" type="test failure with exit code 101">`, plus `<system-out>` and `<system-err>` | `<failure type="…" message="…">` with the stack as text (newlines as `&#10;`) |
| Error | not produced by these tests; vitest counts `errors="0"` | not produced | not produced |
| Skip | `<skipped/>` | `<skipped message="Skipped: test does not match the run-ignored option"/>`, only with `report-skipped` | `<skipped />` |
| Retry, failed then passed | **no trace**: the case is written as a pass | the case passes and holds one `<flakyFailure>` per failed attempt (with its own `<system-out>`/`<system-err>`) | **no trace**: the case is written as a pass |
| Retry, failed every time | **one `<failure>` per attempt** in the same `<testcase>` (two here) | one `<failure>` (the last attempt) and one `<rerunFailure>` per earlier attempt | one `<failure>` |
| `time` | on every case and suite | on every case; the suite has none | on every case and suite |
| Order of cases | declaration order | completion order (not deterministic) | declaration order |

So only nextest records a rerun inside the report. With vitest's and bun's own retry options, a flaky test can only be seen by Codebase when Codebase itself retries the task (`retries` of the contract) and each attempt writes its own report: the test failed in the report of attempt 1 and passed in that of attempt 2.

## 3. The identity of a test

The contract's rule is (testsuite `name`, testcase `classname`, testcase `name`). Checked on the samples, it does not hold for bun: the innermost suite of a bun case is the `describe` block, so two files with a `describe("math")` each would give the same identity, kept apart only by an occurrence number that depends on file order. **Refinement**: the suite part of the identity is the list of the `name`s of every enclosing `<testsuite>`, outermost first (`["math.test.ts", "math"]` for bun, `["math.test.js"]` for vitest, `["nextest"]` for nextest). On vitest and nextest, which do not nest, the list has one element and the rule is the contract's. Checked on the six reports: every case has a distinct identity, and each case has the same identity in `report.xml` and `report-retry.xml` of its runner, which is what matching across attempts needs. Two cases with the same identity in one report are kept apart by their occurrence number (0, 1, …), as the contract says; none of the samples has one.

## 4. The parsers compared

Three candidates, each tried in a scratch crate outside the repository with `default-features = false` and an exact version, on the six samples and on two hostile reports:

- `xxe.xml`: `<!DOCTYPE testsuites [<!ENTITY e SYSTEM "file:///…/canary.txt">]>`, with `&e;` in a case name and in a failure message; the canary file exists;
- `laughs.xml`: the classic "billion laughs", ten levels of ten references (`&lol9;` expands to 10^9 `lol`).

Each spike program prints one line per case: suite list, `classname`, `name`, outcome, message. Outcome rule used: a `<failure>` or `<error>` child makes the case `failed`; else a `<skipped>` makes it `skipped`; else a `<flakyFailure>` or `<flakyError>` makes it `flaky`; else `passed`. The message is the `message` attribute of the first failure-like child.

| Criterion | `quick-xml` 0.42.0 | `roxmltree` 0.21.2 | `xml` 1.4.0 (what replaced `xml-rs`: the same repository, `kornelski/xml-rs`, publishes its 1.x line as `xml`) |
| --- | --- | --- | --- |
| Licence | MIT | MIT OR Apache-2.0 | MIT |
| On the allow list of `deny.toml` | yes | yes | yes |
| Last release (crates.io, read on 2026-12-03) | 2026-08-22 | 2026-10-24 | 2026-08-06 |
| `#![forbid(unsafe_code)]` in the crate | yes | yes | yes |
| Features needed | none (`default = []`) | none (`default = ["std", "positions"]`; neither is needed) | none |
| Crates added to `Cargo.lock` of the repository | 1 (`quick-xml`; its `memchr` 2.8.3 is already locked) | 1 (`roxmltree`; its `memchr` 2.8.3 is already locked) | 1 (`xml`, no dependency) |
| Model | pull parser (events) | read-only tree (DOM) over the input `&str` | pull parser (events) |
| The six samples | same lines as read by eye, once the program ignores `GeneralRef` events: 0.42 reports `&apos;` and `&#10;` in text as separate events, and a first version of the program that refused them failed on nextest and bun | same lines as read by eye, first try | same lines as read by eye, first try |
| `xxe.xml` | `DocType` event; the parser resolves no entity; refused by the program | refused by the parser: "XML with DTD detected" (`ParsingOptions::allow_dtd` is `false` by default; external entities would also need a resolver function the caller passes) | **accepted**: the DTD is read, the external entity silently expands to an empty string (`name=""`) |
| `laughs.xml` | refused by the program (`DocType`) | refused by the parser, same error | **accepted**: one level of the internal entity is substituted (`name="&lol8;&lol8;…"`), no recursion |
| Files and network on `xxe.xml` (`strace -f -e trace=open,openat,connect,socket`) | the report only; no open of the canary, no socket | same | same |
| Time and peak memory on `laughs.xml` | 0.002 s, 12.6 MiB | 0.001 s, 12.5 MiB | 0.001 s, 12.4 MiB |

All three meet the hard criteria. The choice is **`roxmltree` 0.21.2**:

- it refuses any DTD by default, so neither an entity nor an expansion can happen and the hostile reports are refused by the parser itself, not by code of ours that must remember to refuse an event; `xml` 1.4.0 accepts both and substitutes entities in a way that is surprising (one level), which is the opposite of what a reader of untrusted reports wants;
- it has a node limit (`ParsingOptions::nodes_limit`), a second bound beside the 16 MiB file limit of the mission: Codebase sets it to 1 000 000 nodes. Measured with the spike program on a 16 MiB report of about 840 000 `<testcase/>`: 0.85 s and 101 MiB peak including the program's own output buffering; on 16 MiB of 4 million empty elements the limit refuses the report (71 MiB peak);
- the tree fits the nested suites of bun with no state machine of our own; `quick-xml`'s API changed between minor versions (0.42 deprecates `unescape_value` and splits references out of text), which the spike hit at once;
- it is the most recently released of the three and adds one crate to the lock, as the others.

Its one constraint: it reads a `&str`, so a report that is not UTF-8 is an error ("the report is not UTF-8"). The three runners write UTF-8 and declare it.

`roxmltree` goes in `[workspace.dependencies]` as `roxmltree = { version = "=0.21.2", default-features = false }`, used by `crates/codebase-junit` only (a ban in `deny.toml` with `wrappers = ["codebase-junit"]`).

## 5. Sources

- The runners' output, committed: `tests/fixtures/junit/{vitest,nextest,bun}/{report,report-retry}.xml`.
- nextest's `report-skipped` setting and its default: the JSON schema of the configuration embedded in the `cargo-nextest` 0.9.152 binary (`ReportSkipPolicy`).
- crates.io API (`https://crates.io/api/v1/crates/<name>`), read on 2026-12-03, for the versions, dates and licences; the sources of the three crates as cargo downloaded them, for `forbid(unsafe_code)`, the features and `ParsingOptions`.
