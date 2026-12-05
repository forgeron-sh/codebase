# 08. Remote cache and CI

## 1. Scope

Two things, both after the local cache has passed its gate ([06](06-engine.md) §15):

1. a **REAPI v2 cache client** so teams can share results through any compatible server;
2. **CI integration**, GitHub Actions first: setup, check reporting, sharding, flaky handling, test analytics.

Not in scope: remote execution (non-goal [01](01-vision-scope.md) §3), a CI runner service.

## 2. REAPI v2 client: the subset

Facts [X45]: latest tagged release v2.12.0 (v2.13 work on `main`, untagged); `DigestFunction` includes SHA256 (=1) and BLAKE3 (=9); compressors IDENTITY (mandatory), ZSTD, DEFLATE, BROTLI; `CacheCapabilities` exposes `max_batch_total_size_bytes` (0 = unlimited, gRPC limits still apply) and `max_cas_blob_size_bytes`; ByteStream resource names `{instance}/blobs/{digest_function/}{hash}/{size}`, `{instance}/compressed-blobs/{compressor}/...`, uploads under `{instance}/uploads/{uuid}/blobs/...`; `UpdateActionResult` requires the Action and Command in the CAS first and the server may modify the stored result; all digests of one `FindMissingBlobs` must use one digest function.

| Service / RPC | Used | Notes |
| --- | --- | --- |
| `Capabilities.GetCapabilities` | yes | at session start: digest functions, compressors, batch limits, `low/high_api_version` |
| `ActionCache.GetActionResult` | yes | lookup by Codebase's action digest |
| `ActionCache.UpdateActionResult` | yes, trusted writers only | after uploading Action, Command, outputs |
| `ContentAddressableStorage.FindMissingBlobs` | yes | batched, before upload |
| `CAS.BatchUpdateBlobs` / `BatchReadBlobs` | yes | small blobs, within `max_batch_total_size_bytes` |
| `ByteStream.Read` / `Write` | yes | large blobs, zstd when advertised |
| `CAS.GetTree` | yes | output directories |
| `Execution.*` | **no** | |
| Remote Asset API | no (v1) | maybe later for toolchain mirroring |

Mapping Codebase's key to REAPI: Codebase constructs a real REAPI `Command` (argv, env of hashed vars, output paths, platform properties `{os, arch, libc, codebase_key_schema}`) and `Action` (command digest, input root digest = Merkle tree of the declared inputs, plus a synthetic `.codebase/key-extras` blob carrying toolchain identity, lockfile slices and dependency keys). The REAPI action digest is then what servers index. This costs building an input Merkle tree, which REAPI needs anyway, and makes Codebase entries inspectable by standard tools (bb-browser, BuildBuddy UI; **unverified** that they render non-Bazel actions well).

Digest function: SHA-256 (06 §4). Interop target: bazel-remote, which keys by SHA-256 [X46].

Client stack: tonic 0.14.9 [X70] + prost. **Built (MIS-0069, `crates/codebase-remote`, `docs/remote-cache.md`)**: the messages are `prost` derives with the field numbers of the pinned `remote-apis` commit and the clients are written by hand on `tonic::client::Grpc`, so there is no `protoc` and no build script; the API is synchronous (a private current-thread tokio runtime); the RPCs used are `GetCapabilities`, `GetActionResult`, `UpdateActionResult`, `FindMissingBlobs`, `BatchUpdateBlobs`, `BatchReadBlobs`, `ByteStream.Read` and `ByteStream.Write` (no `GetTree`: an output directory is a `Tree` blob read from the CAS; no compression yet); every byte read is hashed against its digest; it is tested against bazel-remote 2.5.0 in the `check` job. **Wired into `codebase run` (MIS-0070)**: a `[remote]` table in the machine's `config.toml`, reads on a local miss through the local store and its checks, writes only from a trusted ref (`GITHUB_REF` outside pull requests, or the branch of `HEAD`), the record uploaded last, the first unusable answer turns the level off for the run; proven against bazel-remote 2.5.0 in the `check` job (`crates/codebase/tests/remote_run.rs`). The client half follows DEC-0027's recommendation (still `proposed`, acceptance asked of the owner); the server half (OIDC claims, per-PR namespaces) is still ahead; until then the credential enforces it. Next: seeding the remote from a local store, per-task remote status, sharding. Retries with exponential backoff on UNAVAILABLE/RESOURCE_EXHAUSTED; a remote failure **degrades to local**, never fails the build (`remote_required = false` default).

Effort (estimate): 3–5 weeks for the client including Merkle trees, compression, batching, and tests against bazel-remote in CI.

## 3. Should Codebase ship its own cache server?

| Option | Verdict |
| --- | --- |
| Recommend **bazel-remote** (Apache-2.0; disk LRU, S3/GCS/Azure backends; htpasswd, mTLS or LDAP auth, one at a time; v2.6.4 [X46]) | **v1: yes**, with a documented R2 recipe |
| BuildBuddy (MIT core) / Buildbarn / NativeLink | documented as compatible once tested |
| Own server | **later, and only for what bazel-remote cannot do**: trusted-ref auth from OIDC, per-repo namespaces, quotas, multi-tenancy for the hosted offer |

bazel-remote's auth (htpasswd / mTLS / LDAP) cannot express "writes only from `main` of repo X" [X46]. That is the gap. The own server (`codebase cache serve`) is therefore designed first as an **auth-and-policy front** that can sit before bazel-remote or speak to object storage directly.

### 3.1 `codebase cache serve` design (tier 6)

```text
client ──gRPC/TLS──► codebase-cache (stateless, N replicas)
                        ├─ authn: GitHub OIDC JWT (verify against token.actions.githubusercontent.com JWKS),
                        │         or static tokens (per-developer read-only), or mTLS
                        ├─ authz: policy(org, repo_id, ref, job_workflow_ref) → {read: [ns], write: [ns]}
                        ├─ quota: bytes stored per org; ops/minute per token
                        └─ storage: object store (S3 API: R2, S3, MinIO, GCS-interop)
```

Storage layout in the bucket:

```text
cas/sha256/<aa>/<hash>                 blob; zstd-compressed at rest, size in metadata
ac/<tenant>/<repo_id>/<namespace>/sha256/<aa>/<action_hash>     ActionResult (protobuf)
meta/<tenant>/usage/<yyyy-mm-dd>.json  aggregated usage (no content)
```

- CAS writes use `If-None-Match: *` so concurrent writers of the same blob get one success and others a 412 (R2 supports conditional PutObject; secondary [X47]); a 412 on a CAS write is success.
- AC writes are last-writer-wins within a namespace; trusted namespaces are only writable by trusted refs, so the race CREEP exploits [N8] cannot be entered by a PR.
- CAS is shared across tenants? **No**: per-tenant CAS prefixes. Cross-tenant dedup saves storage but leaks existence of content (a tenant can probe whether another holds a blob by digest). Dedup within a tenant only.
- Eviction: object lifecycle rules (age since last access is not native to S3-style stores; the server writes access markers in batches, and a daily job deletes AC entries not read in N days, then unreferenced CAS blobs by mark-and-sweep). Simple alternative for v1: age-based expiry (30 days) on AC, 45 on CAS, with re-upload on miss.
- Single static binary, config in TOML, `/healthz`, Prometheus metrics, structured logs without content or paths.

### 3.2 Cost model on R2

R2 standard: $0.015/GB-month, Class A $4.50/million, Class B $0.36/million, egress free; free tier 10 GB-month, 1M A, 10M B per month [X47]. Max 5 GiB per single PUT; 5 TiB per object via multipart [X47].

Worked estimate for a 20-developer team, one monorepo (assumptions, not measurements): 200 CI runs/day on trusted refs + PRs, 300 cacheable tasks per run, 30 % misses uploading 3 blobs each, 90-day window of 150 GB.

| Item | Volume / month | Cost |
| --- | --- | --- |
| storage | 150 GB | $2.25 |
| Class A (writes, lists) | 200×22×300×0.3×4 ≈ 1.6M | $7.2 |
| Class B (reads, heads) | 200×22×300×4 ≈ 5.3M | ≈ $1.9 (under the 10M free tier on its own) |
| egress | any | $0 |
| **total** | | **≈ $10/month** |

Consequence for the business ([09](09-service-and-fleet.md) §8): hosted cache cannot be priced on storage cost; it is a convenience sold with the fleet service, or nothing.

## 4. Interoperability

- Tested in CI against bazel-remote (container) on every release; against BuildBuddy's free tier manually per minor (BuildBuddy Personal tier details in research [BB1]).
- Sharing a cache with moon: both speak REAPI [M3], and CAS blobs are shareable by digest; AC entries are not (each tool computes its own action), as the research anticipated (§2, unverified in practice). Not a goal.
- Sharing with Bazel users in the same org: same server, separate instance names.

## 5. CI integration, GitHub Actions first

### 5.1 The Action

```yaml
# .github/workflows/check.yml (generated by the base layer, ownership = managed)
name: CI
on: { pull_request: {}, push: { branches: [main] } }
permissions: { contents: read }
jobs:
  check:
    runs-on: ubuntu-24.04
    permissions: { contents: read, checks: write, id-token: write, security-events: write }
    steps:
      - uses: actions/checkout@v4
        with: { fetch-depth: 0 }
      - uses: forgeron-sh/codebase@<commit>       # setup-codebase: installs the pinned release (SHA-256), restores $CODEBASE_HOME/cache
        with: { run: "check" }
      - run: codebase run check --affected --base origin/main
```

- **Annotations**: the Checks API takes at most 50 annotations per request; more are appended by further updates [X48]. Workflow-command annotations are limited to 10 warnings and 10 errors per step [X48], so the Action uses the Checks API for findings, not `::error::`.
- **SARIF**: SARIF 2.1.0 only, ≤ 10 MB gzipped, 25,000 results per run (5,000 shown), 20 runs per file [X49]. Code scanning is free on public repositories; private repositories need GitHub Code Security (Team and Enterprise Cloud) [X50]. So SARIF is the right channel for public repos and paid-GitHub orgs; annotations are the universal fallback.
- **Status artifact**: `codebase status --json > codebase-status.json` uploaded as an artifact and, on `main`, published for the fleet view ([09](09-service-and-fleet.md) §4).
- **Cache** (MIS-0062, `docs/ci.md` "The Action"): the Action restores `$CODEBASE_HOME/cache` with `actions/cache/restore` keyed by the hash of `codebase.lock` and `tools/**` and the commit, and saves it with `actions/cache/save` on a push to the default branch only, so a pull request never writes a cache another ref reads. Toolchains: `actions/cache` keyed by `codebase.lock` hash; the repo cache limit is 10 GB by default, 7-day eviction of unused entries, raisable and billed [X55]. The task cache goes to the REAPI server when configured, not to `actions/cache` (which is per-repo, coarse, and writable by PRs from the same repo).

### 5.2 Sharding and distribution

No remote execution, but CI parallelism across jobs:

```text
codebase plan --affected --shards 4 --json → [{shard: 1, tasks: [...]}, ...]
```

Algorithm: greedy longest-processing-time-first bin packing on estimated durations (from the remote cache's stored durations, or the local stats, or 1 s default), respecting dependencies by assigning connected components wholly to one shard when the component is small (< 1/4 of total time), otherwise splitting at task boundaries and relying on the remote cache for dependency outputs (a shard that needs a dependency built in another shard waits on the AC entry with a timeout, then builds it itself). Each shard is one matrix job:

```yaml
strategy: { matrix: { shard: [1, 2, 3, 4] } }
steps:
  - run: codebase run check --affected --shard ${{ matrix.shard }}/4
```

Limits: 256 jobs per matrix [X54]. Test-level splitting inside one task (one test suite across shards) is delegated to the test runner's own sharding (`vitest --shard`, `cargo nextest --partition`), exposed as `{{ shard }}` in the command.

Dynamic distribution (Nx Cloud's agents [N5]) needs a coordinator service: hosted tier only, if ever.

### 5.3 Flaky tests

- Definition (aligned with Trunk's "fails then passes on the same commit" [X60], and with Assay's flaky rule [I2]): a task or test that has both a failing and a passing result for the same task key.
- Task level (built in): `retries = 1` in CI; a pass on retry → status `flaky`, job passes, annotation `flaky: packages/sdk#test passed on attempt 2`, recorded in the status JSON.
- Test level: Codebase reads JUnit XML (the format most runners emit; **unverified** as a formal standard) declared as a task output `reports = ["junit:reports/*.xml"]`, and records per-test outcomes. Quarantine (`[tests.quarantine]` list with expiry and owner, like waivers) lets a known-flaky test run without failing CI.
- History across runs needs storage: in the hosted tier, or in the REAPI server as a small side table. v1 keeps only per-run data.

### 5.4 Test analytics

Per run, the status JSON includes per-task durations and per-test results. The hosted service aggregates: slowest tests, flakiness rate, failure clusters by error signature. Open-source users can do the same with the JSON artifacts. Not in v1.

## 6. `codebase setup` in CI

`codebase setup` installs exactly what the lock says for the current platform (`--frozen`), prints a one-line summary per tool, and exports PATH for later steps (`$GITHUB_PATH`). This is what removes Forgeron's duplicated pins in `.github/actions/setup/action.yml` (bun 1.4.3, node 24.21.0 written again there [I1]).

## 7. Other CI providers

GitLab CI, Buildkite, CircleCI: v1 offers plain text logs, JUnit/SARIF files and JSON status; provider-specific annotations later. The Action is a thin wrapper around CLI flags so ports are cheap.

## 8. Telemetry design

Legal basis first. EDPB Guidelines 2/2023 (v2.0, adopted 2024-10-07) say that Art. 5(3) of the ePrivacy Directive applies regardless of whether the information is personal data, that software which proactively calls an API endpoint falls within it, and that information produced locally then sent to a server counts as "gaining access" [X58]. The CNIL's audience-measurement consent exemption is framed for sites and applications with strict conditions (own measurement only, anonymous statistics, no cross-referencing; 13/25 months durations) [X59] and does not mention CLIs. My reading (not legal advice): **an EU publisher's CLI that phones home needs consent unless it is strictly necessary**, which usage statistics are not. Turborepo (anonymous, opt-out [T9]) and moon (on by default [M6]) are US-norm references, not a safe pattern for a French publisher.

Decision (DEC-0028): **telemetry is opt-in.**

```text
$ codebase telemetry
Telemetry is OFF. Codebase sends nothing unless you turn it on.
If enabled, each command sends: codebase version, OS, arch, command name, exit code, duration bucket,
CI yes/no, number of projects (bucketed). Never: paths, project or task names, env, arguments, IP retained.
Preview a payload: CODEBASE_TELEMETRY_DEBUG=1 codebase check
Enable: codebase telemetry on   ·   DO_NOT_TRACK=1 always wins
```

- Asked once, on the first interactive `codebase new` or `init` (never in CI, never in a non-TTY), default No.
- Random install id regenerated every 90 days; events batched and sent at most daily; endpoint in the EU; retention 13 months (aligned with CNIL's durations [X59]); the payload schema is published and versioned.
- Crash reports: opt-in separately, with a preview of the redacted report before sending.
- Product decisions do not depend on telemetry: usability sessions and the fleet service's own (consented, contractual) data are better signals.

## 9. Decisions of this file

1. **REAPI v2 cache subset client, SHA-256, real REAPI Command/Action encoding** (DEC-0026). Counter: Turborepo's HTTP API is ten times simpler. It ties users to turbo-shaped servers and has no CAS separation (research §2).
2. **Recommend bazel-remote first; own server later as an OIDC-aware auth front with object storage** (DEC-0026).
3. **Remote failures degrade to local.**
4. **CI: Checks API annotations always, SARIF where code scanning is available, status JSON artifact for the fleet.**
5. **Static sharding by LPT bin packing; dynamic distribution only as a hosted feature, if ever.**
6. **Telemetry opt-in** (DEC-0028). Counter: opt-in yields little data. Accepted; the data was never the product.
