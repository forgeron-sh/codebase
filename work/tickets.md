# Tickets

Every ticket, one row. Prefix by type: `DEF` bug, `RSK` risk, `DBT` debt, `TSK` task, `REQ` request, `QST` question. Non-blocking findings of a mission land here in `triage`; they are sorted when a delivery ends.

States: `triage`, `backlog`, `shaping`, `planned`, `in_progress`, `done`, `wont_do`; `planned`, `in_progress` and `done` follow the mission that lists the ticket in `closes`. A question is `open`, `answered` or `assumed`.

| Id | Title | Status | Priority | Source | Closed by |
| --- | --- | --- | --- | --- | --- |
| DEF-0001 | A key conflict leaves no marker, so --continue accepts it | triage |  | NB-0001 |  |
| DEF-0002 | --abort after a commit made during the update leaves git status non-empty | triage |  | NB-0002 |  |
| DEF-0003 | The after phase of migrations runs even when conflicts remain | triage |  | NB-0003 |  |
| DEF-0004 | A move or rename_project drops the executable bit | triage |  | NB-0004 |  |
| DEF-0005 | A moved managed file conflicts when its text changes upstream | triage |  | NB-0005 |  |
| DBT-0006 | Error codes CBK-0400 to CBK-0418 and 0425 to 0426 are in codebase-template, 0419 to 0424 in codebase-update | triage |  | NB-0006 |  |
| DEF-0007 | check-update fails the whole command when one layer cannot be compared | triage |  | NB-0007 |  |
| DBT-0008 | Migration paths are validated when a layer is loaded, not in the runner | triage |  | NB-0008 |  |
| RSK-0009 | The state and conflicts/ have no size cap | triage |  | NB-0009 |  |
| DEF-0010 | A changed line with a secret is copied into the guide, the state and conflicts/ | triage |  | NB-0010 |  |
| TSK-0011 | Guide wording: sidecars, CRLF, resolved conflicts, unrelated changelogs | triage |  | NB-0011 |  |
| RSK-0012 | conflicts/<path>/base adds about 35 characters to a path | triage |  | NB-0012 |  |
| TSK-0013 | The shop update test has no seeded file that upstream changes and the user edited | triage |  | NB-0013 |  |
| DBT-0014 | The shop-v2 fixtures are full copies of layer files and drift silently | triage |  | NB-0014 |  |
| DEF-0015 | The first line of an update prints rust 1.0.0 → 1.0.0 | triage |  | NB-0015 |  |
| DEF-0016 | The manifest accepts control characters and an empty host | triage |  | NB-0016 |  |
| DEF-0017 | Licence rule: `A OR B` with one copyleft side is accepted | triage |  | NB-0017 |  |
| TSK-0018 | Provenance keys of sigstore, minisign and pgp-checksums are not defined | triage |  | NB-0018 |  |
| DEF-0020 | Lax checks of the lock, and a broken lock in a repository without tools | triage |  | NB-0020 |  |
| TSK-0021 | MIS-0020 review leftovers | triage |  | NB-0021 |  |
| TSK-0022 | A streaming xz decoder with an output limit is needed | triage |  | NB-0022 |  |
| TSK-0023 | Time bound of the deep-paths memory test depends on the file system | triage |  | NB-0023 |  |
| TSK-0024 | Two round-4 tests of codebase-fetch do not distinguish old code from fixed code | triage |  | NB-0024 |  |
| RSK-0025 | Disk use of codebase-fetch beyond max_extracted_bytes is not bounded | triage |  | NB-0025 |  |
| TSK-0026 | Residual extraction behaviours of codebase-fetch not decided | triage |  | NB-0026 |  |
| TSK-0027 | codebase-store: residual limits of the stale rule and of fsync | triage |  | NB-0027 |  |
| RSK-0028 | codebase-store: nothing verified on macOS and Windows | triage |  | NB-0028 |  |
| DBT-0029 | codebase-store: test hook is public and two tests are guards | triage |  | NB-0029 |  |
| TSK-0031 | Small leftovers of the tool commands | triage |  | NB-0031 |  |
| TSK-0032 | exec and doctor: residual limits | triage |  | NB-0032 |  |
| RSK-0033 | exec --strict on Windows and the other unverified platforms | triage |  | NB-0033 |  |
| TSK-0034 | Write safety: what MIS-0024 left | triage |  | NB-0034 |  |
| TSK-0036 | The task plan: performance and small leftovers | triage |  | NB-0036 |  |
| DEF-0037 | The layer merge drops entries that start with `!` | triage |  | NB-0037 |  |
| TSK-0038 | codebase run: limits of the output and the signals, written in words | triage |  | NB-0038 |  |
| TSK-0039 | codebase run: scheduler cost and retries | triage |  | NB-0039 |  |
| TSK-0040 | codebase run: process control not done | triage |  | NB-0040 |  |
| TSK-0041 | codebase run: the review flow of a T2 mission | triage |  | NB-0041 |  |
| TSK-0042 | The resource broker: holder file races, leftovers and permissions | triage |  | NB-0042 |  |
| TSK-0043 | The resource broker: what the contract and the design still say differently | triage |  | NB-0043 |  |
| TSK-0044 | Leftovers after the hardening of INI-0003 | triage |  | NB-0044 |  |
| TSK-0045 | The first real manifest: what Node.js left open | triage |  | NB-0045 |  |
| TSK-0046 | MIS-0029 review leftovers: lock stability test, the Windows strict narrowing, a changed exit code | triage |  | NB-0046 |  |
| TSK-0047 | MIS-0030 leftovers: npm's cache under --strict on Windows, two names kept without evidence | triage |  | NB-0047 |  |
| TSK-0048 | Version sources: what MIS-0031 left open (a git-tags template, no git timeout, the registry README) | triage |  | NB-0048 |  |
| TSK-0049 | MIS-0031 review leftovers: Bun's old v0.1.1 tag, index memory, versions above u64 | triage |  | NB-0049 |  |
| TSK-0050 | MIS-0032 leftovers: Bun's linked LGPL libraries, the tag rule of github-releases, a stale help text | triage |  | NB-0050 |  |
| TSK-0051 | MIS-0033 leftovers: the environment of codebase:check, a workflow problem of the merge, built-ins on the command line | triage |  | NB-0051 |  |
| TSK-0052 | MIS-0033 review leftovers: strict-environment regression test, builtins in the plan JSON, quadratic step lines | triage |  | NB-0052 |  |
| TSK-0053 | MIS-0035 leftovers: the other loader of the merged contract, the half of K2 Windows does not see, the timing bound | triage |  | NB-0053 |  |
| TSK-0054 | MIS-0034 leftovers: docs/tools.md names only its crate's codes, Cargo.lock outside touches, no --help in the binary | triage |  | NB-0054 |  |
| TSK-0055 | MIS-0034 review leftovers: an escaped-key test without an escape, arbitrary_precision, a stalled handshake | triage |  | NB-0055 |  |
| TSK-0056 | MIS-0035 review leftovers: a step line across layers, commit-msg's exit code undocumented, steps on one line | triage |  | NB-0056 |  |
| TSK-0057 | MIS-0036 leftovers: no `tool check` command, arbitrary_precision was already pinned, the licence check's stated reason, build metadata of GitHub releases | triage |  | NB-0057 |  |
| TSK-0059 | MIS-0037 and MIS-0038 review leftovers: a skipped matrix job name, the cache across pull requests, a kept tag | triage |  | NB-0059 |  |
| TSK-0060 | MIS-0039 review leftovers: quadratic cost, submodules, a help feature that is off | triage |  | NB-0060 |  |
| TSK-0061 | MIS-0041 review leftovers: a report swapped for a symlink, observe and reports, limits without tests | triage |  | NB-0061 |  |
| TSK-0062 | MIS-0042 review leftovers: unlisted special files, a weak check, workflow cost | triage |  | NB-0062 |  |
| TSK-0063 | MIS-0040 review leftovers: weak tests, retry duplicates, small shape issues | triage |  | NB-0063 |  |
| TSK-0070 | MIS-0043: a layer patches one key of a file, and `codebase workspace` ignores the layers | triage |  | NB-0070 |  |
| TSK-0081 | MIS-0044 coder leftovers: the layer change outside touches, copies that do not follow, the badge on a placeholder | triage |  | NB-0081 |  |
| TSK-0082 | leftovers of the MIS-0044 review | triage |  | NB-0082 |  |
| TSK-0083 | MIS-0043 coder leftovers: rust layer tasks and patch keys | triage |  | NB-0083 |  |
| TSK-0084 | leftovers of the MIS-0043 review | triage |  | NB-0084 |  |
| TSK-0090 | MIS-0046 coder leftovers: writes through links outside new, add and update | triage |  | NB-0090 |  |
| TSK-0095 | MIS-0047 coder leftovers: kept tables, the Next line of new, the package name of the rust tasks | triage |  | NB-0095 |  |
| TSK-0096 | MIS-0049 review leftovers | triage |  | NB-0096 |  |
| TSK-0097 | MIS-0048 review leftovers | triage |  | NB-0097 |  |
| DEF-0098 | run_junit flaked once in the `observe check` job | triage |  | NB-0098 |  |
| TSK-0099 | MIS-0050 review leftovers: `check --contract` with `extends`, the B3 test, cyclic inputs | triage |  | NB-0099 |  |
| TSK-0101 | MIS-0051 review leftovers: a `when` that aborts, the `when` of a plan unbounded, small step rules | triage |  | NB-0101 |  |
| TSK-0102 | MIS-0052 review leftovers: the live block, the edges of `--report-md` and `--checks github`, a workflow of strings | triage |  | NB-0102 |  |
| TSK-0103 | MIS-0053 review leftovers: the overlap test, `codebase update` on arrays, the CI files | triage |  | NB-0103 |  |
| TSK-0104 | MIS-0054 review leftovers | triage |  | NB-0104 |  |
| TSK-0105 | MIS-0055 review leftovers | triage |  | NB-0105 |  |
| TSK-0106 | MIS-0056 leftovers and the proposal of V5 | triage |  | NB-0106 |  |
| TSK-0107 | MIS-0056 review leftovers | triage |  | NB-0107 |  |
| TSK-0108 | MIS-0057 coder leftovers | triage |  | NB-0108 |  |
| TSK-0109 | MIS-0057 review leftovers | triage |  | NB-0109 |  |
| TSK-0110 | MIS-0045 coder leftovers | triage |  | NB-0110 |  |
| TSK-0111 | MIS-0045 review leftovers | triage |  | NB-0111 |  |
| TSK-0112 | MIS-0058 review leftovers | triage |  | NB-0112 |  |
| TSK-0113 | MIS-0059 review leftovers | triage |  | NB-0113 |  |
| TSK-0114 | MIS-0060 leftovers: the revisit of DEC-0049, debug stacks, in-flight requests, the order of string checks | triage |  | NB-0114 |  |
| TSK-0115 | MIS-0061 review leftovers | triage |  | NB-0115 |  |
| TSK-0116 | MIS-0062 leftovers: the dogfood job cannot tell its check runs from those of checks-report, the manual save, the default version | triage |  | NB-0116 |  |
| TSK-0127 | MIS-0067 leftovers | triage |  | NB-0116 (`NB-0116-mis-0067-leftovers.md`) |  |
| TSK-0117 | MIS-0063 leftovers | triage |  | NB-0117 |  |
| TSK-0118 | MIS-0064 (status --json) leftovers: the id collision, the child process of check, GitHub Enterprise, the error report | triage |  | NB-0118 |  |
| TSK-0119 | MIS-0065 leftovers: the task summary of a deep block, the width table, the rows source, the frame rebuild | triage |  | NB-0119 |  |
| TSK-0120 | MIS-0068 leftovers: the listing after a miss, the Action's hash from a subdirectory, the remote job's pin | triage |  | NB-0120 |  |
| TSK-0121 | MIS-0069 leftovers: the stalled stream, the missing message round trip, two bans, config edges | triage |  | NB-0121 |  |
| TSK-0122 | MIS-0070 leftovers: restored counted before the local lookup, wording, endpoint not named | triage |  | NB-0122 |  |
| TSK-0123 | MIS-0092 leftovers: what the diagnostic parsers do not read, and what the caller must supply | triage |  | NB-0123 |  |
| TSK-0124 | MIS-0093 leftovers: where a layer sets an engine, selectors not applied, regex not compiled, kinds not lockable | triage |  | NB-0124 |  |
| TSK-0125 | MIS-0091 leftovers: fixtures that the new rules match, bytes read three times, the size has no override | triage |  | NB-0125 |  |
| TSK-0126 | MIS-0090 leftovers: the double contract load, two decisions of the coder, what the hooks do not do yet | triage |  | NB-0126 |  |
| TSK-0128 | MIS-0094 leftovers: the staged cache key, scratch cleanup, what the hook does not do yet | triage |  | NB-0127 (`NB-0127-mis-0094-leftovers.md`) |  |
| TSK-0129 | MIS-0099 leftovers: fix text, the date constant, the layer requirements, unknown engine | triage |  | NB-0127 (`NB-0127-mis-0099-leftovers.md`) |  |
| TSK-0130 | MIS-0098 leftovers: the reports of diagnostics, one stream per parser, a fragment per engine | triage |  | NB-0128 (`NB-0128-mis-0098-leftovers.md`) |  |
