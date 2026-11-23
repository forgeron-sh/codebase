# 07. Sandbox and trust

What can Codebase actually enforce about what a task reads, writes and reaches? Who may write the shared cache? What happens when a cache, a layer or a toolchain download is hostile? This file is honest about limits first, then decides.

## 1. What is enforceable, per OS

| Mechanism | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Restrict filesystem writes | **Landlock** (unprivileged; ABI 1 FS rights, 3 truncate, ... up to ABI 12 [X40]) | `sandbox-exec` exists but its man page title says DEPRECATED [X41] | AppContainer / low integrity (**unverified** for build use) |
| Restrict filesystem reads | Landlock (read rules), mount namespaces | same as above | same |
| Deny network | Landlock TCP bind/connect (ABI 4), UDP (ABI 10) [X40]; or a network namespace | sandbox profile (deprecated tool) | Windows Filtering Platform (admin) |
| Hide undeclared files | mount namespace + bind mounts (bubblewrap), needs unprivileged user namespaces; Ubuntu 24.04 restricts them via AppArmor by default (secondary [X44]) | no | no |
| Trace file accesses (detect, not prevent) | ptrace, seccomp user notification, fanotify (unprivileged mode limited to inode marks with FID reporting [X42]), eBPF (privileged) | Endpoint Security (restricted entitlement, root, Full Disk Access [X41]), DYLD interposition (blocked by SIP for system binaries; background knowledge, **unverified**) | Detours-style API hooking (BuildXL: 1–5 % overhead, 64-bit top process [X43]) |
| Kill a process tree reliably | process groups, `PR_SET_PDEATHSIG`, cgroups | process groups (no pdeathsig) | Job objects |

Conclusions:

- **Linux is the only OS where a small team can enforce anything**, and only partly: Landlock restricts writes and network cheaply and unprivileged; hiding undeclared *reads* needs namespaces that hosted CI and Ubuntu now restrict.
- **macOS: no sandbox** (non-goal in the brief, confirmed: the tool is deprecated [X41] and the modern API needs an entitlement Apple grants on request [X41]).
- **Windows: no sandbox.** BuildXL shows it is possible with Detours [X43], and also that it is a team-sized project.

## 2. The Linux sandbox (opt-in, tier 5+)

```toml
[tasks.test]
sandbox = "strict"     # "off" (default) | "writes" | "strict"
```

| Level | Enforced with | Guarantees |
| --- | --- | --- |
| `writes` | Landlock: write only to the project's output globs' roots, `$TMPDIR` (a fresh per-task dir), and declared `writable` paths | a task cannot write the source tree or other projects; catches C10-type pollution |
| `strict` | `writes` + Landlock read allow-list of: declared inputs' directories, toolchain dirs, system dirs (`/usr`, `/lib`, `/etc/ssl`...), dependency outputs; network denied unless `network = "any"` | undeclared reads under the repo fail loudly (EACCES), which is a detector that cannot be ignored |

Limits stated in the docs, not hidden:

- Landlock restricts by path hierarchy, not by file: allowing `src/` allows everything under it. Fine-grained "only these files" needs a mount namespace and symlink farm (Bazel's approach [B3]), which is out of scope.
- Landlock cannot restrict some operations (stat, chdir) (research [LL1]); a task can still learn that a file exists.
- Requires a kernel with Landlock enabled; when absent, `sandbox = "strict"` fails with CBK-0801 unless `sandbox_fallback = "warn"`.
- Inside Docker or another sandbox, Landlock still works (it stacks), unlike namespace-based sandboxes [B3].

Crate: `landlock` 0.4.8, MIT/Apache [X40]. The sandbox runs in a pre-exec hook of the child, in a tiny helper (`codebase-sandbox`), because Landlock is irreversible and thread-sensitive (ABI 8 added a flag to restrict all threads [X40]): apply it in a single-threaded child just before `execve`, never in the multithreaded Codebase process.

## 3. Observe mode: detecting undeclared inputs and outputs

The goal: a report, in CI, of every file a task read under the repository that is not covered by its inputs, and every file it wrote outside its outputs. A detector, not a guarantee.

| Technique | Coverage | Privilege | Overhead | Pick |
| --- | --- | --- | --- | --- |
| `LD_PRELOAD` interposition of libc | misses static binaries (Go, many Rust tools) and direct syscalls; BuildXL moved from it to eBPF for this reason [X43] | none | low | no |
| ptrace (`PTRACE_O_TRACESYSGOOD`, follow forks) on `openat`, `openat2`, `execve`, `stat`, `rename`, `unlink`... | complete for syscalls; io_uring opens are missed | none (same user), but blocked by `kernel.yama.ptrace_scope=3` and inside some containers | high (2–10× on syscall-heavy tasks; estimate) | **yes, v1 of observe** |
| seccomp user notification | complete for chosen syscalls, the supervisor reads args from `/proc/pid/mem` | none | moderate | **yes, v2** (faster than ptrace) |
| fanotify | unprivileged mode only with inode marks [X42]: cannot watch a whole tree | CAP_SYS_ADMIN for mount marks | low | no (privileged) |
| eBPF | complete incl. io_uring | privileged | low | optional, when run as root in CI |
| FUSE overlay of the repo | sees every access to the repo, any binary | needs /dev/fuse | moderate | no (setup cost, macOS nfs gaps noted by Fonderie [I2]) |
| macOS: fs_usage / dtrace | requires root and SIP adjustments (**unverified**) | root | | no |
| Any OS: before/after tree diff | writes only (undeclared outputs), not reads | none | low | **yes, all OSes** |

Decision (DEC-0025): **observe mode = ptrace tracer on Linux (seccomp-unotify later), plus before/after write diff on every OS.** Run it in a scheduled CI job (`codebase run --observe test`), not on every developer run. Output:

```text
$ codebase run --observe test --affected
observe: packages/sdk#test read 3 files outside its inputs
  packages/sdk/vitest.setup.ts           (add "vitest.setup.ts" to inputs)
  packages/tsconfig/base.json            (add "/packages/tsconfig/base.json" or depend on packages/tsconfig)
  /Users/…/.npmrc                        (outside the repo: ignored; declare in [env.files] if it matters)
observe: crates#test wrote 1 file outside its outputs
  crates/fg-math/src/generated.rs        (a test writing into src/ is usually a bug)
Fix all: codebase run --observe test --fix-inputs   (writes the suggestions into codebase.toml after confirmation)
```

Honest limits, printed in `--help`: reads through io_uring, mmap of already-open files, and child processes that escape ptrace (setuid) are missed; reads outside the repo are reported only in aggregate; results depend on the test data exercised.

This is the feature I would steal most loudly from Rush's audit plugin idea [R1] and the research's "verify mode"; no tool read in the research documents an equivalent built-in detector (absence, not proof).

## 4. Cache trust model

Principle: **a cache entry is a claim by its writer that "running this key produced these outputs". Readers trust the writer, not the hash.** CREEP showed this: the poisoned artifact passed integrity checks because it was bad before hashing [N8].

| Actor | Local store | Remote cache read | Remote cache write |
| --- | --- | --- | --- |
| Developer laptop | read/write | yes | **no** (default) |
| CI on a trusted ref (main, release tags, merge queue) | n/a | yes | **yes** |
| CI on a PR from the same repo | n/a | yes | own namespace only (`pr/<number>`) |
| CI on a fork PR | n/a | read-only, no secrets | no |
| Release builds | n/a | **no** (rebuild from scratch) | no |

- **Trusted refs** are declared in policy, not in the repo the PR can modify: `[cache.remote] trusted_refs = ["refs/heads/main", "refs/tags/v*", "refs/heads/gh-readonly-queue/*"]` in the org policy, and the server enforces it from the OIDC token's `ref` and `job_workflow_ref` claims (GitHub Actions OIDC provides `repository_id`, `job_workflow_ref`, `runner_environment` among others [X56]), not from a client-asserted flag. Client-side enforcement alone (Rush's `RUSH_BUILD_CACHE_WRITE_ALLOWED` [R1]) is a convenience; the server is the control.
- **Namespaces**: AC entries are stored under `instance_name = <org>/<repo>/<namespace>`; CAS blobs are shared (content-addressed, safe to share because a blob is only reachable through an AC entry the reader trusts). A PR namespace reads `main` then itself.
- **Signing** (tier 6): AC records signed by the writer (Ed25519 key held by the trusted CI identity, or Sigstore keyless with the workflow identity). Turborepo's HMAC signing proves the uploader shared a secret [T4]; asymmetric signatures let readers verify without holding the write secret. A signature proves who wrote, not that the build was honest: the trusted-ref restriction is what makes "who" meaningful.
- **Release builds never read the remote cache.** A cache hit is not provenance. SLSA Build L2/L3 are properties of the build platform and signing [SL1], and GitHub artifact attestations reach L2, or L3 in an isolated reusable workflow [X62]; mixing in cache entries from other jobs breaks that story.

## 5. Poisoning and integrity threats

| Threat | Mitigation |
| --- | --- |
| PR author races to populate a key (CREEP) [N8] | PRs cannot write trusted namespaces; server-enforced |
| Compromised developer laptop uploads bad entries | laptops do not write remote |
| Malicious or compromised cache server returns wrong blobs | client verifies every blob digest on read; AC records signed (tier 6); release builds bypass cache |
| Server returns an archive escaping the extraction dir (CVE-2026-71476 class, secondary [research §3]) | Codebase does not use archives for cache entries (REAPI trees of individual blobs); materialisation validates every path (§6) |
| Hash collision | SHA-256; not a practical concern |
| Key confusion across platforms | platform in key (06 §4) |
| Stale but valid entry from an older toolchain | toolchain identity in key |
| Local store tampered with by another local user | store under the user's home, 0700; multi-user build machines use per-user stores |

## 6. Extraction and materialisation safety

Applies to toolchain archives (05), layer fetches (04) and cache restores:

1. Reject absolute paths, `..` components, drive letters, NUL, paths that normalise outside the root (after Unicode case folding on case-insensitive filesystems).
2. Reject symlinks whose target resolves outside the root; create symlinks only after all regular files, and never write *through* a symlink created by the same archive (the classic two-step escape).
3. Reject hard links, device files, FIFOs, setuid/setgid bits.
4. Size limits: total uncompressed size and file count caps per archive (zip-bomb defence), configurable.
5. Extract into a fresh temp dir, then rename into place.
6. Fuzzed: a corpus of malicious tar/zip archives (known zip-slip patterns) is part of the test suite; Fonderie's rule "anything touching isolation has an adversarial test" [I2] applies.

## 7. Secrets

- **Never inputs, never outputs, never logged.** `.env*` (except `.env.example`) cannot be matched by an input glob (`CBK-0903`); `[env] hashed` refuses names matching `*TOKEN*`, `*SECRET*`, `*PASSWORD*`, `*_KEY` unless `allow_secret_like = true` with a reason.
- Secret env vars are `pass` (not hashed), and the log sink masks their values (exact-match masking, like GitHub Actions' masking; a masked value shorter than 6 characters is not masked to avoid destroying logs, with a warning).
- **Cached logs** are scanned for registered secret values before upload to the remote cache; a hit drops the upload.
- **Secret scanning of the repository** is delegated to gitleaks (MIT, active [X69]) as a pinned tool and a locked `no-secrets` rule. Not trufflehog in the default layer: it is AGPL-3.0 [X69], incompatible with the group's "no AGPL dependency" stance for tools that bundle it (running it as an external process is fine legally, but the default layer should be permissive). Building a scanner: no.
- Tokens Codebase itself uses (GitHub, cache) come from the environment, OIDC, or the OS keychain (`keyring` crate; technology check TC-12), never from `codebase.toml`.

## 8. Threat model table

| # | Asset | Threat | Likelihood | Impact | Control | Residual |
| --- | --- | --- | --- | --- | --- | --- |
| T1 | developer machine | malicious toolchain download | medium | critical | lock sha256 + provenance, mirrors verified, TOFU visible | a compromised upstream release signed by the real key |
| T2 | CI and users of artifacts | cache poisoning via PR | medium | critical | trusted-ref writes, server-enforced | compromised main branch |
| T3 | developer machine | malicious org layer runs code on `update` | low | critical | migrations are data; `exec` needs trust grant; templates have no I/O | a trusted policy repo compromised |
| T4 | developer machine | malicious Starlark/CEL rule | low | medium | no I/O, step limits, read-only API | CPU exhaustion bounded by limits |
| T5 | secrets | leak through cached logs or outputs | medium | high | masking, upload scan, secret-like names refused in keys | secrets printed in transformed form |
| T6 | repo integrity | archive escape on restore/extract | low | high | §6 | parser bugs (fuzzed) |
| T7 | fleet service | GitHub App token abuse | low | high | least-privilege permissions, short-lived installation tokens (09 §6) | GitHub compromise |
| T8 | users | Codebase binary itself compromised | low | critical | signed releases, attestations, reproducible builds (11 §9) | compromised release pipeline |
| T9 | privacy | telemetry leaks paths/names | low | medium | opt-in, documented payload, debug dump (08 §9) | |
| T10 | correctness | undeclared inputs → false hits | high | medium | no-input-no-cache, observe mode, verify, gate | user ignores observe reports |

## 9. Decisions of this file

1. **Linux-only optional sandbox with Landlock (writes, then strict); no sandbox on macOS or Windows, stated plainly.**
2. **Observe mode = ptrace tracer on Linux + write diff everywhere, run in scheduled CI** (DEC-0025). Counter: ptrace is slow and blocked in some containers. Answer: it runs weekly, not per commit; seccomp-unotify is the planned speed-up.
3. **Remote writes only from trusted refs, enforced by the server from OIDC claims** (DEC-0027).
4. **Release builds never read the remote cache.**
5. **Delegate secret scanning to gitleaks; never build one** (DEC-0033).
6. **Every extraction path is validated and fuzzed.**
