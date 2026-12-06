+++
id = "TSK-0045"
title = "The first real manifest: what Node.js left open"
status = "triage"
priority = ""
source = "NB-0045 (archive/notebook/NB-0045-the-first-real-manifest-what-node-left-o.md)"
closed_by = ""
+++

From MIS-0029 (the coder, `registry/tools/node.toml`, `crates/codebase/src/tool_add.rs`).

- `latest` and `codebase tool outdated` for a `json-index` source are not supported (`tool add node@latest` is CBK-0500, `outdated` says "not checked"). `https://nodejs.org/dist/index.json` lists prereleases first (on 2026-11-30 its first entry was `v27.0.0-alpha.0.2.0`), its versions carry a `v` that Codebase versions do not, and "latest" could mean the newest release, the newest LTS (`lts` is a codename or `false`) or the newest of a major line: a rule is needed before either command reads it. A test: `tool add node@latest` against a fixture index whose first entry is an alpha gives the newest stable version, written without the `v`.
- `codebase setup` without `--frozen` locks a tool the lock lacks through `lock_platforms` without the check `tool add` now makes (`codebase_fetch::EXTRACTABLE`): with a `tar.xz` manifest it writes `codebase.lock`, then fails extracting with CBK-0490, the state MIS-0029 removed from `tool add`. The mission kept `setup` as it was. A test: `setup` on a contract that pins `acme-xz` and has no lock leaves no lock and exits 1 before any download.
- The refusal of `tool add` reuses CBK-0490, whose constant is still named `XZ_UNSUPPORTED` and whose text in `docs/fetch.md` speaks of `tar.xz` only; `docs/fetch.md` was outside the mission's paths and does not name `EXTRACTABLE`.
- `codebase exec --strict -- node ...` aborts on Windows (CI job `tools-real`, windows-2025, 4d05f7d): "Assertion failed: ncrypto::CSPRNG(nullptr, 0)" in `node::InitializeOncePerProcess`, exit 134. The allowlist of `--strict` (`docs/exec.md`, the same on every system) has no `SystemRoot` or `WINDIR` (NB-0033), and the most likely cause (not proven: no Windows machine to try it on) is that Node cannot seed its random generator without them; any program that needs the system's cryptography provider likely fails the same way, and `codebase run` builds its tasks' environment from the same allowlist. Without `--strict`, `node`, `npm.cmd` and `npx.cmd` run (npm 11.19.1). `crates/codebase/tests/node_real.rs` asserts the abort on Windows so that it fails, and its full check is restored, once `--strict` keeps what Windows needs. A test: `exec --strict -- node -e "1"` exits 0 on Windows.
- `node_real` downloads about 360 MB (the seven archives `tool add` hashes, then the one `setup` installs) inside nextest's default `slow-timeout` (60 s, terminated after 5 periods): about 40 s on the coder's Linux machine. A slow mirror or runner would end it at 300 s; `.config/nextest.toml` can give it a longer period if CI shows that.
- The PGP signature of `SHASUMS256.txt` (NB-0018) is the only thing between a compromised nodejs.org and a lock: until it is verified, the lock of `node` is as good as the HTTPS of the day it was made.
