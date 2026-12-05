# CI reporting: Checks API annotations and SARIF

`codebase check` reports its findings to GitHub in two ways (`design/08` sections 5.1 and 9): `--annotate github` posts them as annotations of a check run through the GitHub Checks API, and `--format sarif` writes a SARIF 2.1.0 file for code scanning. Every limit and header below comes from GitHub's documentation, read on 2026-12-03 and recorded with its URL and a quotation in `research/github-reporting-limits.md` (facts F1 to F10). Codebase does not upload SARIF: that is the job of the Action (INI-0005, `github/codeql-action/upload-sarif`).

Neither option changes the exit code of `codebase check` (0, 1, 2 or 4, `design/03` section 6): it is counted on every finding, whatever was posted, printed or dropped. Only a usage error of the two options exits 2.

## `codebase check --annotate github`

After the text output (`--annotate github` goes with the text form only), the findings are posted to a check run named `codebase check`:

1. `POST /repos/{owner}/{repo}/check-runs`, `status = in_progress`, with the title and the summary and no annotation;
2. one `PATCH /repos/{owner}/{repo}/check-runs/{id}` per batch of at most 50 annotations (F1; more are added by further updates of the same check run, F2), in report order; the last one sets `status = completed` and the conclusion. With no annotation, one `PATCH` completes the run.

What is posted:

- An annotation per finding with a path: `annotation_level` `failure` for an error, `warning` for a warning, `notice` for an info; `start_line` and `end_line` the finding's line, or 1 when it has none; `title` the code and the rule; `message` the message and the fix, as the workflow commands write them; `raw_details` the `detail` of a delegated tool, when there is one.
- The title is the verdict and the counts, as the last line of the text form (`not conform: 2 errors, 1 warning, 0 infos`); the summary repeats it, says how many findings are annotations, and lists the findings that have no path, which cannot be annotations.
- The conclusion is `failure` when there is an error, `neutral` when there are only warnings or infos, `success` when there is nothing. With `--strict`, a warning makes the exit code 1 and the conclusion stays `neutral`.
- A text past its limit (F3) is cut on a character boundary and ends with `…`: an annotation's `title` at 255 characters, its `message` and `raw_details` at 64,000 bytes (F3 says 64 KB and counts bytes; 64,000 is the smaller reading), the `summary` at 65,535 characters.

### Inputs

All from the environment GitHub Actions sets; nothing from `codebase.toml`, a file of the repository or an argument.

| Variable | Use |
| --- | --- |
| `GITHUB_TOKEN` | the token, the only variable it is read from; the Action passes it (`checks: write`) |
| `GITHUB_REPOSITORY` | `owner/name` |
| `GITHUB_EVENT_NAME`, `GITHUB_EVENT_PATH` | for a `pull_request` or `pull_request_target` event, the check run names `pull_request.head.sha` of the event file: `GITHUB_SHA` is then a merge commit (`pull_request`) or the default branch (`pull_request_target`), on which the annotations would not show on the pull request (F10) |
| `GITHUB_SHA` | the commit of any other event |
| `GITHUB_API_URL` | the base URL of the API, `https://api.github.com` when unset; `https://` only, without credentials, query or fragment (GitHub Enterprise Server: `https://<host>/api/v3`) |

The requests carry `Accept: application/vnd.github+json`, `X-GitHub-Api-Version: 2026-03-10` (F9), `User-Agent: codebase/<version>` (nothing about the machine or the user), `Authorization: Bearer <token>` and `Content-Type: application/json`. They go through the HTTPS proxy of the environment, as downloads do.

### Retries and rate limits

A request is retried at most once:

- a `429`, or a `403` that is a rate limit (`x-ratelimit-remaining: 0`, a `retry-after`, or a message that says "rate limit"), is retried after its `retry-after` (seconds), else after its `x-ratelimit-reset` (F9), when that wait is at most 60 seconds; a longer wait, or none given, is not waited for;
- a `5xx` or a connection failure is retried after 1 second;
- anything else is not retried. A redirect (`3xx`) is a failure: it is never followed, so the token never reaches another URL.

### The fallback

When the findings cannot all be posted, they are printed as workflow commands (the lines of `--format github`, unchanged) on standard output, the one stream the runner reads them on (F4), after the text output; one `codebase:` line on standard error says why, with its code, and that a step shows only the first 10 errors and 10 warnings of them (F4). It is taken when:

- `GITHUB_TOKEN`, `GITHUB_REPOSITORY` or the commit is missing or unusable (CBK-0542), or `GITHUB_API_URL` is refused (CBK-0546): nothing is sent;
- the creation of the check run is refused with `403` or `404` (CBK-0543): the token cannot write checks or does not see the repository, as for a `pull_request` from a fork, whose token is read-only (F8). No `PATCH` is sent;
- the API keeps failing after the one retry: a connection failure, a `5xx`, a rate limit, a redirect, any other status, or an answer without the id of the check run (CBK-0544);
- a batch fails after the check run was created (CBK-0545): only the findings not yet sent are printed (those with no path are in the summary already), and the check run is completed with no more annotations if it can be.

Because the fallback is printed on standard output, `--annotate github` with `--format json`, `sarif` or `github` is a usage error (CBK-0547, exit 2): run the other form in a step of its own.

### The token

- It is held in a type of `codebase-github` with no `Display` and whose `Debug` prints `Token(<redacted>)`, and is turned into the `Authorization` header in one function only.
- It is read from `GITHUB_TOKEN` only (`design/07` section 7): never from `codebase.toml`, a file, an argument or `$CODEBASE_HOME/config.toml`. It is never written to a file, a log, an error, a panic message or the output of a test.
- It is sent to the base URL and nowhere else: `https://` only, no redirect followed. `codebase-fetch`, which downloads tools, still sends no credential.
- A refused `GITHUB_API_URL` is never quoted (it may carry the token in its credentials, query or fragment): the message says why it is refused, and the token is scrubbed from it as well (MIS-0040, fix round 1).
- Every text Codebase prints that comes from a response (the `message` of an error body) has each occurrence of the token replaced by `***`, its control characters escaped, and is cut to 200 characters.
- The tests use the canary `codebase-canary-token-not-a-secret-7f3a`, never a value shaped like a real token, so that secret scanning (DEC-0033) stays clean. They run against a server on `127.0.0.1`: a debug build reads `CODEBASE_TEST_LOOPBACK=<port>` and sends each request, once its URL has passed the checks of an `https://` one, to `http://127.0.0.1:<port>/<host>/<path>`; a release build does not read it.

## `codebase run --checks github`

`codebase run <workflow> --checks github` posts one **completed** check run per step instance of the workflow run (DEC-0059, MIS-0052), after the last task has ended, so that the step instances show as checks of the commit as the jobs of a workflow do. It needs a workflow among the targets (`docs/run.md`, "A workflow as checks"): a workflow of strings is posted too, one check run per string step, named `<workflow> / <step text>` (MIS-0060); with no workflow among the targets, the run says `codebase: --checks github posts nothing: ...` on standard error and nothing is sent. The exit code is the run's: a failure to post is a fallback, never an exit code. The posting is bounded (MIS-0060): it looks at the run's Ctrl-C (or SIGTERM, SIGHUP) between two requests and while a retry waits, and the whole posting has a deadline of 60 s, which also bounds each request; past either, the check runs not posted yet are not, and one `codebase:` warning, CBK-0551, says why and how many were posted.

- **What is posted.** For each instance, a check run named `<workflow> / <step>` (`ci / test (linux)`), `status` `completed`, with the `conclusion` of the step (`success`, `failure`, `timed_out`, `cancelled`, `skipped`; a flaky success is `success`), an `output.title` that is the phrase of its line of the report (`failing after 1.2s: packages/a#test exit 3`) and an `output.summary` that lists its tasks, one bullet each: id, state, attempts, duration (`- packages/a#build: ok, 1 attempt, 0.4s`), or `no task` for a gate or a skipped step. The commit is that of `codebase check --annotate github` (F10): `pull_request.head.sha` of the event file for a `pull_request` event, else `GITHUB_SHA`.
- **What is never posted.** A line of a task's output, an environment variable, a command line, a path outside the repository. The bodies are made from the model of the run only (`codebase_report::steps`), where no task output exists, and every text of the contract or the plan has its control characters escaped, and the characters Markdown or GitHub would interpret (`&`, `~`, `@`, a leading `#`, a bare URL) escaped in the titles and summaries, as in `--report-md` (`docs/run.md`).
- **Past 50 instances** the run posts one check run per workflow, named `<workflow>`, whose summary is the Markdown table of `--report-md` (cut at 60,000 bytes with a last row that says how many checks it left out), so that a wide matrix does not flood the checks of the commit (F3).
- **Inputs, token and requests** are those of `codebase check --annotate github` above: `GITHUB_TOKEN`, `GITHUB_REPOSITORY`, the commit and `GITHUB_API_URL`; the token rules of "The token"; one retry after a `5xx` or a connection failure, the wait a rate limit asks for once; `https://` only and no redirect. The job needs `permissions: checks: write`.
- **The fallback** is one line on standard error, `codebase: warning[CBK-05..]: the check runs were not posted ...: <reason>; <n> of <m> check runs posted, and the report above is complete`. The final block on standard output and `--report-md` hold the same report, and are written whatever happens to the posting. After a refusal (`403`, `404`) or a failure no more is tried.
- **The JSON** of the run (`--json`) has `posted` on each step: `true` when a check run that reports it was posted.

### The workflow the layers generate, and Codebase's own CI

The layer `base` (1.2.0) generates `.github/workflows/check.yml`; when the repository has the layer `rust` (which declares the workflow `check` as a graph, `docs/run.md`), the job has the permission `checks: write` and, after `codebase check --strict`, the step

```yaml
      - run: codebase run check --report-md "$GITHUB_STEP_SUMMARY" --checks github
        env:
          GITHUB_TOKEN: ${{ github.token }}
```

so that a pull request shows the table in the summary of the job and one check run per step (`check / fmt`, `check / clippy`, ..., `check / checks`, the gate to require). The step passes no cache flag: the cache is on by default (DEC-0066) and a hit says `success (cached)` for its step; on a hosted runner the store starts empty in each job, so it finds a record only when the home is kept between jobs. Since base 1.3.0 (MIS-0045) the job installs `codebase` first, in the step `Install codebase` that the answer `codebase_install` names: by default the release of forgeron-sh/codebase at the tag the layers are read at, its SHA-256 checked (`docs/release.md`). A workflow written only as strings (every repository made before `rust` 1.3.0, and any written by hand) is reported as checks too, one per string step (MIS-0060): the summary gets its table and each string step its check run, while the job's log is what it was.

Codebase's own `ci` workflow has a job `checks-report` that runs the same command, with the binary built from the commit, on `tests/fixtures/run/checks-report/` (a fan-out of three steps, a `project` matrix over two projects, a step skipped by `when`, a gate; nothing fails), so that a pull request of this repository shows the report and its check runs (`check / fan-a`, `check / per-project (packages/a)`, ...). The job has `contents: read` and `checks: write` only, gives `GITHUB_TOKEN` to the one step that posts, runs beside the `check` job, and is skipped when `scope` says the run is `reduced`. On a pull request whose head is this repository, the job fails when the run's standard error holds CBK-0548 to CBK-0551 (the posting fell back); a pull request from a fork has a read-only token, falls back as expected, and passes.

A `reduced` run cites an earlier run B only when every `check (...)` job of B, and its `checks-report` job when B has one, concluded `success`, and at least one `check (...)` job exists (`scope.sh`; a run without a `checks-report` job, from before the job existed, is judged on its `check` jobs). The log of `scope` prints the jobs that were not `success`.

## A remote cache in CI

A runner can share task results with developer machines through a REAPI server (`docs/remote-cache.md`): the machine's `config.toml` gets a `[remote]` table, `authorization_env` names a secret passed as an environment variable, and only a run on a trusted ref (`refs/heads/main` by default, never a `pull_request` event) uploads. Give pull requests a read-only credential and the trusted workflow a read-write one: the client policy keeps an honest run from writing, the credential is what enforces it.

## The Action

`forgeron-sh/codebase` is one composite action (`action.yml` at the root of this repository, named `setup-codebase`, MIS-0062). A repository that uses it gets `codebase` on the `PATH`, `CODEBASE_HOME` set, the task cache restored and, when asked, a task or a workflow run with its report published:

```yaml
permissions:
  contents: read
  checks: write
jobs:
  check:
    runs-on: ubuntu-24.04
    steps:
      - uses: actions/checkout@11bd71901bbe5b1630ceea73d27597364c9af683 # v4.2.2
      - uses: forgeron-sh/codebase@<40-hex commit of the release> # v0.2.0
        with:
          run: check
```

Pin it by the commit of its tag, as every action of this repository is. The tag that holds `action.yml` is the first release made after MIS-0062; the owner pushes it (`docs/release.md`).

### Inputs and outputs

| Input | Default | What it is |
| --- | --- | --- |
| `version` | `v0.2.0` | A release tag of forgeron-sh/codebase. The default is bumped by hand at each release. |
| `sha256` | empty | The expected SHA-256 of the asset. When given, it is checked against the file instead of the hash the release publishes (the `.sha256` file is then not downloaded). 64 lower-case hexadecimal digits. |
| `cache` | `true` | Restore the task cache, and save it as below. With `false` nothing is restored or saved and `--no-cache` is not added: the repository and the machine decide that (DEC-0066, `docs/cache.md`). |
| `run` | empty | The targets of one `codebase run`, for example `check`; a target never starts with a dash. Empty runs nothing. |
| `report` | `true` | With `run`, adds `--report-md "$GITHUB_STEP_SUMMARY" --checks github` (the table in the step summary, one check run per step: "`codebase run --checks github`" above). The job needs `checks: write`. |
| `working-directory` | `.` | Where `codebase run` starts. |
| `token` | `${{ github.token }}` | Given to the step that runs, and to no other, as `GITHUB_TOKEN`. |

| Output | What it is |
| --- | --- |
| `version` | The tag that was installed. |
| `cache-hit` | `true` when the cache was restored from the exact key. |
| `cache-key` | The key of the cache; empty when `cache` is `false`. |
| `home` | The absolute path of `CODEBASE_HOME`. |

### The install

The checks are those of the install step of the generated `check.yml` (`docs/release.md`): the tag is checked against `^[A-Za-z0-9][A-Za-z0-9._+-]*$` before any download, the download is over https only, the asset is `codebase-x86_64-unknown-linux-musl` and its `.sha256` is one non-empty line in either spelling of `sha256sum`, and the hash is compared before the binary goes on the `PATH`. An input `sha256` that is not 64 lower-case hexadecimal digits is refused before any download. The input `run` is one line with at least one target. The cache is not saved when the install failed. On a runner that is not Linux x86_64 the action fails and says so. No input is written inside a script: each reaches it through `env:`. `CODEBASE_HOME` is `~/.codebase` of the runner (not `RUNNER_TEMP`: the path of the cache is part of its version, and must be the same on every run), set through `$GITHUB_ENV`; the binary is in `$CODEBASE_HOME/bin`.

### The cache rule

Only `$CODEBASE_HOME/cache` is cached, never the downloaded tools or the binary. The key is `codebase-<os>-<hash of codebase.lock and tools/**>-<sha>`, restored with the prefixes `codebase-<os>-<hash>-` then `codebase-<os>-`.

The cache is **saved only by a push to the default branch** (`actions/cache/save`, after the `run` step, even when it failed, and not after an exact hit). A pull request, a fork and any other ref only restore, so a pull request cannot write a cache that the default branch or another pull request reads. `xtask/tests/action.rs` holds that condition.

A composite action has no post step: when `run` is empty it cannot save, and says so in a notice. Add the save after your own steps, with the key of the action:

```yaml
      - id: setup
        uses: forgeron-sh/codebase@<commit> # v0.2.0
      - run: codebase run check
      - if: ${{ always() && steps.setup.outputs.cache-hit != 'true' && github.event_name == 'push' && github.ref == format('refs/heads/{0}', github.event.repository.default_branch) }}
        uses: actions/cache/save@1bd1e32a3bdc45362d1e726936510720a7c30a57 # v4.2.0
        with:
          path: ${{ steps.setup.outputs.home }}/cache
          key: ${{ steps.setup.outputs.cache-key }}
```

(the first step needs its `id: setup`, as above.)

### The tag

The action is at a tag only once a tag is pushed from a commit that holds `action.yml`: `git tag vX.Y.Z <commit> && git push origin vX.Y.Z` (`docs/release.md`; the release workflow then builds the binary, and the default `version` is bumped by hand). There is no moving tag (`v0`). Codebase's own `ci` workflow has a job `action` that uses `./` with the default version on the fixture of `checks-report`, made a repository of its own: it fails when the install, `CODEBASE_HOME` or the check runs of the report are wrong. It does not use the binary built from the commit (that is `checks-report`).

## `codebase check --format sarif`

One run, SARIF 2.1.0 (F5), one result per finding in report order, the rules of the results sorted by id in `tool.driver.rules`, locations relative to `%SRCROOT%`.

### Category

`runs[0].automationDetails.id` is `<category>/`: code scanning reads everything up to the last `/` as the category (F7), and a later upload of the same tool and category on a commit replaces the earlier one. The category is `codebase/check`, or `--sarif-category <category>`: letters, digits, `-`, `_`, `.` and `/`, 1 to 100 characters, not starting or ending with `/`. Anything else, or `--sarif-category` without `--format sarif`, is a usage error (CBK-0541, exit 2). Give two `codebase check` runs of one workflow (for example with and without `--delegates`) two categories.

### Fingerprints

Every result has `partialFingerprints` with one key, `codebaseFinding/v1`, for Codebase's own use: the lowercase hex SHA-256 of, separated by NUL bytes, the rule, the code, the project (empty when none), the path (empty when none), the message, and the occurrence of that same tuple among the findings in report order (0, 1, 2...), written in decimal. The line and the severity are not part of it: a finding that moves to another line keeps its fingerprint, and two identical findings in one file get two. Dropping results (below) does not renumber the others.

GitHub code scanning only uses the key `primaryLocationLineHash` (F6), which it computes from the line of the primary location when the file does not carry it: Codebase never writes that key, so alerts on GitHub are matched by GitHub's own line hash, not by `codebaseFinding/v1`.

### Limits

- At most 25,000 results in the run (F5: code scanning shows the first 5,000, by severity).
- At most 10,000,000 bytes, uncompressed: stricter than the 10 MB gzipped GitHub accepts (F5), so no compression is needed to know that a file fits. The file is written with two-space indentation when that fits, else without indentation.
- When the findings exceed a limit, results are kept by severity (error, then warning, then note), then in report order, and the rest are dropped; the kept results stay in report order. The run's `properties` then hold `codebaseDropped` (the number dropped) and `codebaseTotal` (the number of findings), and `codebase check` writes one line on standard error naming the limit and the number dropped (CBK-0540). The same findings give the same bytes on every system.
- The other limits of F5 hold by construction: one run per file (at most 20), at most one rule per result (25,000 rules per run), one location per result (1,000), no tag, no thread flow, no tool extension.

## Codes

- CBK-0540: the SARIF output passed a limit of GitHub code scanning (25,000 results per run, or 10,000,000 bytes for the file): results were dropped, the errors kept first; the line names the limit and the number dropped. Fix: fix or waive findings, or split the check (for example by `--staged` or by layer) so that each SARIF file holds fewer.
- CBK-0541: a `--sarif-category` that is not a category, or given without `--format sarif`; exit 2. Fix: 1 to 100 letters, digits, `-`, `_`, `.` or `/`, not starting or ending with `/`, with `--format sarif`.
- CBK-0542: `--annotate github` lacks an input (`GITHUB_TOKEN`, `GITHUB_REPOSITORY` as `owner/name`, `GITHUB_SHA`, or `pull_request.head.sha` of the event file of a pull request): nothing is sent and the workflow commands are printed. Fix: run in GitHub Actions and pass `GITHUB_TOKEN` to the step.
- CBK-0543: the creation of the check run was refused with `403` or `404`: the token cannot write checks, as for a pull request from a fork (F8); the workflow commands are printed. Fix: give the job `permissions: checks: write`; a pull request from a fork keeps the fallback.
- CBK-0544: the GitHub API could not be used after the one retry the case allows (a connection failure, a `5xx`, a rate limit, a redirect, another status, an answer without an id); the workflow commands are printed. Fix: run the step again; the message quotes what the API said.
- CBK-0545: a batch of annotations failed after the check run was created; the findings not yet sent are printed as workflow commands and the run is completed if it can be. Fix: run the step again.
- CBK-0546: `GITHUB_API_URL` is not an `https://` URL without credentials, query or fragment; nothing is sent. Fix: unset it, or set it to the API of the GitHub host (`https://<host>/api/v3`).
- CBK-0547: `--annotate github` with `--format json`, `sarif` or `github`; exit 2. Fix: run `--annotate github` with the text form, and the other form in a step of its own.

- CBK-0548: `codebase run --checks github` lacks an input (`GITHUB_TOKEN`, `GITHUB_REPOSITORY` as `owner/name`, `GITHUB_SHA`, or `pull_request.head.sha` of the event file of a pull request), or `GITHUB_API_URL` is refused: nothing is posted. Fix: run in GitHub Actions and pass `GITHUB_TOKEN` to the step.
- CBK-0549: the creation of a check run of `--checks github` was refused with `403` or `404`: the token cannot write checks, as for a pull request from a fork (F8); no more is tried. Fix: give the job `permissions: checks: write`; a pull request from a fork keeps the fallback.
- CBK-0550: the GitHub API could not be used for a check run of `--checks github` after the one retry the case allows (a connection failure, a `5xx`, a rate limit, a redirect, another status, an answer without an id). Fix: run the step again; the message quotes what the API said.
- CBK-0551: `--checks github` posted some of the check runs of the run and not the others (the line says how many were posted of how many, none included): the API failed for one of them after others were posted, or the run was interrupted while they were posted, or the posting passed its deadline of 60 s. Fix: run the step again.

The code CBK-0552 is that of `--report-md` (`docs/run.md`); CBK-0553 and CBK-0555 to CBK-0559 are kept for this reporting; CBK-0554 is a code of the contract (`docs/plan.md`, MIS-0060).

A failure of `--checks github` is a warning with one of these four codes and never changes the exit code of `codebase run`.

## Publishing `codebase status --json`

A job on the default branch can upload the status report of the repository as an artifact, `codebase-status.json`: the recipe is in `docs/status.md`. It is not part of the workflow the layers generate.
